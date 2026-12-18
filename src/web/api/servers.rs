//! Bot dashboard server APIs (bot.furred.site), read by the `/servers`
//! pages:
//!
//! - `GET /v1/bot/servers?section=managed|inviteable&q=&page=`: one page
//!   (`PER_PAGE` servers) of a section of the server list, filtered by name
//!   or id. `managed`: servers the bot is in that the viewer may configure.
//!   `inviteable`: the viewer's servers without the bot.
//! - `GET /v1/bot/servers/{guild_id}`: a server, its commands, and its other
//!   configurations.
//! - `GET /v1/bot/servers/{guild_id}/configs/{command}`: a command's
//!   settings (schema and values), the server's channels, and, for
//!   `/theme`, the theme status and previews.
//! - `POST` on the same path, `{ "settings": { "<key>": <value> } }`: save
//!   them (missing keys go back to their defaults), then answer like `GET`.
//!   For `/theme`, `"theme_originals": { "<channel id>": "<name>" }` also
//!   changes the names themed channels go back to, and in the Custom setup
//!   the active theme's applied names and emojis in `custom_themes` are
//!   kept as they were.
//! - `POST /v1/bot/servers/{guild_id}/configs/theme/apply`,
//!   `{ "theme": "<id>" | "default" }`: start a switch (the bot runs it);
//!   `202` with the job, whose progress `GET .../configs/theme` shows.
//! - `GET /v1/bot/servers/{guild_id}/configs/theme/preview?theme=<id>`:
//!   every channel a switch to that theme would rename, with the saved
//!   settings (`GET .../configs/theme` has only the first few).
//!
//! Until Discord login is ported only local viewers (`LOCAL_ACCESS`) get
//! in, and they see every server the bot is in; `inviteable` needs a
//! user's own server list, so it is empty with `needs_login`.
//!
//! Server and channel names are NOT HTML-escaped: pages insert them as text.

use std::{
    collections::{BTreeMap, HashMap},
    time::SystemTime,
};

use hyper::{Request, StatusCode, body::Incoming};
use serde::{Deserialize, Serialize};
use serde_json::{Map, Value};

use crate::core::services::{
    channel_theme::{self, GuildThemeState, OriginalsError, RESTORE_ID, Theme, ThemeOptions},
    command_catalog::{self, CommandInfo, FEATURES, FeatureInfo, SubcommandInfo},
    guild_settings,
    guilds::{self, ChannelInfo, ChannelKind, GuildInfo},
    theme_switcher::{JobStatus, SwitchJob},
};
use crate::web::{
    WebState,
    middleware::auth::Viewer,
    response::{self, HttpResponse},
    route_pattern::Params,
};

/// Servers per page of the server list.
const PER_PAGE: usize = 50;
/// Longest search text, in characters; the rest is ignored.
const MAX_SEARCH_CHARS: usize = 100;
/// Channels shown in each theme's preview.
const PREVIEW_CHANNELS: usize = 8;

#[derive(Serialize)]
struct ServerList {
    section: &'static str,
    query: String,
    page: usize,
    pages: usize,
    per_page: usize,
    total: usize,
    items: Vec<ServerItem>,
    /// The bot's invite link for any server, once the bot has connected.
    invite_url: Option<String>,
    /// `local` (sees every server the bot is in) or `user`.
    viewer: &'static str,
    /// This section needs Discord login, which is not ported yet.
    needs_login: bool,
    /// False until the bot has connected (or with `RUN_BOT=false`).
    bot_online: bool,
    bot_name: Option<String>,
}

#[derive(Serialize)]
struct ServerItem {
    id: String,
    name: String,
    icon_url: Option<String>,
    member_count: u64,
    channel_count: usize,
    theme: Option<ThemeBadge>,
    /// Commands with saved settings.
    configured_commands: usize,
    /// For `inviteable` servers: the invite link for this server.
    invite_url: Option<String>,
}

#[derive(Serialize)]
struct ThemeBadge {
    id: &'static str,
    /// The custom name, if the server set one.
    name: String,
    emoji: String,
}

impl ThemeBadge {
    fn new(theme: &'static Theme, options: &ThemeOptions) -> Self {
        Self {
            id: theme.id,
            name: options.display_name(theme),
            emoji: options
                .rules(theme)
                .main_emoji()
                .unwrap_or(theme.emojis[0])
                .to_owned(),
        }
    }
}

/// A server's `theme` options from its saved settings.
fn theme_options(saved: Option<&Map<String, Value>>) -> ThemeOptions {
    match command_catalog::find("theme") {
        Some(command) => {
            ThemeOptions::from_settings(&command.with_defaults(saved.unwrap_or(&Map::new())))
        }
        None => ThemeOptions::default(),
    }
}

pub fn list(state: &WebState, viewer: Viewer, query: &HashMap<String, String>) -> HttpResponse {
    if !viewer.allows("user") {
        return response::json_error(
            StatusCode::UNAUTHORIZED,
            "Log in with Discord to see your servers.",
        );
    }
    let section = match query.get("section").map(String::as_str) {
        None | Some("managed") => "managed",
        Some("inviteable") => "inviteable",
        Some(_) => {
            return response::json_error(
                StatusCode::BAD_REQUEST,
                "section must be managed or inviteable.",
            );
        }
    };
    let search: String = query
        .get("q")
        .map(|q| q.trim().chars().take(MAX_SEARCH_CHARS).collect())
        .unwrap_or_default();
    let requested_page = query
        .get("page")
        .and_then(|page| page.parse::<usize>().ok())
        .filter(|page| *page >= 1)
        .unwrap_or(1);

    let bot = state.shared.guilds.bot();
    let (summaries, needs_login) = match section {
        "managed" if viewer.sees_every_guild() => (state.shared.guilds.summaries(), false),
        // Needs the viewer's own servers and permissions (Discord login).
        _ => (Vec::new(), true),
    };
    let needle = search.to_lowercase();
    let matching: Vec<_> = summaries
        .into_iter()
        .filter(|guild| {
            needle.is_empty()
                || guild.name.to_lowercase().contains(&needle)
                || guild.id.to_string().starts_with(&needle)
        })
        .collect();

    let total = matching.len();
    let pages = total.div_ceil(PER_PAGE).max(1);
    let page = requested_page.min(pages);
    let themes = channel_theme::load_all(&state.data_dir);
    let settings = guild_settings::load_all(&state.data_dir);
    let items = matching
        .into_iter()
        .skip((page - 1) * PER_PAGE)
        .take(PER_PAGE)
        .map(|guild| {
            let key = guild.id.to_string();
            let saved = settings.get(&key);
            ServerItem {
                theme: themes
                    .get(&key)
                    .and_then(GuildThemeState::active_theme)
                    .map(|theme| {
                        ThemeBadge::new(theme, &theme_options(saved.and_then(|s| s.get("theme"))))
                    }),
                configured_commands: settings.get(&key).map_or(0, |commands| commands.len()),
                id: key,
                name: guild.name,
                icon_url: guild.icon_url,
                member_count: guild.member_count,
                channel_count: guild.channel_count,
                invite_url: None,
            }
        })
        .collect();

    response::json(
        StatusCode::OK,
        &ServerList {
            section,
            query: search,
            page,
            pages,
            per_page: PER_PAGE,
            total,
            items,
            invite_url: bot
                .as_ref()
                .map(|bot| guilds::invite_url(bot.application_id, None)),
            viewer: if viewer.sees_every_guild() {
                "local"
            } else {
                "user"
            },
            needs_login,
            bot_online: bot.is_some(),
            bot_name: bot.map(|bot| bot.name),
        },
    )
}

#[derive(Serialize)]
struct GuildHeader {
    id: String,
    name: String,
    icon_url: Option<String>,
    member_count: u64,
    channel_count: usize,
    text_channel_count: usize,
    voice_channel_count: usize,
    category_count: usize,
}

impl From<&GuildInfo> for GuildHeader {
    fn from(guild: &GuildInfo) -> Self {
        let count = |test: fn(ChannelKind) -> bool| {
            guild
                .channels
                .iter()
                .filter(|channel| test(channel.kind))
                .count()
        };
        Self {
            id: guild.id.to_string(),
            name: guild.name.clone(),
            icon_url: guild.icon_url.clone(),
            member_count: guild.member_count,
            channel_count: guild.channels.len(),
            text_channel_count: count(ChannelKind::has_text_style_name),
            voice_channel_count: count(ChannelKind::is_voice_like),
            category_count: count(|kind| kind == ChannelKind::Category),
        }
    }
}

#[derive(Serialize)]
struct GuildPayload {
    guild: GuildHeader,
    commands: Vec<CommandItem>,
    features: &'static [FeatureInfo],
    theme: Option<ThemeBadge>,
}

#[derive(Serialize)]
struct CommandItem {
    name: &'static str,
    description: &'static str,
    category: &'static str,
    icon: &'static str,
    required_permission: Option<&'static str>,
    subcommands: &'static [SubcommandInfo],
    setting_count: usize,
    /// Has saved settings in this server.
    configured: bool,
    /// A short line about the command's state in this server.
    status: Option<String>,
}

pub fn guild(state: &WebState, viewer: Viewer, params: &Params) -> HttpResponse {
    let guild = match guild_for(state, viewer, params) {
        Ok(guild) => guild,
        Err(response) => return response,
    };
    let saved = guild_settings::load_all(&state.data_dir)
        .remove(&guild.id.to_string())
        .unwrap_or_default();
    let theme = channel_theme::load(&state.data_dir, guild.id)
        .active_theme()
        .map(|theme| ThemeBadge::new(theme, &theme_options(saved.get("theme"))));
    let commands = command_catalog::COMMANDS
        .iter()
        .map(|command| CommandItem {
            name: command.name,
            description: command.description,
            category: command.category,
            icon: command.icon,
            required_permission: command.required_permission,
            subcommands: command.subcommands,
            setting_count: command.settings.len(),
            configured: saved.contains_key(command.name),
            status: (command.name == "theme").then(|| match &theme {
                Some(theme) => format!("{} {} is on", theme.emoji, theme.name),
                None => "Original names".to_owned(),
            }),
        })
        .collect();
    response::json(
        StatusCode::OK,
        &GuildPayload {
            guild: GuildHeader::from(&guild),
            commands,
            features: FEATURES,
            theme,
        },
    )
}

#[derive(Serialize)]
struct CommandConfigPayload {
    guild: GuildHeader,
    command: &'static CommandInfo,
    /// Every setting's current value, defaults filled in.
    values: Map<String, Value>,
    /// Has saved settings (else everything is the default).
    configured: bool,
    /// The server's channels in Discord's order, for channel settings.
    channels: Vec<ChannelItem>,
    /// `/theme` only.
    theme: Option<ThemeExtra>,
}

#[derive(Serialize)]
struct ChannelItem {
    id: String,
    name: String,
    kind: ChannelKind,
    parent_id: Option<String>,
}

#[derive(Serialize)]
struct ThemeExtra {
    active: Option<ThemeBadge>,
    /// Unix seconds of the last switch.
    last_switch: Option<u64>,
    /// Unix seconds when the next switch is allowed; `None`: now.
    next_switch_at: Option<u64>,
    /// Channels that have a themed name now.
    themed_channels: usize,
    /// The saved setup is Custom.
    custom_mode: bool,
    /// The bot is running, so "Apply" can work.
    bot_connected: bool,
    /// The server's latest switch, from the slash command or the dashboard.
    job: Option<JobStatus>,
    themes: &'static [Theme],
    /// Each theme under the saved settings, with its first channels.
    previews: Vec<ThemePreview>,
    /// Every channel the theme could rename, in Discord's order, for the
    /// Custom setup's channel list.
    channels: Vec<ThemeChannel>,
    /// Limits of the Custom setup, for the editor.
    limits: CustomLimits,
}

#[derive(Serialize)]
struct ThemePreview {
    theme: &'static str,
    /// The custom name, if any.
    name: String,
    emoji: String,
    /// Channels a switch to this theme would rename.
    included: usize,
    rows: Vec<PreviewRow>,
}

#[derive(Serialize)]
struct ThemeChannel {
    id: String,
    kind: ChannelKind,
    parent_id: Option<String>,
    /// Its name on Discord now.
    live: String,
    /// Its name without any theme: what a switch starts from and what
    /// "Original names" restores.
    base: String,
    /// `base` split: leading emoji, the separator after it, and the rest.
    base_emoji: String,
    base_separator: String,
    base_name: String,
    /// It has a themed name now (`live` is the theme's, `base` the
    /// original).
    themed: bool,
}

#[derive(Serialize)]
struct CustomLimits {
    preset_emojis: usize,
    theme_name_chars: usize,
    separator_chars: usize,
    channel_name_chars: usize,
    default_separator: &'static str,
}

#[derive(Serialize)]
struct PreviewRow {
    kind: ChannelKind,
    before: String,
    after: String,
}

pub fn command_config(state: &WebState, viewer: Viewer, params: &Params) -> HttpResponse {
    let guild = match guild_for(state, viewer, params) {
        Ok(guild) => guild,
        Err(response) => return response,
    };
    let command = match command_for(params) {
        Ok(command) => command,
        Err(response) => return response,
    };
    command_config_payload(state, &guild, command)
}

#[derive(Deserialize)]
#[serde(deny_unknown_fields)]
struct SettingsChange {
    settings: Map<String, Value>,
    /// `/theme` only: channel id -> the name it goes back to.
    #[serde(default)]
    theme_originals: BTreeMap<String, String>,
}

pub async fn update_command_config(
    state: &WebState,
    viewer: Viewer,
    params: &Params,
    request: Request<Incoming>,
) -> HttpResponse {
    let guild = match guild_for(state, viewer, params) {
        Ok(guild) => guild,
        Err(response) => return response,
    };
    let command = match command_for(params) {
        Ok(command) => command,
        Err(response) => return response,
    };
    if command.settings.is_empty() {
        return response::json_error(
            StatusCode::BAD_REQUEST,
            &format!("/{} has no settings.", command.name),
        );
    }
    let change: SettingsChange = match super::read_json(request).await {
        Ok(change) => change,
        Err(response) => return response,
    };
    let mut clean = match command.validate(&change.settings, &guild.channels) {
        Ok(clean) => clean,
        Err(message) => return response::json_error(StatusCode::BAD_REQUEST, &message),
    };
    if command.name == "theme" {
        let themes = channel_theme::load(&state.data_dir, guild.id);
        let custom = clean
            .get(channel_theme::SETTING_SETUP)
            .and_then(Value::as_str)
            == Some(channel_theme::SETUP_CUSTOM);
        if let (Some(active), true) = (&themes.active, custom) {
            let saved = guild_settings::load(&state.data_dir, guild.id, command.name);
            channel_theme::keep_applied(&mut clean, &saved, active);
        }
        match channel_theme::set_originals(
            &state.data_dir,
            guild.id,
            &change.theme_originals,
            &guild.channels,
        ) {
            Ok(()) => {}
            Err(OriginalsError::Invalid(message)) => {
                return response::json_error(StatusCode::BAD_REQUEST, &message);
            }
            Err(OriginalsError::Storage(error)) => {
                eprintln!("Could not save /theme original names: {error}");
                return response::json_error(
                    StatusCode::INTERNAL_SERVER_ERROR,
                    "The original names could not be saved.",
                );
            }
        }
    } else if !change.theme_originals.is_empty() {
        return response::json_error(
            StatusCode::BAD_REQUEST,
            "theme_originals is only for /theme.",
        );
    }
    if let Err(error) = guild_settings::save(&state.data_dir, guild.id, command.name, clean) {
        eprintln!("Could not save /{} settings: {error}", command.name);
        return response::json_error(
            StatusCode::INTERNAL_SERVER_ERROR,
            "The settings could not be saved.",
        );
    }
    command_config_payload(state, &guild, command)
}

fn command_config_payload(
    state: &WebState,
    guild: &GuildInfo,
    command: &'static CommandInfo,
) -> HttpResponse {
    let saved = guild_settings::load(&state.data_dir, guild.id, command.name);
    let values = command.with_defaults(&saved);
    let theme = (command.name == "theme").then(|| theme_extra(state, guild, &values));
    response::json(
        StatusCode::OK,
        &CommandConfigPayload {
            guild: GuildHeader::from(guild),
            command,
            configured: !saved.is_empty(),
            values,
            channels: guild
                .channels
                .iter()
                .filter(|channel| channel.kind != ChannelKind::Other)
                .map(channel_item)
                .collect(),
            theme,
        },
    )
}

fn theme_extra(state: &WebState, guild: &GuildInfo, values: &Map<String, Value>) -> ThemeExtra {
    let saved = channel_theme::load(&state.data_dir, guild.id);
    let options = ThemeOptions::from_settings(values);
    let now = unix_now();
    let previews = channel_theme::THEMES
        .iter()
        .map(|theme| theme_preview(&saved, guild, theme, &options, now, PREVIEW_CHANNELS))
        .collect();
    let channels = guild
        .channels
        .iter()
        .filter(|channel| channel.kind != ChannelKind::Other)
        .map(|channel| {
            let record = saved.channels.get(&channel.id.to_string());
            let themed = record.is_some_and(|record| record.applied == channel.name);
            let base = match record {
                Some(record) if themed => record.original.clone(),
                _ => channel.name.clone(),
            };
            ThemeChannel {
                id: channel.id.to_string(),
                kind: channel.kind,
                parent_id: channel.parent_id.map(|id| id.to_string()),
                live: channel.name.clone(),
                base_emoji: channel_theme::split_leading_emoji(&base).0.to_owned(),
                base_separator: channel_theme::separator_of(&base).to_owned(),
                base_name: channel_theme::strip_decoration(&base).to_owned(),
                base,
                themed,
            }
        })
        .collect();
    ThemeExtra {
        active: saved
            .active_theme()
            .map(|theme| ThemeBadge::new(theme, &options)),
        last_switch: saved.last_switch(),
        next_switch_at: saved.wait_before_switch(now).map(|wait| now + wait),
        themed_channels: saved.channels.len(),
        custom_mode: options.is_custom(),
        bot_connected: state.shared.theme_switcher.is_connected(),
        job: state.shared.theme_switcher.status(guild.id),
        themes: channel_theme::THEMES,
        previews,
        channels,
        limits: CustomLimits {
            preset_emojis: channel_theme::MAX_PRESET_EMOJIS,
            theme_name_chars: channel_theme::MAX_THEME_NAME_CHARS,
            separator_chars: channel_theme::MAX_SEPARATOR_CHARS,
            channel_name_chars: channel_theme::MAX_CUSTOM_NAME_CHARS,
            default_separator: channel_theme::DEFAULT_SEPARATOR,
        },
    }
}

/// What a switch to `theme` would do, with at most `limit` rows. The theme
/// that is on would rename nothing, so its rows show the names channels had
/// before it (what "Original names" brings back) next to the names it gave.
fn theme_preview(
    saved: &GuildThemeState,
    guild: &GuildInfo,
    theme: &'static Theme,
    options: &ThemeOptions,
    now: u64,
    limit: usize,
) -> ThemePreview {
    let plan = channel_theme::plan(saved, &guild.channels, Some(theme), options, now);
    let badge = ThemeBadge::new(theme, options);
    let is_active = saved.active.as_deref() == Some(theme.id);
    ThemePreview {
        theme: theme.id,
        name: badge.name,
        emoji: badge.emoji,
        included: plan.entries.iter().filter(|entry| entry.included).count(),
        rows: plan
            .entries
            .into_iter()
            .filter(|entry| entry.included)
            .take(limit)
            .map(|entry| PreviewRow {
                kind: entry.kind,
                before: match plan.next.channels.get(&entry.channel_id.to_string()) {
                    Some(record) if is_active => record.original.clone(),
                    _ => entry.current,
                },
                after: entry.desired,
            })
            .collect(),
    }
}

/// Every channel a switch to `?theme=<id>` would rename, with the saved
/// settings.
pub fn theme_preview_all(
    state: &WebState,
    viewer: Viewer,
    params: &Params,
    query: &HashMap<String, String>,
) -> HttpResponse {
    let guild = match guild_for(state, viewer, params) {
        Ok(guild) => guild,
        Err(response) => return response,
    };
    let Some(theme) = query
        .get("theme")
        .and_then(|id| channel_theme::find_theme(id))
    else {
        return response::json_error(StatusCode::BAD_REQUEST, "There is no such theme.");
    };
    let saved = channel_theme::load(&state.data_dir, guild.id);
    let settings = guild_settings::load(&state.data_dir, guild.id, "theme");
    let options = theme_options(Some(&settings));
    let preview = theme_preview(&saved, &guild, theme, &options, unix_now(), usize::MAX);
    response::json(
        StatusCode::OK,
        &serde_json::json!({
            "guild": GuildHeader::from(&guild),
            "active": saved.active.as_deref() == Some(theme.id),
            "preview": preview,
        }),
    )
}

#[derive(Deserialize)]
#[serde(deny_unknown_fields)]
struct ApplyRequest {
    /// Theme id, or `default` for the original names.
    theme: String,
}

/// Starts a `/theme` switch from the dashboard.
pub async fn apply_theme(
    state: &WebState,
    viewer: Viewer,
    params: &Params,
    request: Request<Incoming>,
) -> HttpResponse {
    let guild = match guild_for(state, viewer, params) {
        Ok(guild) => guild,
        Err(response) => return response,
    };
    let body: ApplyRequest = match super::read_json(request).await {
        Ok(body) => body,
        Err(response) => return response,
    };
    let target = if body.theme == RESTORE_ID {
        None
    } else {
        match channel_theme::find_theme(&body.theme) {
            Some(theme) => Some(theme),
            None => {
                return response::json_error(StatusCode::BAD_REQUEST, "There is no such theme.");
            }
        }
    };

    let switcher = &state.shared.theme_switcher;
    if !switcher.is_connected() {
        return response::json_error(
            StatusCode::SERVICE_UNAVAILABLE,
            "The bot is not connected, so it cannot rename channels.",
        );
    }
    let now = unix_now();
    if let Some(wait) = channel_theme::load(&state.data_dir, guild.id).wait_before_switch(now) {
        return response::json_error(
            StatusCode::TOO_MANY_REQUESTS,
            &format!(
                "Discord lets a channel be renamed only twice every 10 minutes. Try again in {} minute(s).",
                wait.div_ceil(60)
            ),
        );
    }
    let settings = guild_settings::load_all(&state.data_dir)
        .remove(&guild.id.to_string())
        .unwrap_or_default();
    let options = theme_options(settings.get("theme"));
    let theme_name = target.map_or_else(
        || "Original names".to_owned(),
        |theme| options.display_name(theme),
    );
    let Some(running) = switcher.start(
        guild.id,
        target.map(|theme| theme.id.to_owned()),
        theme_name,
        "dashboard",
    ) else {
        return response::json_error(
            StatusCode::CONFLICT,
            "A theme switch is already running in this server.",
        );
    };
    let job = SwitchJob {
        guild_id: guild.id,
        target: target.map(|theme| theme.id.to_owned()),
        requested_by: "dashboard".to_owned(),
        running,
    };
    if switcher.launch(job).is_err() {
        return response::json_error(
            StatusCode::SERVICE_UNAVAILABLE,
            "The bot is not connected, so it cannot rename channels.",
        );
    }
    response::json(
        StatusCode::ACCEPTED,
        &serde_json::json!({ "job": switcher.status(guild.id) }),
    )
}

/// The server in `{guild_id}`, if the viewer may configure it.
fn guild_for(state: &WebState, viewer: Viewer, params: &Params) -> Result<GuildInfo, HttpResponse> {
    if !viewer.allows("guild_admin") {
        return Err(response::json_error(
            StatusCode::FORBIDDEN,
            "You cannot change this server's settings.",
        ));
    }
    let not_found = || {
        response::json_error(
            StatusCode::NOT_FOUND,
            "The bot is not in this server, or has not loaded it yet.",
        )
    };
    let guild_id = params
        .get("guild_id")
        .and_then(|id| id.parse::<u64>().ok())
        .ok_or_else(not_found)?;
    // With login, this will check the user's permissions in the server.
    if !viewer.sees_every_guild() {
        return Err(response::json_error(
            StatusCode::FORBIDDEN,
            "You cannot change this server's settings.",
        ));
    }
    state.shared.guilds.guild(guild_id).ok_or_else(not_found)
}

fn command_for(params: &Params) -> Result<&'static CommandInfo, HttpResponse> {
    params
        .get("command")
        .and_then(command_catalog::find)
        .ok_or_else(|| response::json_error(StatusCode::NOT_FOUND, "There is no such command."))
}

fn channel_item(channel: &ChannelInfo) -> ChannelItem {
    ChannelItem {
        id: channel.id.to_string(),
        name: channel.name.clone(),
        kind: channel.kind,
        parent_id: channel.parent_id.map(|id| id.to_string()),
    }
}

fn unix_now() -> u64 {
    SystemTime::now()
        .duration_since(SystemTime::UNIX_EPOCH)
        .map(|elapsed| elapsed.as_secs())
        .unwrap_or(0)
}
