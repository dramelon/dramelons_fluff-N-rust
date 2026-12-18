//! Seasonal channel themes for `/theme`: put a theme's emoji in every
//! channel name (Christmas: `💬・general` -> `🎄・general`), then switch back
//! to the original names afterwards.
//!
//! - `THEMES` lists the themes; `RESTORE_ID` means the original names.
//! - `plan` works out every rename from the channels' current names, the
//!   saved state, and the server's settings. It does no I/O, so the bot runs
//!   the renames and the dashboard shows previews from the same code.
//! - `DATA_DIR/channel_themes.json` keeps, per server, the active theme, the
//!   recent switches (Discord allows two renames of a channel per ten
//!   minutes), and each themed channel's original and themed name:
//!
//! ```json
//! { "<guild id>": { "active": "christmas", "switches": [1765000000],
//!                   "channels": { "<channel id>": { "original": "💬・general",
//!                                                  "applied": "🎄・general" } } } }
//! ```
//!
//! A channel renamed by someone while a theme is on keeps that new name: it
//! is themed from the new name next time, and is not "restored" over it.

use std::{
    collections::{BTreeMap, BTreeSet, HashMap, HashSet},
    path::{Path, PathBuf},
    sync::Mutex,
};

use serde::{Deserialize, Serialize};
use serde_json::{Map, Value};

use crate::core::services::{
    guilds::{ChannelInfo, ChannelKind},
    json_file::{self, StorageError},
};

pub const FILE_NAME: &str = "channel_themes.json";

/// The `theme` value that switches back to the original names.
pub const RESTORE_ID: &str = "default";

/// Discord allows two name changes per channel in this many seconds.
pub const SWITCH_WINDOW_SECS: u64 = 10 * 60;
pub const MAX_SWITCHES_PER_WINDOW: usize = 2;

/// Longest channel name Discord accepts, in characters.
pub const MAX_NAME_CHARS: usize = 100;

/// Put between an emoji and a name unless the settings say otherwise.
pub const DEFAULT_SEPARATOR: &str = "・";
/// Characters taken as the separator after a leading emoji.
const SEPARATOR_CHARS: &[char] = &[
    '・', '┃', '｜', '|', '丨', '│', '︱', '╏', '-', '—', '_', ':', '·', '•', '»', '>', '~', '.',
    ' ',
];

/// Custom setup limits.
pub const MAX_PRESET_EMOJIS: usize = 25;
pub const MAX_THEME_NAME_CHARS: usize = 32;
pub const MAX_SEPARATOR_CHARS: usize = 4;
pub const MAX_CUSTOM_NAME_CHARS: usize = 90;

/// `setup` values.
pub const SETUP_DEFAULT: &str = "default";
pub const SETUP_CUSTOM: &str = "custom";

// Setting keys of the `theme` command (see `command_catalog`).
pub const SETTING_SETUP: &str = "setup";
pub const SETTING_CUSTOM_THEMES: &str = "custom_themes";
pub const SETTING_EMOJI_MODE: &str = "emoji_mode";
pub const SETTING_SEPARATOR: &str = "separator";
pub const SETTING_CYCLE_EMOJIS: &str = "cycle_emojis";
pub const SETTING_INCLUDE_CATEGORIES: &str = "include_categories";
pub const SETTING_INCLUDE_VOICE: &str = "include_voice";
pub const SETTING_EXCLUDED_CHANNELS: &str = "excluded_channels";

static WRITE_LOCK: Mutex<()> = Mutex::new(());

#[derive(Debug, Serialize)]
pub struct Theme {
    pub id: &'static str,
    pub name: &'static str,
    pub description: &'static str,
    /// The first one is the theme's main emoji.
    pub emojis: &'static [&'static str],
}

pub static THEMES: &[Theme] = &[
    Theme {
        id: "christmas",
        name: "Christmas",
        description: "Trees, presents, and snow for the holidays.",
        emojis: &["🎄", "🎅", "❄️", "🎁", "⛄", "🦌", "🔔", "🍪"],
    },
    Theme {
        id: "new_year",
        name: "New Year",
        description: "Fireworks and confetti for the countdown.",
        emojis: &["🎆", "🎉", "🥂", "🎊", "✨", "🎇"],
    },
    Theme {
        id: "lunar_new_year",
        name: "Lunar New Year",
        description: "Red envelopes, lanterns, and dragons.",
        emojis: &["🧧", "🏮", "🐉", "🧨", "🍊", "🥟"],
    },
    Theme {
        id: "valentine",
        name: "Valentine's Day",
        description: "Hearts, roses, and love letters.",
        emojis: &["💝", "💘", "🌹", "💌", "💕", "🍫"],
    },
    Theme {
        id: "easter",
        name: "Easter",
        description: "Chicks, eggs, and spring flowers.",
        emojis: &["🐣", "🥚", "🐰", "🌷", "🌼"],
    },
    Theme {
        id: "pride",
        name: "Pride Month",
        description: "Rainbows all over the server.",
        emojis: &["🏳️‍🌈", "🌈", "💖", "🦄"],
    },
    Theme {
        id: "summer",
        name: "Summer",
        description: "Sun, sea, and watermelon.",
        emojis: &["☀️", "🌊", "🏖️", "🍉", "🌴", "🍹"],
    },
    Theme {
        id: "autumn",
        name: "Autumn",
        description: "Falling leaves and warm colours.",
        emojis: &["🍂", "🍁", "🌰", "🍄", "🥧"],
    },
    Theme {
        id: "halloween",
        name: "Halloween",
        description: "Pumpkins, ghosts, and bats.",
        emojis: &["🎃", "👻", "🦇", "🕸️", "💀", "🍬"],
    },
    Theme {
        id: "birthday",
        name: "Server Birthday",
        description: "Cake and balloons for the server's anniversary.",
        emojis: &["🎂", "🎈", "🎉", "🎁", "🥳"],
    },
];

pub fn find_theme(id: &str) -> Option<&'static Theme> {
    THEMES.iter().find(|theme| theme.id == id)
}

/// What to do with an emoji already at the start of a channel name.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum EmojiMode {
    /// `💬・general` -> `🎄・general`.
    Replace,
    /// `💬・general` -> `🎄💬・general`.
    Prefix,
}

/// One theme's settings in the Custom setup (`custom_themes`). `None` and
/// missing fields mean the default, so a stored entry holds only changes.
#[derive(Clone, Debug, Default, PartialEq, Eq, Serialize, Deserialize)]
#[serde(deny_unknown_fields)]
pub struct CustomTheme {
    /// Shown instead of the theme's name.
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub name: Option<String>,
    /// The emoji preset; `None` is the theme's own emojis, all on.
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub emojis: Option<Vec<PresetEmoji>>,
    /// Between the emoji and the name; `None` is `・`.
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub separator: Option<String>,
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub include_categories: Option<bool>,
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub include_voice: Option<bool>,
    /// Channel id -> choices for that channel.
    #[serde(default, skip_serializing_if = "BTreeMap::is_empty")]
    pub channels: BTreeMap<String, CustomChannel>,
}

/// An emoji of a custom preset; off emojis are never put in names.
#[derive(Clone, Debug, PartialEq, Eq, Serialize, Deserialize)]
#[serde(deny_unknown_fields)]
pub struct PresetEmoji {
    pub emoji: String,
    #[serde(default = "yes")]
    pub enabled: bool,
}

/// One channel's choices in a custom theme.
#[derive(Clone, Debug, PartialEq, Eq, Serialize, Deserialize)]
#[serde(deny_unknown_fields)]
pub struct CustomChannel {
    /// Off: the theme leaves this channel alone.
    #[serde(default = "yes")]
    pub enabled: bool,
    /// The dashboard rolls `emoji` with its dice (the bot only reads
    /// `emoji`).
    #[serde(default)]
    pub random: bool,
    /// `None`: the preset's emojis in turn. `Some("")`: no emoji, just the
    /// name. Any other emoji is used as picked (from this theme's preset,
    /// another theme's, or anywhere), unless it is in this theme's preset
    /// and turned off there: then it is `None`.
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub emoji: Option<String>,
    /// The name after the emoji and separator; `None` keeps the channel's
    /// own name without its emoji and separator.
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub name: Option<String>,
}

impl Default for CustomChannel {
    fn default() -> Self {
        Self {
            enabled: true,
            random: false,
            emoji: None,
            name: None,
        }
    }
}

fn yes() -> bool {
    true
}

/// The Custom setup of a theme that has no stored changes.
static NO_CHANGES: CustomTheme = CustomTheme {
    name: None,
    emojis: None,
    separator: None,
    include_categories: None,
    include_voice: None,
    channels: BTreeMap::new(),
};

/// A server's `theme` settings, with defaults filled in.
#[derive(Clone, Debug)]
pub struct ThemeOptions {
    pub mode: EmojiMode,
    /// Put between the emoji and a name that had no emoji.
    pub separator: String,
    /// Use the theme's emojis in turn; else only its main emoji.
    pub cycle: bool,
    pub include_categories: bool,
    /// Voice and stage channels.
    pub include_voice: bool,
    pub excluded: HashSet<u64>,
    /// `Some` in the Custom setup: theme id -> its custom settings. The
    /// options above are then not used.
    pub custom: Option<BTreeMap<String, CustomTheme>>,
}

impl Default for ThemeOptions {
    fn default() -> Self {
        Self {
            mode: EmojiMode::Replace,
            separator: DEFAULT_SEPARATOR.to_owned(),
            cycle: true,
            include_categories: true,
            include_voice: true,
            excluded: HashSet::new(),
            custom: None,
        }
    }
}

impl ThemeOptions {
    /// Reads the settings saved for a server (see `guild_settings`); a
    /// missing or wrong value keeps its default.
    pub fn from_settings(settings: &Map<String, Value>) -> Self {
        let mut options = Self::default();
        if let Some(mode) = settings.get(SETTING_EMOJI_MODE).and_then(Value::as_str) {
            options.mode = if mode == "prefix" {
                EmojiMode::Prefix
            } else {
                EmojiMode::Replace
            };
        }
        if let Some(separator) = settings.get(SETTING_SEPARATOR).and_then(Value::as_str) {
            options.separator = separator.to_owned();
        }
        let flag = |key: &str, default: bool| {
            settings
                .get(key)
                .and_then(Value::as_bool)
                .unwrap_or(default)
        };
        options.cycle = flag(SETTING_CYCLE_EMOJIS, options.cycle);
        options.include_categories = flag(SETTING_INCLUDE_CATEGORIES, options.include_categories);
        options.include_voice = flag(SETTING_INCLUDE_VOICE, options.include_voice);
        if let Some(Value::Array(ids)) = settings.get(SETTING_EXCLUDED_CHANNELS) {
            options.excluded = ids
                .iter()
                .filter_map(|id| id.as_str().and_then(|id| id.parse().ok()))
                .collect();
        }
        if settings.get(SETTING_SETUP).and_then(Value::as_str) == Some(SETUP_CUSTOM) {
            options.custom = Some(
                settings
                    .get(SETTING_CUSTOM_THEMES)
                    .and_then(|value| serde_json::from_value(value.clone()).ok())
                    .unwrap_or_default(),
            );
        }
        options
    }

    pub fn is_custom(&self) -> bool {
        self.custom.is_some()
    }

    /// The theme's name, or the custom one.
    pub fn display_name(&self, theme: &Theme) -> String {
        self.custom
            .as_ref()
            .and_then(|custom| custom.get(theme.id))
            .and_then(|custom| custom.name.clone())
            .unwrap_or_else(|| theme.name.to_owned())
    }

    /// How `theme` renames channels under these options.
    pub fn rules(&self, theme: &'static Theme) -> ThemeRules<'_> {
        let custom = self
            .custom
            .as_ref()
            .map(|custom| custom.get(theme.id).unwrap_or(&NO_CHANGES));
        let emojis = match custom {
            Some(custom) => match &custom.emojis {
                Some(preset) => preset
                    .iter()
                    .filter(|emoji| emoji.enabled)
                    .map(|emoji| emoji.emoji.as_str())
                    .collect(),
                None => theme.emojis.to_vec(),
            },
            None if self.cycle => theme.emojis.to_vec(),
            None => theme.emojis[..1].to_vec(),
        };
        let disabled = match custom.and_then(|custom| custom.emojis.as_ref()) {
            Some(preset) => preset
                .iter()
                .filter(|emoji| !emoji.enabled)
                .map(|emoji| emoji.emoji.as_str())
                .collect(),
            None => Vec::new(),
        };
        ThemeRules {
            options: self,
            custom,
            emojis,
            disabled,
        }
    }
}

/// How one theme renames channels: from `ThemeOptions::rules`.
pub struct ThemeRules<'a> {
    options: &'a ThemeOptions,
    /// `Some` in the Custom setup.
    custom: Option<&'a CustomTheme>,
    /// The emojis that may be used, in order.
    emojis: Vec<&'a str>,
    /// Custom preset emojis that are turned off: never used.
    disabled: Vec<&'a str>,
}

impl ThemeRules<'_> {
    /// The first emoji the theme may use.
    pub fn main_emoji(&self) -> Option<&str> {
        self.emojis.first().copied()
    }

    /// Whether the theme renames this channel.
    pub fn includes(&self, channel: &ChannelInfo) -> bool {
        if self.emojis.is_empty() {
            return false;
        }
        let (categories, voice) = match self.custom {
            Some(custom) => (
                custom.include_categories.unwrap_or(true),
                custom.include_voice.unwrap_or(true),
            ),
            None => (self.options.include_categories, self.options.include_voice),
        };
        let kind_included = match channel.kind {
            ChannelKind::Other => false,
            ChannelKind::Category => categories,
            kind if kind.is_voice_like() => voice,
            _ => true,
        };
        let channel_included = match self.custom {
            Some(custom) => custom
                .channels
                .get(&channel.id.to_string())
                .is_none_or(|choice| choice.enabled),
            None => !self.options.excluded.contains(&channel.id),
        };
        kind_included && channel_included
    }

    /// The themed name of an included channel whose unthemed name is
    /// `base`; `index` counts the included channels before it.
    pub fn name_for(&self, channel: &ChannelInfo, base: &str, index: usize) -> String {
        let auto = self.emojis[index % self.emojis.len()];
        let Some(custom) = self.custom else {
            return themed_name(base, auto, self.options, channel.kind);
        };
        let choice = custom.channels.get(&channel.id.to_string());
        let emoji = match choice.and_then(|choice| choice.emoji.as_deref()) {
            Some(emoji) if self.disabled.contains(&emoji) => auto,
            Some(emoji) => emoji,
            None => auto,
        };
        let name = choice
            .and_then(|choice| choice.name.as_deref())
            .unwrap_or_else(|| strip_decoration(base));
        let separator = custom.separator.as_deref().unwrap_or(DEFAULT_SEPARATOR);
        let full = match (emoji.is_empty(), name.is_empty()) {
            (true, true) => base.to_owned(),
            (true, false) => name.to_owned(),
            (false, true) => emoji.to_owned(),
            (false, false) => format!("{emoji}{separator}{name}"),
        };
        finish_name(full, channel.kind)
    }
}

/// The original and themed name of one channel.
#[derive(Clone, Debug, PartialEq, Eq, Serialize, Deserialize)]
pub struct ChannelRecord {
    pub original: String,
    pub applied: String,
}

/// One server's entry in `channel_themes.json`.
#[derive(Clone, Debug, Default, Serialize, Deserialize)]
pub struct GuildThemeState {
    /// Theme id, or `None` for the original names.
    #[serde(default)]
    pub active: Option<String>,
    /// Unix seconds of recent switches that renamed something.
    #[serde(default)]
    pub switches: Vec<u64>,
    /// Channel id -> names, for channels that have a themed name.
    #[serde(default)]
    pub channels: BTreeMap<String, ChannelRecord>,
}

impl GuildThemeState {
    pub fn active_theme(&self) -> Option<&'static Theme> {
        self.active.as_deref().and_then(find_theme)
    }

    /// Seconds to wait before another switch, or `None` if one may run now.
    pub fn wait_before_switch(&self, now: u64) -> Option<u64> {
        let mut recent: Vec<u64> = self
            .switches
            .iter()
            .copied()
            .filter(|at| now < at.saturating_add(SWITCH_WINDOW_SECS))
            .collect();
        if recent.len() < MAX_SWITCHES_PER_WINDOW {
            return None;
        }
        recent.sort_unstable();
        let frees_at = recent[recent.len() - MAX_SWITCHES_PER_WINDOW] + SWITCH_WINDOW_SECS;
        Some(frees_at.saturating_sub(now).max(1))
    }

    /// Unix seconds of the last switch that renamed something.
    pub fn last_switch(&self) -> Option<u64> {
        self.switches.iter().copied().max()
    }
}

fn file_path(data_dir: &Path) -> PathBuf {
    data_dir.join(FILE_NAME)
}

/// Every server's state, keyed by guild id.
pub fn load_all(data_dir: &Path) -> HashMap<String, GuildThemeState> {
    json_file::load(&file_path(data_dir))
}

pub fn load(data_dir: &Path, guild_id: u64) -> GuildThemeState {
    load_all(data_dir)
        .remove(&guild_id.to_string())
        .unwrap_or_default()
}

pub fn save(data_dir: &Path, guild_id: u64, state: &GuildThemeState) -> Result<(), StorageError> {
    json_file::update(
        &WRITE_LOCK,
        &file_path(data_dir),
        |all: &mut BTreeMap<String, GuildThemeState>| {
            let key = guild_id.to_string();
            if state.active.is_none() && state.channels.is_empty() && state.switches.is_empty() {
                all.remove(&key);
            } else {
                all.insert(key, state.clone());
            }
        },
    )
}

/// Checks `custom_themes` sent from the dashboard (see `CustomTheme`) and
/// returns it in its stored form: values equal to their defaults, channels
/// the server no longer has, and themes without changes are dropped.
/// `channels` are the server's channels.
pub fn validate_custom(value: &Value, channels: &[ChannelInfo]) -> Result<Value, String> {
    let mut themes: BTreeMap<String, CustomTheme> = serde_json::from_value(value.clone())
        .map_err(|error| format!("The custom theme settings are not valid: {error}"))?;
    let known: HashSet<String> = channels
        .iter()
        .map(|channel| channel.id.to_string())
        .collect();
    for (id, custom) in &mut themes {
        let theme = find_theme(id).ok_or_else(|| format!("There is no theme called '{id}'."))?;
        check_custom(theme, custom, &known)?;
    }
    themes.retain(|_, custom| *custom != CustomTheme::default());
    serde_json::to_value(themes).map_err(|error| error.to_string())
}

fn check_custom(
    theme: &Theme,
    custom: &mut CustomTheme,
    known_channels: &HashSet<String>,
) -> Result<(), String> {
    let label = theme.name;
    custom.name = clean_text(custom.name.take(), MAX_THEME_NAME_CHARS)
        .map_err(|limit| format!("{label}: the theme name can be at most {limit} characters."))?
        .filter(|name| name != theme.name);

    if let Some(preset) = &custom.emojis {
        if preset.is_empty() {
            return Err(format!("{label}: keep at least one emoji in the preset."));
        }
        if preset.len() > MAX_PRESET_EMOJIS {
            return Err(format!(
                "{label}: the preset can hold at most {MAX_PRESET_EMOJIS} emojis."
            ));
        }
        let mut seen = HashSet::new();
        for emoji in preset {
            if !is_single_emoji(&emoji.emoji) {
                return Err(format!("{label}: '{}' is not a single emoji.", emoji.emoji));
            }
            if !seen.insert(emoji.emoji.as_str()) {
                return Err(format!("{label}: {} is in the preset twice.", emoji.emoji));
            }
        }
        let built_in = preset.len() == theme.emojis.len()
            && preset
                .iter()
                .zip(theme.emojis)
                .all(|(emoji, own)| emoji.enabled && emoji.emoji == *own);
        if built_in {
            custom.emojis = None;
        }
    }

    if let Some(separator) = &custom.separator {
        if separator.chars().count() > MAX_SEPARATOR_CHARS
            || separator.chars().any(char::is_control)
        {
            return Err(format!(
                "{label}: the separator can be at most {MAX_SEPARATOR_CHARS} characters."
            ));
        }
        if separator == DEFAULT_SEPARATOR {
            custom.separator = None;
        }
    }
    if custom.include_categories == Some(true) {
        custom.include_categories = None;
    }
    if custom.include_voice == Some(true) {
        custom.include_voice = None;
    }

    custom.channels.retain(|id, _| known_channels.contains(id));
    for choice in custom.channels.values_mut() {
        choice.name = clean_text(choice.name.take(), MAX_CUSTOM_NAME_CHARS).map_err(|limit| {
            format!("{label}: a channel name can be at most {limit} characters.")
        })?;
        // "" stays: it means no emoji.
        if let Some(emoji) = &choice.emoji {
            if !emoji.is_empty() && !is_single_emoji(emoji) {
                return Err(format!("{label}: '{emoji}' is not a single emoji."));
            }
        }
    }
    custom
        .channels
        .retain(|_, choice| *choice != CustomChannel::default());
    Ok(())
}

/// Trims text; empty becomes `None`. `Err(max)` when it is too long or has
/// control characters.
fn clean_text(text: Option<String>, max: usize) -> Result<Option<String>, usize> {
    let Some(text) = text else {
        return Ok(None);
    };
    let text = text.trim();
    if text.chars().count() > max || text.chars().any(char::is_control) {
        return Err(max);
    }
    Ok((!text.is_empty()).then(|| text.to_owned()))
}

/// While `active` is on, the names and emojis it applied cannot change:
/// copies them from `saved` (the stored settings) into `new` (checked
/// settings about to be saved). Both hold `custom_themes` in stored form.
pub fn keep_applied(new: &mut Map<String, Value>, saved: &Map<String, Value>, active: &str) {
    let read = |settings: &Map<String, Value>| -> BTreeMap<String, CustomTheme> {
        settings
            .get(SETTING_CUSTOM_THEMES)
            .and_then(|value| serde_json::from_value(value.clone()).ok())
            .unwrap_or_default()
    };
    let old = read(saved).remove(active).unwrap_or_default();
    let mut themes = read(new);
    let theme = themes.entry(active.to_owned()).or_default();
    let ids: BTreeSet<String> = old
        .channels
        .keys()
        .chain(theme.channels.keys())
        .cloned()
        .collect();
    for id in ids {
        let before = old.channels.get(&id).cloned().unwrap_or_default();
        let choice = theme.channels.entry(id).or_default();
        choice.name = before.name;
        choice.emoji = before.emoji;
    }
    theme
        .channels
        .retain(|_, choice| *choice != CustomChannel::default());
    themes.retain(|_, custom| *custom != CustomTheme::default());
    if themes.is_empty() {
        new.remove(SETTING_CUSTOM_THEMES);
    } else if let Ok(value) = serde_json::to_value(themes) {
        new.insert(SETTING_CUSTOM_THEMES.to_owned(), value);
    }
}

/// Why `set_originals` refused.
#[derive(Debug)]
pub enum OriginalsError {
    /// Can be shown to the user.
    Invalid(String),
    Storage(StorageError),
}

/// Changes the names themed channels go back to (channel id -> full name,
/// emoji included) while a theme is on.
pub fn set_originals(
    data_dir: &Path,
    guild_id: u64,
    edits: &BTreeMap<String, String>,
    channels: &[ChannelInfo],
) -> Result<(), OriginalsError> {
    if edits.is_empty() {
        return Ok(());
    }
    let state = load(data_dir, guild_id);
    if state.active.is_none() {
        return Err(OriginalsError::Invalid(
            "No theme is on, so there are no original names to change.".to_owned(),
        ));
    }
    let mut clean = BTreeMap::new();
    for (id, name) in edits {
        let channel = channels
            .iter()
            .find(|channel| channel.id.to_string() == *id)
            .filter(|_| state.channels.contains_key(id))
            .ok_or_else(|| {
                OriginalsError::Invalid("A channel to restore is not themed now.".to_owned())
            })?;
        let name = name.trim();
        if name.is_empty()
            || name.chars().count() > MAX_NAME_CHARS
            || name.chars().any(char::is_control)
        {
            return Err(OriginalsError::Invalid(format!(
                "Names must have 1 to {MAX_NAME_CHARS} characters."
            )));
        }
        clean.insert(id.clone(), finish_name(name.to_owned(), channel.kind));
    }
    json_file::update(
        &WRITE_LOCK,
        &file_path(data_dir),
        |all: &mut BTreeMap<String, GuildThemeState>| {
            if let Some(state) = all.get_mut(&guild_id.to_string()) {
                for (id, original) in clean {
                    if let Some(record) = state.channels.get_mut(&id) {
                        record.original = original;
                    }
                }
            }
        },
    )
    .map_err(OriginalsError::Storage)
}

/// What happens to one channel in a switch.
#[derive(Clone, Debug, PartialEq, Eq)]
pub struct PlanEntry {
    pub channel_id: u64,
    pub kind: ChannelKind,
    pub current: String,
    pub desired: String,
    /// The theme renames this channel (kind and exclusions).
    pub included: bool,
    /// Someone renamed it since the last switch; its new name is kept.
    pub renamed_by_someone: bool,
    /// The record to keep if the rename fails.
    pub record_if_failed: Option<ChannelRecord>,
}

impl PlanEntry {
    pub fn needs_rename(&self) -> bool {
        self.current != self.desired
    }
}

#[derive(Clone, Debug)]
pub struct Plan {
    /// One entry per channel, in the order given.
    pub entries: Vec<PlanEntry>,
    /// The state to save once every rename has succeeded. When one fails,
    /// put its `record_if_failed` back (see `GuildThemeState::set_record`).
    pub next: GuildThemeState,
}

impl Plan {
    pub fn renames(&self) -> impl Iterator<Item = &PlanEntry> {
        self.entries.iter().filter(|entry| entry.needs_rename())
    }
}

impl GuildThemeState {
    /// Sets or removes one channel's record.
    pub fn set_record(&mut self, channel_id: u64, record: Option<ChannelRecord>) {
        let key = channel_id.to_string();
        match record {
            Some(record) if record.original != record.applied => {
                self.channels.insert(key, record);
            }
            _ => {
                self.channels.remove(&key);
            }
        }
    }
}

/// Works out a switch to `target` (`None`: the original names).
///
/// `included` in each entry is false for every channel when `target` is
/// `None`. `channels` are the server's channels with their current names, in
/// Discord's order (`guilds::sort_channels`), which decides which emoji each
/// channel gets. `now` (Unix seconds) is recorded as a switch if anything is
/// renamed.
pub fn plan(
    state: &GuildThemeState,
    channels: &[ChannelInfo],
    target: Option<&'static Theme>,
    options: &ThemeOptions,
    now: u64,
) -> Plan {
    let mut next = GuildThemeState {
        active: target.map(|theme| theme.id.to_owned()),
        switches: state
            .switches
            .iter()
            .copied()
            .filter(|at| now < at.saturating_add(SWITCH_WINDOW_SECS))
            .collect(),
        channels: BTreeMap::new(),
    };
    let mut entries = Vec::with_capacity(channels.len());
    let mut emoji_index = 0;
    let rules = target.map(|theme| options.rules(theme));

    for channel in channels {
        let record = state.channels.get(&channel.id.to_string());
        let still_themed = record.is_some_and(|record| record.applied == channel.name);
        let renamed_by_someone = record.is_some_and(|record| {
            record.applied != channel.name && record.original != channel.name
        });
        // The name without our theme: the original if our themed name is
        // still there, else whatever the channel is called now.
        let base = match record {
            Some(record) if still_themed => record.original.clone(),
            _ => channel.name.clone(),
        };

        let included = rules.as_ref().is_some_and(|rules| rules.includes(channel));
        let desired = match &rules {
            Some(rules) if included => {
                let name = rules.name_for(channel, &base, emoji_index);
                emoji_index += 1;
                name
            }
            _ => base.clone(),
        };

        next.set_record(
            channel.id,
            Some(ChannelRecord {
                original: base,
                applied: desired.clone(),
            }),
        );
        entries.push(PlanEntry {
            channel_id: channel.id,
            kind: channel.kind,
            current: channel.name.clone(),
            desired,
            included,
            renamed_by_someone,
            record_if_failed: record.filter(|_| still_themed).cloned(),
        });
    }

    if entries.iter().any(PlanEntry::needs_rename) {
        next.switches.push(now);
    }
    Plan { entries, next }
}

/// `base` with `emoji` at the front, per `options`.
pub fn themed_name(base: &str, emoji: &str, options: &ThemeOptions, kind: ChannelKind) -> String {
    let (lead, rest) = split_leading_emoji(base);
    let name = if lead.is_empty() {
        if base.is_empty() {
            emoji.to_owned()
        } else {
            format!("{emoji}{}{base}", options.separator)
        }
    } else {
        match options.mode {
            EmojiMode::Replace => format!("{emoji}{rest}"),
            EmojiMode::Prefix => format!("{emoji}{base}"),
        }
    };
    finish_name(name, kind)
}

/// A name as Discord will store it: text-style channel names lowercased
/// without spaces (so an unchanged channel is not renamed again), at most
/// `MAX_NAME_CHARS`.
fn finish_name(name: String, kind: ChannelKind) -> String {
    let name = if kind.has_text_style_name() {
        name.to_lowercase().replace(' ', "-")
    } else {
        name
    };
    name.chars().take(MAX_NAME_CHARS).collect()
}

/// A name without its leading emoji and the separator after it:
/// `"💬・general"` -> `"general"`.
pub fn strip_decoration(name: &str) -> &str {
    let (lead, rest) = split_leading_emoji(name);
    if lead.is_empty() {
        return name;
    }
    rest.trim_start_matches(SEPARATOR_CHARS)
}

/// The separator between a name's leading emoji and the rest, if any:
/// `"💬・general"` -> `"・"`.
pub fn separator_of(name: &str) -> &str {
    let (lead, rest) = split_leading_emoji(name);
    if lead.is_empty() {
        return "";
    }
    let stripped = rest.trim_start_matches(SEPARATOR_CHARS);
    &rest[..rest.len() - stripped.len()]
}

/// One emoji (with its joiners and modifiers), nothing else.
pub fn is_single_emoji(text: &str) -> bool {
    !text.is_empty() && text.chars().count() <= 16 && split_leading_emoji(text).1.is_empty()
}

/// Splits a name into its leading emoji (with their joiners, variation
/// selectors, and skin tones) and the rest: `"💬・general"` ->
/// `("💬", "・general")`. Without a leading emoji the first part is empty.
pub fn split_leading_emoji(name: &str) -> (&str, &str) {
    let mut end = 0;
    let mut chars = name.char_indices().peekable();
    while let Some((index, c)) = chars.next() {
        let next = chars.peek().map(|(_, next)| *next);
        let accepted = if is_pictographic(c) || is_regional_indicator(c) {
            true
        } else if is_emoji_modifier(c) {
            end > 0
        } else {
            // Keycaps: 1️⃣ is '1', U+FE0F, U+20E3.
            matches!(c, '0'..='9' | '#' | '*') && matches!(next, Some('\u{FE0F}' | '\u{20E3}'))
        };
        if !accepted {
            break;
        }
        end = index + c.len_utf8();
    }
    name.split_at(end)
}

fn is_pictographic(c: char) -> bool {
    matches!(
        c as u32,
        0x00A9
            | 0x00AE
            | 0x203C
            | 0x2049
            | 0x2122
            | 0x2139
            | 0x2194..=0x2199
            | 0x21A9..=0x21AA
            | 0x231A..=0x231B
            | 0x2328
            | 0x23CF
            | 0x23E9..=0x23F3
            | 0x23F8..=0x23FA
            | 0x24C2
            | 0x25AA..=0x25AB
            | 0x25B6
            | 0x25C0
            | 0x25FB..=0x25FE
            | 0x2600..=0x27BF
            | 0x2934..=0x2935
            | 0x2B05..=0x2B07
            | 0x2B1B..=0x2B1C
            | 0x2B50
            | 0x2B55
            | 0x3030
            | 0x303D
            | 0x3297
            | 0x3299
            | 0x1F000..=0x1F1E5
            | 0x1F200..=0x1FAFF
    )
}

fn is_regional_indicator(c: char) -> bool {
    matches!(c as u32, 0x1F1E6..=0x1F1FF)
}

/// Parts of an emoji that never stand alone: joiner, variation selectors,
/// keycap, skin tones, and tag characters.
fn is_emoji_modifier(c: char) -> bool {
    matches!(
        c as u32,
        0x200D | 0xFE0E | 0xFE0F | 0x20E3 | 0x1F3FB..=0x1F3FF | 0xE0020..=0xE007F
    )
}

#[cfg(test)]
mod tests {
    use super::*;

    fn channel(id: u64, name: &str, kind: ChannelKind) -> ChannelInfo {
        ChannelInfo {
            id,
            name: name.to_owned(),
            kind,
            position: id as i32,
            parent_id: None,
        }
    }

    #[test]
    fn splits_leading_emoji() {
        assert_eq!(split_leading_emoji("💬・general"), ("💬", "・general"));
        assert_eq!(split_leading_emoji("general"), ("", "general"));
        assert_eq!(split_leading_emoji("1-rules"), ("", "1-rules"));
        assert_eq!(split_leading_emoji("1️⃣rules"), ("1️⃣", "rules"));
        assert_eq!(split_leading_emoji("❄️┃snow"), ("❄️", "┃snow"));
        assert_eq!(split_leading_emoji("🏳️‍🌈pride"), ("🏳️‍🌈", "pride"));
        assert_eq!(split_leading_emoji("👋🏽hi"), ("👋🏽", "hi"));
        assert_eq!(split_leading_emoji("🇹🇭-thai"), ("🇹🇭", "-thai"));
        assert_eq!(split_leading_emoji("🎮🎧 gaming"), ("🎮🎧", " gaming"));
        assert_eq!(split_leading_emoji("・x"), ("", "・x"));
    }

    #[test]
    fn builds_themed_names() {
        let options = ThemeOptions::default();
        let text = ChannelKind::Text;
        assert_eq!(
            themed_name("💬・general", "🎄", &options, text),
            "🎄・general"
        );
        assert_eq!(themed_name("general", "🎄", &options, text), "🎄・general");
        assert_eq!(
            themed_name("Voice Chat", "🎄", &options, ChannelKind::Voice),
            "🎄・Voice Chat"
        );
        assert_eq!(
            themed_name("🔊 Voice Chat", "🎄", &options, ChannelKind::Voice),
            "🎄 Voice Chat"
        );
        let prefix = ThemeOptions {
            mode: EmojiMode::Prefix,
            separator: "┃".to_owned(),
            ..ThemeOptions::default()
        };
        assert_eq!(
            themed_name("💬・general", "🎄", &prefix, text),
            "🎄💬・general"
        );
        assert_eq!(themed_name("general", "🎄", &prefix, text), "🎄┃general");
        let long = "a".repeat(120);
        assert_eq!(
            themed_name(&long, "🎄", &options, text).chars().count(),
            MAX_NAME_CHARS
        );
    }

    #[test]
    fn switches_and_restores() {
        let christmas = find_theme("christmas").unwrap();
        let channels = vec![
            channel(1, "💬・general", ChannelKind::Text),
            channel(2, "memes", ChannelKind::Text),
            channel(3, "Lounge", ChannelKind::Voice),
        ];
        let options = ThemeOptions::default();
        let plan_on = plan(
            &GuildThemeState::default(),
            &channels,
            Some(christmas),
            &options,
            1000,
        );
        let names: Vec<&str> = plan_on.entries.iter().map(|e| e.desired.as_str()).collect();
        assert_eq!(names, ["🎄・general", "🎅・memes", "❄️・Lounge"]);
        assert_eq!(plan_on.next.active.as_deref(), Some("christmas"));
        assert_eq!(plan_on.next.switches, [1000]);
        assert_eq!(plan_on.next.channels.len(), 3);

        // Someone renames channel 2 while the theme is on.
        let themed = vec![
            channel(1, "🎄・general", ChannelKind::Text),
            channel(2, "🎅・dank-memes", ChannelKind::Text),
            channel(3, "❄️・Lounge", ChannelKind::Voice),
        ];
        let plan_off = plan(&plan_on.next, &themed, None, &options, 1100);
        let restored: Vec<&str> = plan_off
            .entries
            .iter()
            .map(|e| e.desired.as_str())
            .collect();
        assert_eq!(restored, ["💬・general", "🎅・dank-memes", "Lounge"]);
        assert!(plan_off.entries[1].renamed_by_someone);
        assert!(!plan_off.entries[1].needs_rename());
        assert_eq!(plan_off.next.active, None);
        assert!(plan_off.next.channels.is_empty());
        assert_eq!(plan_off.next.switches, [1000, 1100]);
        assert_eq!(plan_off.next.wait_before_switch(1200), Some(400));
        assert_eq!(plan_off.next.wait_before_switch(1600), None);

        // A failed rename keeps the old record.
        assert_eq!(
            plan_off.entries[0].record_if_failed,
            Some(ChannelRecord {
                original: "💬・general".to_owned(),
                applied: "🎄・general".to_owned(),
            })
        );
    }

    #[test]
    fn switching_between_themes_starts_from_the_original_names() {
        let options = ThemeOptions {
            cycle: false,
            include_voice: false,
            ..ThemeOptions::default()
        };
        let channels = vec![
            channel(1, "general", ChannelKind::Text),
            channel(2, "Lounge", ChannelKind::Voice),
        ];
        let first = plan(
            &GuildThemeState::default(),
            &channels,
            find_theme("christmas"),
            &options,
            0,
        );
        let themed = vec![
            channel(1, "🎄・general", ChannelKind::Text),
            channel(2, "Lounge", ChannelKind::Voice),
        ];
        let second = plan(&first.next, &themed, find_theme("new_year"), &options, 1);
        assert_eq!(second.entries[0].desired, "🎆・general");
        assert!(!second.entries[1].included);
        assert!(!second.entries[1].needs_rename());
        assert_eq!(second.next.channels["1"].original, "general");

        // Nothing to rename: not counted as a switch.
        let again = plan(
            &second.next,
            &themed_after(&second),
            find_theme("new_year"),
            &options,
            2,
        );
        assert_eq!(again.renames().count(), 0);
        assert_eq!(again.next.switches, [0, 1]);
    }

    fn themed_after(plan: &Plan) -> Vec<ChannelInfo> {
        plan.entries
            .iter()
            .map(|entry| channel(entry.channel_id, &entry.desired, entry.kind))
            .collect()
    }

    #[test]
    fn reads_settings_with_defaults() {
        let settings = serde_json::json!({
            "emoji_mode": "prefix",
            "include_voice": false,
            "excluded_channels": ["5", "x"],
        });
        let options = ThemeOptions::from_settings(settings.as_object().unwrap());
        assert_eq!(options.mode, EmojiMode::Prefix);
        assert!(!options.include_voice);
        assert!(options.include_categories);
        assert_eq!(options.separator, "・");
        assert_eq!(options.excluded, HashSet::from([5]));
        assert!(!options.is_custom());
        let rules = options.rules(find_theme("christmas").unwrap());
        assert!(!rules.includes(&channel(5, "x", ChannelKind::Text)));
        assert!(!rules.includes(&channel(6, "x", ChannelKind::Other)));
        assert!(!rules.includes(&channel(7, "x", ChannelKind::Voice)));
        assert!(rules.includes(&channel(8, "x", ChannelKind::Category)));
    }

    fn custom_options(custom: Value) -> ThemeOptions {
        let settings = serde_json::json!({ "setup": "custom", "custom_themes": custom });
        ThemeOptions::from_settings(settings.as_object().unwrap())
    }

    #[test]
    fn splits_decoration() {
        assert_eq!(strip_decoration("💬・general"), "general");
        assert_eq!(strip_decoration("🎄┃gifts"), "gifts");
        assert_eq!(strip_decoration("🎄general"), "general");
        assert_eq!(strip_decoration("general"), "general");
        assert_eq!(separator_of("💬・general"), "・");
        assert_eq!(separator_of("💬general"), "");
        assert_eq!(separator_of("general"), "");
        assert!(is_single_emoji("🏳️‍🌈"));
        assert!(is_single_emoji("❄️"));
        assert!(!is_single_emoji("a"));
        assert!(!is_single_emoji("🎄x"));
        assert!(!is_single_emoji(""));
    }

    #[test]
    fn plans_a_custom_theme() {
        let options = custom_options(serde_json::json!({
            "christmas": {
                "name": "Winter Fest",
                "emojis": [
                    { "emoji": "⛄" },
                    { "emoji": "🎄", "enabled": false },
                    { "emoji": "🦌" }
                ],
                "separator": "┃",
                "include_voice": false,
                "channels": {
                    "2": { "enabled": false },
                    "3": { "emoji": "🦌", "name": "Reindeer Talk" },
                    "4": { "emoji": "🎄" },
                    "7": { "emoji": "🐰" },
                    "8": { "emoji": "" },
                    "9": { "emoji": "", "name": "plain" }
                }
            }
        }));
        assert!(options.is_custom());
        let christmas = find_theme("christmas").unwrap();
        assert_eq!(options.display_name(christmas), "Winter Fest");
        assert_eq!(
            options.display_name(find_theme("easter").unwrap()),
            "Easter"
        );
        assert_eq!(options.rules(christmas).main_emoji(), Some("⛄"));

        let channels = vec![
            channel(1, "💬・general", ChannelKind::Text),
            channel(2, "rules", ChannelKind::Text),
            channel(3, "memes", ChannelKind::Text),
            channel(4, "art", ChannelKind::Text),
            channel(5, "Lounge", ChannelKind::Voice),
            channel(6, "Info", ChannelKind::Category),
            channel(7, "eggs", ChannelKind::Text),
            channel(8, "🎄・news", ChannelKind::Text),
            channel(9, "faq", ChannelKind::Text),
        ];
        let plan = plan(
            &GuildThemeState::default(),
            &channels,
            Some(christmas),
            &options,
            0,
        );
        let desired: Vec<&str> = plan.entries.iter().map(|e| e.desired.as_str()).collect();
        // The emoji that is off is never used: channel 4 asked for it and
        // gets the next one in turn instead. Channel 7 picked an emoji from
        // another theme; 8 and 9 asked for no emoji.
        assert_eq!(
            desired,
            [
                "⛄┃general",
                "rules",
                "🦌┃reindeer-talk",
                "⛄┃art",
                "Lounge",
                "🦌┃Info",
                "🐰┃eggs",
                "news",
                "plain"
            ]
        );
        assert!(!plan.entries[1].included);
        assert!(!plan.entries[4].included);
        assert_eq!(plan.next.channels["1"].original, "💬・general");

        // Themes without changes use their own emojis and the defaults.
        let easter = plan_for(&options, "easter", &channels);
        assert_eq!(easter[0], "🐣・general");
        assert_eq!(easter[1], "🥚・rules");
        assert_eq!(easter[4], "🌼・Lounge");
    }

    fn plan_for(options: &ThemeOptions, theme: &str, channels: &[ChannelInfo]) -> Vec<String> {
        plan(
            &GuildThemeState::default(),
            channels,
            find_theme(theme),
            options,
            0,
        )
        .entries
        .into_iter()
        .map(|entry| entry.desired)
        .collect()
    }

    #[test]
    fn validates_custom_themes() {
        let channels = vec![channel(1, "general", ChannelKind::Text)];
        let check = |value: Value| validate_custom(&value, &channels);

        // Defaults and unknown channels are dropped.
        let clean = check(serde_json::json!({
            "christmas": {
                "name": " Christmas ",
                "separator": "・",
                "include_voice": true,
                "emojis": THEMES[0].emojis.iter().map(|e| serde_json::json!({ "emoji": e })).collect::<Vec<_>>(),
                "channels": { "1": { "enabled": true }, "99": { "enabled": false } }
            },
            "easter": { "separator": "┃", "channels": { "1": { "name": " Eggs ", "emoji": "" } } }
        }))
        .unwrap();
        assert_eq!(
            clean,
            serde_json::json!({
                "easter": { "separator": "┃", "channels": { "1": { "enabled": true, "random": false, "emoji": "", "name": "Eggs" } } }
            })
        );

        assert!(check(serde_json::json!({ "nope": {} })).is_err());
        assert!(check(serde_json::json!({ "easter": { "emojis": [] } })).is_err());
        assert!(check(serde_json::json!({ "easter": { "emojis": [{ "emoji": "x" }] } })).is_err());
        assert!(
            check(serde_json::json!({ "easter": { "emojis": [{ "emoji": "🐣" }, { "emoji": "🐣" }] } }))
                .is_err()
        );
        assert!(check(serde_json::json!({ "easter": { "separator": "-----" } })).is_err());
        assert!(check(serde_json::json!({ "easter": { "name": "x".repeat(33) } })).is_err());
        assert!(check(serde_json::json!({ "easter": { "colour": "red" } })).is_err());
        assert!(
            check(serde_json::json!({ "easter": { "channels": { "1": { "emoji": "🐣 hi" } } } }))
                .is_err()
        );
    }

    #[test]
    fn keeps_the_active_themes_applied_names() {
        let saved = serde_json::json!({
            "custom_themes": {
                "christmas": { "channels": { "1": { "emoji": "🎅", "name": "santa" } } }
            }
        });
        let mut new = serde_json::json!({
            "custom_themes": {
                "christmas": {
                    "separator": "┃",
                    "channels": {
                        "1": { "emoji": "🎄", "name": "tree", "random": true },
                        "2": { "name": "new" }
                    }
                },
                "easter": { "channels": { "1": { "name": "eggs" } } }
            }
        });
        let new = new.as_object_mut().unwrap();
        keep_applied(new, saved.as_object().unwrap(), "christmas");
        assert_eq!(
            Value::Object(new.clone()),
            serde_json::json!({
                "custom_themes": {
                    "christmas": {
                        "separator": "┃",
                        "channels": {
                            "1": { "enabled": true, "random": true, "emoji": "🎅", "name": "santa" }
                        }
                    },
                    "easter": { "channels": { "1": { "enabled": true, "random": false, "name": "eggs" } } }
                }
            })
        );

        // Nothing left: the key goes.
        let mut only_active = serde_json::json!({
            "custom_themes": { "christmas": { "channels": { "2": { "name": "x" } } } }
        });
        let only_active = only_active.as_object_mut().unwrap();
        keep_applied(only_active, &Map::new(), "christmas");
        assert!(only_active.is_empty());
    }

    #[test]
    fn changes_original_names_while_themed() {
        let dir = std::env::temp_dir().join(format!("fluffs-originals-{}", std::process::id()));
        let _ = std::fs::remove_dir_all(&dir);
        let channels = vec![
            channel(1, "🎄・general", ChannelKind::Text),
            channel(2, "rules", ChannelKind::Text),
        ];
        let edit = |id: &str, name: &str| BTreeMap::from([(id.to_owned(), name.to_owned())]);

        // No theme on yet.
        assert!(matches!(
            set_originals(&dir, 1, &edit("1", "chat"), &channels),
            Err(OriginalsError::Invalid(_))
        ));
        assert!(set_originals(&dir, 1, &BTreeMap::new(), &channels).is_ok());

        let mut state = GuildThemeState {
            active: Some("christmas".to_owned()),
            ..GuildThemeState::default()
        };
        state.set_record(
            1,
            Some(ChannelRecord {
                original: "💬・general".to_owned(),
                applied: "🎄・general".to_owned(),
            }),
        );
        save(&dir, 1, &state).unwrap();

        set_originals(&dir, 1, &edit("1", " 🗨️・Main Chat "), &channels).unwrap();
        let loaded = load(&dir, 1);
        assert_eq!(loaded.channels["1"].original, "🗨️・main-chat");
        assert_eq!(loaded.channels["1"].applied, "🎄・general");

        // Channel 2 is not themed; empty names are refused.
        assert!(set_originals(&dir, 1, &edit("2", "x"), &channels).is_err());
        assert!(set_originals(&dir, 1, &edit("1", "  "), &channels).is_err());
        let _ = std::fs::remove_dir_all(&dir);
    }

    #[test]
    fn saves_and_loads_per_guild() {
        let dir = std::env::temp_dir().join(format!("fluffs-themes-{}", std::process::id()));
        let _ = std::fs::remove_dir_all(&dir);
        let mut state = GuildThemeState {
            active: Some("halloween".to_owned()),
            ..GuildThemeState::default()
        };
        state.set_record(
            7,
            Some(ChannelRecord {
                original: "a".to_owned(),
                applied: "🎃・a".to_owned(),
            }),
        );
        save(&dir, 1, &state).unwrap();
        save(&dir, 2, &GuildThemeState::default()).unwrap();
        let loaded = load(&dir, 1);
        assert_eq!(loaded.active.as_deref(), Some("halloween"));
        assert_eq!(loaded.channels["7"].applied, "🎃・a");
        assert_eq!(load_all(&dir).len(), 1);
    }
}
