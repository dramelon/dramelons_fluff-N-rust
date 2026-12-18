//! What the dashboard knows about each slash command: its description,
//! subcommands, and per-server settings, plus the server features that are
//! not commands. The bot registers its commands with these descriptions, so
//! Discord and the dashboard say the same thing.
//!
//! Add a command here when it is ported. Its `settings` appear on
//! `bot.furred.site/servers/<id>/configs/<name>`, are checked by `validate`,
//! and are saved by `guild_settings`; the command reads them back with
//! `guild_settings::load_with_defaults`.

use std::collections::HashSet;

use serde::Serialize;
use serde_json::{Map, Value};

use crate::core::services::{
    channel_theme as theme,
    guilds::{ChannelInfo, ChannelKind},
};

#[derive(Debug, Serialize)]
pub struct CommandInfo {
    pub name: &'static str,
    pub description: &'static str,
    /// Folder under `src/bot/commands/`: `fun`, `qol`, `admin`, `minecraft`.
    pub category: &'static str,
    /// Material Symbols icon name for the dashboard.
    pub icon: &'static str,
    /// Discord permission a member needs to see the command, if any.
    pub required_permission: Option<&'static str>,
    pub subcommands: &'static [SubcommandInfo],
    pub settings: &'static [SettingInfo],
}

#[derive(Debug, Serialize)]
pub struct SubcommandInfo {
    pub name: &'static str,
    pub description: &'static str,
    /// How it is typed, for the dashboard: `/theme switch theme:<theme>`.
    pub usage: &'static str,
}

#[derive(Debug, Serialize)]
pub struct SettingInfo {
    pub key: &'static str,
    pub label: &'static str,
    pub description: &'static str,
    /// Shown on the dashboard only while another setting has a value (it is
    /// still saved and used either way).
    pub visible_when: Option<Condition>,
    #[serde(flatten)]
    pub kind: SettingKind,
}

/// `key` has the value `value` (a select setting).
#[derive(Debug, Serialize)]
pub struct Condition {
    pub key: &'static str,
    pub value: &'static str,
}

/// A setting's type, default, and allowed values. Serialized with a `type`
/// field (`toggle`, `select`, `channels`, `custom`) for the dashboard.
#[derive(Debug, Serialize)]
#[serde(tag = "type", rename_all = "snake_case")]
pub enum SettingKind {
    /// Shown as an Off/On switch.
    Toggle { default: bool },
    Select {
        options: &'static [SelectOption],
        default: &'static str,
        /// `switch`: a row of options to click (`CustomModal.createSwitch`;
        /// it becomes a dropdown when too wide); `dropdown`: a list.
        style: SelectStyle,
    },
    /// A list of the server's channels, saved as id strings.
    Channels {
        /// Kinds that may be picked; empty means every kind.
        kinds: &'static [ChannelKind],
        max: usize,
    },
    /// A JSON object edited by a command's own editor on the dashboard
    /// (`SETTING_EDITORS[editor]` in command_config.js) and checked by
    /// `validate_custom`.
    Custom { editor: &'static str },
}

#[derive(Debug, Serialize)]
#[serde(rename_all = "snake_case")]
pub enum SelectStyle {
    Switch,
    Dropdown,
}

#[derive(Debug, Serialize)]
pub struct SelectOption {
    pub value: &'static str,
    pub label: &'static str,
}

/// A server feature that is not a command, shown under "Other
/// configurations".
#[derive(Debug, Serialize)]
pub struct FeatureInfo {
    pub key: &'static str,
    pub name: &'static str,
    pub description: &'static str,
    pub icon: &'static str,
    /// False until it is ported.
    pub available: bool,
}

pub static COMMANDS: &[CommandInfo] = &[
    CommandInfo {
        name: "ping",
        description: "Check the bot's gateway latency",
        category: "fun",
        icon: "network_ping",
        required_permission: None,
        subcommands: &[],
        settings: &[],
    },
    CommandInfo {
        name: "theme",
        description: "Switch every channel's emoji to a seasonal theme, and back",
        category: "qol",
        icon: "palette",
        required_permission: Some("Manage Channels"),
        subcommands: &[
            SubcommandInfo {
                name: "switch",
                description: "Put a theme's emoji in every channel name, or restore the original names",
                usage: "/theme switch theme:<theme | Original names>",
            },
            SubcommandInfo {
                name: "config",
                description: "Open these settings on the dashboard",
                usage: "/theme config",
            },
        ],
        settings: &[
            SettingInfo {
                key: theme::SETTING_SETUP,
                label: "Setup",
                description: "Default uses the simple settings below for every theme. Custom lets you set each theme's name, emoji preset, separator, and every channel's new name and emoji.",
                visible_when: None,
                kind: SettingKind::Select {
                    options: &[
                        SelectOption {
                            value: theme::SETUP_DEFAULT,
                            label: "Default",
                        },
                        SelectOption {
                            value: theme::SETUP_CUSTOM,
                            label: "Custom",
                        },
                    ],
                    default: theme::SETUP_DEFAULT,
                    style: SelectStyle::Switch,
                },
            },
            SettingInfo {
                key: theme::SETTING_EMOJI_MODE,
                label: "Existing emoji",
                description: "When a name already starts with an emoji: replace it (💬・general → 🎄・general) or keep it (💬・general → 🎄💬・general).",
                visible_when: DEFAULT_SETUP,
                kind: SettingKind::Select {
                    options: &[
                        SelectOption {
                            value: "replace",
                            label: "Replace",
                        },
                        SelectOption {
                            value: "prefix",
                            label: "Keep",
                        },
                    ],
                    default: "replace",
                    style: SelectStyle::Switch,
                },
            },
            SettingInfo {
                key: theme::SETTING_SEPARATOR,
                label: "Separator",
                description: "Goes between the theme emoji and a name that had no emoji.",
                visible_when: DEFAULT_SETUP,
                kind: SettingKind::Select {
                    options: &[
                        SelectOption {
                            value: "・",
                            label: "・ (🎄・general)",
                        },
                        SelectOption {
                            value: "┃",
                            label: "┃ (🎄┃general)",
                        },
                        SelectOption {
                            value: "｜",
                            label: "｜ (🎄｜general)",
                        },
                        SelectOption {
                            value: "-",
                            label: "- (🎄-general)",
                        },
                        SelectOption {
                            value: "",
                            label: "None (🎄general)",
                        },
                    ],
                    default: "・",
                    style: SelectStyle::Dropdown,
                },
            },
            SettingInfo {
                key: theme::SETTING_CYCLE_EMOJIS,
                label: "Mix the theme's emojis",
                description: "Give channels the theme's emojis in turn (🎄 🎅 ❄️ …). Off: every channel gets the main emoji.",
                visible_when: DEFAULT_SETUP,
                kind: SettingKind::Toggle { default: true },
            },
            SettingInfo {
                key: theme::SETTING_INCLUDE_CATEGORIES,
                label: "Theme categories",
                description: "Rename categories too.",
                visible_when: DEFAULT_SETUP,
                kind: SettingKind::Toggle { default: true },
            },
            SettingInfo {
                key: theme::SETTING_INCLUDE_VOICE,
                label: "Theme voice and stage channels",
                description: "Rename voice and stage channels too.",
                visible_when: DEFAULT_SETUP,
                kind: SettingKind::Toggle { default: true },
            },
            SettingInfo {
                key: theme::SETTING_EXCLUDED_CHANNELS,
                label: "Channels to leave alone",
                description: "These channels keep their names when a theme is switched on.",
                visible_when: DEFAULT_SETUP,
                kind: SettingKind::Channels {
                    kinds: &[],
                    max: 500,
                },
            },
            SettingInfo {
                key: theme::SETTING_CUSTOM_THEMES,
                label: "Custom themes",
                description: "Pick a theme, then change its name, emoji preset, separator, and each channel's new name and emoji.",
                visible_when: CUSTOM_SETUP,
                kind: SettingKind::Custom {
                    editor: "theme_custom",
                },
            },
        ],
    },
];

const DEFAULT_SETUP: Option<Condition> = Some(Condition {
    key: theme::SETTING_SETUP,
    value: theme::SETUP_DEFAULT,
});
const CUSTOM_SETUP: Option<Condition> = Some(Condition {
    key: theme::SETTING_SETUP,
    value: theme::SETUP_CUSTOM,
});

pub static FEATURES: &[FeatureInfo] = &[
    FeatureInfo {
        key: "temp_voice",
        name: "Temporary voice channels",
        description: "Join a trigger channel to get your own voice room, removed when it empties.",
        icon: "record_voice_over",
        available: false,
    },
    FeatureInfo {
        key: "leveling",
        name: "Levels and level-up alerts",
        description: "Earn XP by chatting, and choose where level-up messages go.",
        icon: "military_tech",
        available: false,
    },
    FeatureInfo {
        key: "welcome",
        name: "Welcome messages",
        description: "Greet new members with a custom message and card.",
        icon: "waving_hand",
        available: false,
    },
];

pub fn find(name: &str) -> Option<&'static CommandInfo> {
    COMMANDS.iter().find(|command| command.name == name)
}

impl SettingInfo {
    pub fn default_value(&self) -> Value {
        match &self.kind {
            SettingKind::Toggle { default } => Value::Bool(*default),
            SettingKind::Select { default, .. } => Value::String((*default).to_owned()),
            SettingKind::Channels { .. } => Value::Array(Vec::new()),
            SettingKind::Custom { .. } => Value::Object(Map::new()),
        }
    }
}

impl CommandInfo {
    pub fn setting(&self, key: &str) -> Option<&'static SettingInfo> {
        self.settings.iter().find(|setting| setting.key == key)
    }

    /// `saved` with every missing or invalid setting replaced by
    /// its default; keys that are not settings are dropped.
    pub fn with_defaults(&self, saved: &Map<String, Value>) -> Map<String, Value> {
        self.settings
            .iter()
            .map(|setting| {
                let value = saved
                    .get(setting.key)
                    .filter(|value| setting.accepts_shape(value))
                    .cloned()
                    .unwrap_or_else(|| setting.default_value());
                (setting.key.to_owned(), value)
            })
            .collect()
    }

    /// Checks settings sent from the dashboard. Returns only the settings
    /// that differ from their defaults, ready to save; `channels` are the
    /// server's channels, which channel settings must come from.
    pub fn validate(
        &self,
        input: &Map<String, Value>,
        channels: &[ChannelInfo],
    ) -> Result<Map<String, Value>, String> {
        let mut clean = Map::new();
        for (key, value) in input {
            let Some(setting) = self.setting(key) else {
                return Err(format!("/{} has no setting named '{key}'.", self.name));
            };
            let value = setting.validate(value, channels)?;
            if value != setting.default_value() {
                clean.insert(key.clone(), value);
            }
        }
        Ok(clean)
    }
}

impl SettingInfo {
    /// The value has the right JSON type (not a full check).
    fn accepts_shape(&self, value: &Value) -> bool {
        match &self.kind {
            SettingKind::Toggle { .. } => value.is_boolean(),
            SettingKind::Select { options, .. } => value
                .as_str()
                .is_some_and(|value| options.iter().any(|option| option.value == value)),
            SettingKind::Channels { .. } => value.is_array(),
            SettingKind::Custom { .. } => value.is_object(),
        }
    }

    fn validate(&self, value: &Value, channels: &[ChannelInfo]) -> Result<Value, String> {
        let label = self.label;
        match &self.kind {
            SettingKind::Toggle { .. } => value
                .as_bool()
                .map(Value::Bool)
                .ok_or_else(|| format!("'{label}' must be on or off.")),
            SettingKind::Select { options, .. } => value
                .as_str()
                .filter(|value| options.iter().any(|option| option.value == *value))
                .map(|value| Value::String(value.to_owned()))
                .ok_or_else(|| format!("'{label}' must be one of its options.")),
            SettingKind::Custom { editor } => match *editor {
                "theme_custom" => theme::validate_custom(value, channels),
                _ => Err(format!("'{label}' cannot be changed here.")),
            },
            SettingKind::Channels { kinds, max } => {
                let Some(ids) = value.as_array() else {
                    return Err(format!("'{label}' must be a list of channels."));
                };
                if ids.len() > *max {
                    return Err(format!("'{label}' can hold at most {max} channels."));
                }
                let mut seen = HashSet::new();
                let mut clean = Vec::new();
                for id in ids {
                    let id = id
                        .as_str()
                        .and_then(|id| id.parse::<u64>().ok())
                        .ok_or_else(|| format!("'{label}' has a channel id that is not valid."))?;
                    let channel = channels
                        .iter()
                        .find(|channel| channel.id == id)
                        .ok_or_else(|| {
                            format!("'{label}' has a channel that is not in this server.")
                        })?;
                    if !kinds.is_empty() && !kinds.contains(&channel.kind) {
                        return Err(format!("'{label}' cannot hold #{}.", channel.name));
                    }
                    if seen.insert(id) {
                        clean.push(Value::String(id.to_string()));
                    }
                }
                Ok(Value::Array(clean))
            }
        }
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    use serde_json::json;

    fn channels() -> Vec<ChannelInfo> {
        vec![ChannelInfo {
            id: 5,
            name: "general".to_owned(),
            kind: ChannelKind::Text,
            position: 0,
            parent_id: None,
        }]
    }

    #[test]
    fn every_command_name_is_unique_and_discord_valid() {
        let mut names = HashSet::new();
        for command in COMMANDS {
            assert!(names.insert(command.name), "{}", command.name);
            assert!(command.name.len() <= 32);
            assert!(
                command.description.chars().count() <= 100,
                "{}",
                command.name
            );
            for subcommand in command.subcommands {
                assert!(subcommand.description.chars().count() <= 100);
            }
        }
    }

    #[test]
    fn validates_settings_and_keeps_only_changes() {
        let theme = find("theme").unwrap();
        let input = json!({
            "emoji_mode": "prefix",
            "include_voice": true,
            "excluded_channels": ["5", "5"],
        });
        let clean = theme
            .validate(input.as_object().unwrap(), &channels())
            .unwrap();
        assert_eq!(
            Value::Object(clean),
            json!({ "emoji_mode": "prefix", "excluded_channels": ["5"] })
        );

        for bad in [
            json!({ "nope": true }),
            json!({ "emoji_mode": "sideways" }),
            json!({ "include_voice": "yes" }),
            json!({ "excluded_channels": ["6"] }),
            json!({ "excluded_channels": [5] }),
        ] {
            assert!(
                theme
                    .validate(bad.as_object().unwrap(), &channels())
                    .is_err(),
                "{bad}"
            );
        }
    }

    #[test]
    fn fills_in_defaults() {
        let theme = find("theme").unwrap();
        let saved = json!({ "separator": "┃", "include_voice": "broken", "old": 1 });
        let full = theme.with_defaults(saved.as_object().unwrap());
        assert_eq!(full["separator"], "┃");
        assert_eq!(full["include_voice"], true);
        assert_eq!(full["excluded_channels"], json!([]));
        assert!(!full.contains_key("old"));
    }

    #[test]
    fn checks_the_custom_setup() {
        let theme = find("theme").unwrap();
        let input = json!({
            "setup": "custom",
            "custom_themes": {
                "easter": { "separator": "・" },
                "halloween": { "name": "Spooky", "channels": { "5": { "enabled": false } } }
            }
        });
        let clean = theme
            .validate(input.as_object().unwrap(), &channels())
            .unwrap();
        assert_eq!(
            Value::Object(clean),
            json!({
                "setup": "custom",
                "custom_themes": {
                    "halloween": { "name": "Spooky", "channels": { "5": { "enabled": false, "random": false } } }
                }
            })
        );

        // Nothing changed: the setting is not stored.
        let unchanged = json!({ "custom_themes": { "easter": {} } });
        let clean = theme
            .validate(unchanged.as_object().unwrap(), &channels())
            .unwrap();
        assert!(clean.is_empty());

        assert!(
            theme
                .validate(
                    json!({ "custom_themes": [] }).as_object().unwrap(),
                    &channels()
                )
                .is_err()
        );
        assert!(
            theme
                .validate(
                    json!({ "setup": "fancy" }).as_object().unwrap(),
                    &channels()
                )
                .is_err()
        );
        let full = theme.with_defaults(&Map::new());
        assert_eq!(full["setup"], "default");
        assert_eq!(full["custom_themes"], json!({}));
    }
}
