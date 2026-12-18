//! `GET /v1/root/presence/owner`: the site owner's Discord profile and live
//! presence for the about-me page.
//!
//! Data sources, merged here:
//! - `core::services::owner`: what the bot sees on Discord (names, avatar,
//!   banner, status, custom status, games, Spotify).
//! - `DATA_DIR/about_me.json` `profileConfig`: what Discord does not give
//!   bots (pronouns, bio, theme, badges, server tag).
//! - The defaults below, for anything missing from both.
//!
//! Text from Discord is HTML-escaped because the page inserts it as HTML.
//!
//! `GET /v1/root/presence/owner/full` returns instead everything the bot
//! received about the owner, unmerged and NOT escaped: escape any of it
//! before inserting it into a page.

use hyper::StatusCode;
use serde::Serialize;
use serde_json::{Map, Value, json};
use std::time::{SystemTime, UNIX_EPOCH};

use crate::core::services::{
    about_me::{self, ProfileConfig},
    owner::{OwnerActivity, OwnerRaw, OwnerSnapshot},
};
use crate::web::{
    WebState,
    html::escape_html,
    response::{self, HttpResponse},
};

const DEFAULT_NAME: &str = "_drameloN🍉";
const DEFAULT_AVATAR_URL: &str = "https://cdn.discordapp.com/embed/avatars/0.png";
const DEFAULT_BANNER_URL: &str = "https://cdn.discordapp.com/banners/389264086753345548/835df87e115a5b29b0a6618a56ddb3c1.png?size=600";
const DEFAULT_PRONOUNS: &str = "🍉 -> she/her";
const DEFAULT_CLAN_TAG: &str = "ﬂuﬀy";
const DEFAULT_CLAN_BADGE_URL: &str = "https://cdn.discordapp.com/clan-badges/267735321695748096/9050fb1a279eb693dd6fea1d9eff53de.png?size=16";
const DEFAULT_THEME: [(&str, &str); 6] = [
    ("primaryColor", "hsla(11, 100%, 60.8%, 1)"),
    ("secondaryColor", "hsla(95, 100%, 50%, 1)"),
    ("overlayColor", "#ffffff99"),
    ("buttonColor", "hsla(0, 100%, 27.5%, 1)"),
    ("modalBgColor", "hsla(51, 66.7%, 80%, 1)"),
    ("baseColorDark", "rgb(26, 5, 0)"),
];
const DEFAULT_BADGES: [(&str, &str); 6] = [
    (
        "Nitro Subscriber",
        "https://cdn.discordapp.com/badge-icons/0d61871f72bb9a33a7ae568c1fb4f20a.png",
    ),
    (
        "HypeSquad Balance",
        "https://cdn.discordapp.com/badge-icons/3aa41de486fa12454c3761e8e223442e.png",
    ),
    (
        "Server Boosting",
        "https://cdn.discordapp.com/badge-icons/ec92202290b48d0879b7413d2dde3bab.png",
    ),
    (
        "Legacy Tag",
        "https://cdn.discordapp.com/badge-icons/6de6d34650760ba5551a79732e98ed60.png",
    ),
    (
        "Quest Achiever",
        "https://cdn.discordapp.com/badge-icons/7d9ae358c8c5e118768335dbe68b4fb8.png",
    ),
    (
        "Gifting Champion",
        "https://cdn.discordapp.com/badge-icons/8b7792c4f65953d3ff564f23429cb79e.png",
    ),
];

/// Discord activity type for a custom status.
const CUSTOM_STATUS_KIND: u8 = 4;
const SPOTIFY_NAME: &str = "Spotify";

pub fn owner(state: &WebState) -> HttpResponse {
    let snapshot = state.shared.owner.snapshot();
    let config = about_me::load(&state.data_dir).profile_config;
    response::json(
        StatusCode::OK,
        &build_payload(state.owner_id, &snapshot, &config),
    )
}

pub fn owner_full(state: &WebState) -> HttpResponse {
    let raw = state.shared.owner.raw();
    response::json(StatusCode::OK, &build_full_payload(state.owner_id, &raw))
}

/// `user` and `presence` are Discord's objects as the bot received them, or
/// `null` until the bot has seen them. Times are Unix milliseconds.
fn build_full_payload(owner_id: u64, raw: &OwnerRaw) -> Value {
    json!({
        "ownerId": owner_id.to_string(),
        "user": raw.user,
        "userFetchedAt": raw.user_fetched_at.map(unix_millis),
        "presence": raw.presence,
        "presenceSeenAt": raw.presence_seen_at.map(unix_millis),
    })
}

fn unix_millis(time: SystemTime) -> u64 {
    time.duration_since(UNIX_EPOCH).map_or(0, |elapsed| {
        u64::try_from(elapsed.as_millis()).unwrap_or(u64::MAX)
    })
}

fn build_payload(
    owner_id: u64,
    snapshot: &OwnerSnapshot,
    config: &ProfileConfig,
) -> PresencePayload {
    let activities = snapshot
        .presence
        .as_ref()
        .map(|presence| presence.activities.as_slice())
        .unwrap_or_default();

    PresencePayload {
        user: build_user(owner_id, snapshot, config),
        status: snapshot
            .presence
            .as_ref()
            .map_or("offline", |presence| presence.status.as_str())
            .to_owned(),
        custom_status: activities
            .iter()
            .find(|activity| activity.kind == CUSTOM_STATUS_KIND)
            .map(build_custom_status),
        activities: activities
            .iter()
            .filter(|activity| activity.kind != CUSTOM_STATUS_KIND && activity.name != SPOTIFY_NAME)
            .map(build_activity)
            .collect(),
        spotify: activities
            .iter()
            .find(|activity| activity.name == SPOTIFY_NAME)
            .map(build_spotify),
        level: PresenceLevel::default(),
    }
}

fn build_user(owner_id: u64, snapshot: &OwnerSnapshot, config: &ProfileConfig) -> PresenceUser {
    let profile = snapshot.profile.as_ref();
    let username = profile.map_or_else(|| DEFAULT_NAME.to_owned(), |p| escape_html(&p.username));
    let global_name = profile
        .and_then(|p| p.global_name.as_deref())
        .filter(|name| !name.is_empty())
        .map_or_else(|| username.clone(), escape_html);

    let mut theme: Map<String, Value> = DEFAULT_THEME
        .iter()
        .map(|&(key, value)| (key.to_owned(), Value::from(value)))
        .collect();
    theme.extend(config.theme.clone());

    let badges = match &config.badges {
        Some(badges) => badges
            .iter()
            .map(|badge| PresenceBadge {
                title: escape_html(&badge.title),
                icon: badge.icon.clone(),
            })
            .collect(),
        None => DEFAULT_BADGES
            .iter()
            .map(|&(title, icon)| PresenceBadge {
                title: title.to_owned(),
                icon: icon.to_owned(),
            })
            .collect(),
    };

    PresenceUser {
        id: owner_id.to_string(),
        username,
        global_name,
        avatar_url: profile.map_or_else(|| DEFAULT_AVATAR_URL.to_owned(), |p| p.avatar_url.clone()),
        banner_url: profile
            .and_then(|p| p.banner_url.clone())
            .or_else(|| config.banner_url.clone())
            .unwrap_or_else(|| DEFAULT_BANNER_URL.to_owned()),
        accent_color: profile.and_then(|p| p.accent_color),
        pronouns: escape_html(config.pronouns.as_deref().unwrap_or(DEFAULT_PRONOUNS)),
        bio: config.bio_or_default().to_owned(),
        theme,
        badges,
        clan: PresenceClan {
            tag: escape_html(config.clan.tag.as_deref().unwrap_or(DEFAULT_CLAN_TAG)),
            badge: config
                .clan
                .badge
                .clone()
                .unwrap_or_else(|| DEFAULT_CLAN_BADGE_URL.to_owned()),
        },
    }
}

fn build_custom_status(activity: &OwnerActivity) -> CustomStatus {
    let emoji = activity.emoji.as_ref().and_then(|emoji| {
        let url = emoji.id.map(|id| {
            let extension = if emoji.animated { "gif" } else { "webp" };
            format!("https://cdn.discordapp.com/emojis/{id}.{extension}?size=80")
        });
        (url.is_some() || !emoji.name.is_empty()).then(|| CustomStatusEmoji {
            name: escape_html(&emoji.name),
            url,
        })
    });
    CustomStatus {
        text: escape_html(
            activity
                .state
                .as_deref()
                .or(activity.details.as_deref())
                .unwrap_or(""),
        ),
        emoji,
    }
}

fn build_activity(activity: &OwnerActivity) -> PresenceActivity {
    let has_timestamps = activity.start.is_some() || activity.end.is_some();
    let has_assets = activity.large_image.is_some()
        || activity.large_text.is_some()
        || activity.small_image.is_some()
        || activity.small_text.is_some();
    PresenceActivity {
        name: escape_html(&activity.name),
        r#type: activity.kind,
        // A string: Discord ids are too large for JavaScript numbers.
        application_id: activity.application_id.map(|id| id.to_string()),
        details: activity.details.as_deref().map(escape_html),
        state: activity.state.as_deref().map(escape_html),
        timestamps: has_timestamps.then_some(PresenceTimestamps {
            start: activity.start,
            end: activity.end,
        }),
        assets: has_assets.then(|| PresenceAssets {
            large_image: activity.large_image.as_deref().map(escape_html),
            large_text: activity.large_text.as_deref().map(escape_html),
            small_image: activity.small_image.as_deref().map(escape_html),
            small_text: activity.small_text.as_deref().map(escape_html),
        }),
    }
}

/// Spotify sends the track as `details`, the artist as `state`, the album as
/// the large image text, and the cover as `spotify:<image id>`.
fn build_spotify(activity: &OwnerActivity) -> PresenceSpotify {
    PresenceSpotify {
        track: escape_html(activity.details.as_deref().unwrap_or("")),
        artist: escape_html(activity.state.as_deref().unwrap_or("")),
        album: escape_html(activity.large_text.as_deref().unwrap_or("")),
        album_art_url: activity
            .large_image
            .as_deref()
            .and_then(|image| image.strip_prefix("spotify:"))
            .map(|id| format!("https://i.scdn.co/image/{}", escape_html(id))),
        start: activity.start,
        end: activity.end,
    }
}

// --- API response; field names match what pages/about_me/about_me.js reads ---

#[derive(Serialize)]
#[serde(rename_all = "camelCase")]
struct PresencePayload {
    user: PresenceUser,
    status: String,
    custom_status: Option<CustomStatus>,
    activities: Vec<PresenceActivity>,
    spotify: Option<PresenceSpotify>,
    level: PresenceLevel,
}

#[derive(Serialize)]
#[serde(rename_all = "camelCase")]
struct PresenceUser {
    id: String,
    username: String,
    global_name: String,
    avatar_url: String,
    banner_url: String,
    accent_color: Option<u32>,
    pronouns: String,
    bio: String,
    theme: Map<String, Value>,
    badges: Vec<PresenceBadge>,
    clan: PresenceClan,
}

#[derive(Serialize)]
struct PresenceBadge {
    title: String,
    icon: String,
}

#[derive(Serialize)]
struct PresenceClan {
    tag: String,
    badge: String,
}

#[derive(Serialize)]
struct CustomStatus {
    text: String,
    emoji: Option<CustomStatusEmoji>,
}

#[derive(Serialize)]
struct CustomStatusEmoji {
    name: String,
    url: Option<String>,
}

#[derive(Serialize)]
#[serde(rename_all = "camelCase")]
struct PresenceActivity {
    name: String,
    r#type: u8,
    application_id: Option<String>,
    details: Option<String>,
    state: Option<String>,
    timestamps: Option<PresenceTimestamps>,
    assets: Option<PresenceAssets>,
}

#[derive(Serialize)]
struct PresenceTimestamps {
    start: Option<u64>,
    end: Option<u64>,
}

#[derive(Serialize)]
#[serde(rename_all = "camelCase")]
struct PresenceAssets {
    large_image: Option<String>,
    large_text: Option<String>,
    small_image: Option<String>,
    small_text: Option<String>,
}

#[derive(Serialize)]
#[serde(rename_all = "camelCase")]
struct PresenceSpotify {
    track: String,
    artist: String,
    album: String,
    album_art_url: Option<String>,
    start: Option<u64>,
    end: Option<u64>,
}

/// Chat level data; always zero until the level database is ported.
#[derive(Serialize, Default)]
#[serde(rename_all = "camelCase")]
struct PresenceLevel {
    level: u32,
    xp: u32,
    total_xp: u32,
    total_messages: u32,
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::core::services::owner::{OwnerEmoji, OwnerPresence, OwnerProfile};

    fn activity(kind: u8, name: &str) -> OwnerActivity {
        OwnerActivity {
            kind,
            name: name.to_owned(),
            application_id: None,
            details: None,
            state: None,
            start: None,
            end: None,
            large_image: None,
            large_text: None,
            small_image: None,
            small_text: None,
            emoji: None,
        }
    }

    #[test]
    fn falls_back_to_defaults_before_the_bot_reports() {
        let value = serde_json::to_value(build_payload(
            1,
            &OwnerSnapshot::default(),
            &ProfileConfig::default(),
        ))
        .unwrap();
        assert_eq!(value["status"], "offline");
        assert!(value["customStatus"].is_null());
        assert_eq!(value["user"]["id"], "1");
        assert_eq!(value["user"]["globalName"], DEFAULT_NAME);
        assert_eq!(value["user"]["bannerUrl"], DEFAULT_BANNER_URL);
        assert_eq!(value["user"]["theme"]["baseColorDark"], "rgb(26, 5, 0)");
        assert_eq!(value["user"]["badges"].as_array().unwrap().len(), 6);
        assert_eq!(value["level"]["totalXp"], 0);
    }

    #[test]
    fn profile_config_overrides_defaults() {
        let config: ProfileConfig = serde_json::from_value(serde_json::json!({
            "bio": "<b>hi</b>",
            "pronouns": "a<b",
            "theme": { "primaryColor": "red" },
            "badges": [],
            "clan": { "tag": "x" }
        }))
        .unwrap();
        let value =
            serde_json::to_value(build_payload(1, &OwnerSnapshot::default(), &config)).unwrap();
        assert_eq!(value["user"]["bio"], "<b>hi</b>");
        assert_eq!(value["user"]["pronouns"], "a&lt;b");
        assert_eq!(value["user"]["theme"]["primaryColor"], "red");
        assert_eq!(value["user"]["theme"]["overlayColor"], "#ffffff99");
        assert!(value["user"]["badges"].as_array().unwrap().is_empty());
        assert_eq!(value["user"]["clan"]["tag"], "x");
        assert_eq!(value["user"]["clan"]["badge"], DEFAULT_CLAN_BADGE_URL);
    }

    #[test]
    fn splits_and_escapes_bot_presence() {
        let mut custom = activity(CUSTOM_STATUS_KIND, "Custom Status");
        custom.state = Some("hi & bye".to_owned());
        custom.emoji = Some(OwnerEmoji {
            name: "melon".to_owned(),
            id: Some(42),
            animated: true,
        });
        let mut game = activity(0, "<Game>");
        game.application_id = Some(1_234_567_890_123_456_789);
        game.start = Some(1000);
        let mut spotify = activity(2, SPOTIFY_NAME);
        spotify.details = Some("Song".to_owned());
        spotify.state = Some("Artist".to_owned());
        spotify.large_text = Some("Album".to_owned());
        spotify.large_image = Some("spotify:abc".to_owned());

        let snapshot = OwnerSnapshot {
            profile: Some(OwnerProfile {
                username: "<melon>".to_owned(),
                global_name: Some(String::new()),
                avatar_url: "https://cdn/a.png".to_owned(),
                banner_url: None,
                accent_color: Some(0xff00ff),
            }),
            presence: Some(OwnerPresence {
                status: "dnd".to_owned(),
                activities: vec![custom, game, spotify],
            }),
        };
        let value =
            serde_json::to_value(build_payload(1, &snapshot, &ProfileConfig::default())).unwrap();

        assert_eq!(value["status"], "dnd");
        assert_eq!(value["user"]["username"], "&lt;melon&gt;");
        assert_eq!(value["user"]["globalName"], "&lt;melon&gt;");
        assert_eq!(value["user"]["accentColor"], 0xff00ff);
        assert_eq!(value["customStatus"]["text"], "hi &amp; bye");
        assert_eq!(
            value["customStatus"]["emoji"]["url"],
            "https://cdn.discordapp.com/emojis/42.gif?size=80"
        );
        let activities = value["activities"].as_array().unwrap();
        assert_eq!(activities.len(), 1);
        assert_eq!(activities[0]["name"], "&lt;Game&gt;");
        assert_eq!(activities[0]["applicationId"], "1234567890123456789");
        assert_eq!(activities[0]["timestamps"]["start"], 1000);
        assert!(activities[0]["assets"].is_null());
        assert_eq!(value["spotify"]["track"], "Song");
        assert_eq!(value["spotify"]["album"], "Album");
        assert_eq!(
            value["spotify"]["albumArtUrl"],
            "https://i.scdn.co/image/abc"
        );
    }

    #[test]
    fn full_payload_passes_raw_data_through() {
        let empty = build_full_payload(42, &OwnerRaw::default());
        assert_eq!(empty["ownerId"], "42");
        assert!(empty["user"].is_null());
        assert!(empty["presence"].is_null());
        assert!(empty["userFetchedAt"].is_null());

        let raw = OwnerRaw {
            user: Some(json!({ "username": "<melon>", "banner": "abc" })),
            user_fetched_at: Some(UNIX_EPOCH + std::time::Duration::from_millis(1500)),
            presence: Some(json!({ "status": "dnd", "client_status": { "desktop": "dnd" } })),
            presence_seen_at: None,
        };
        let full = build_full_payload(42, &raw);
        assert_eq!(full["user"]["username"], "<melon>");
        assert_eq!(full["userFetchedAt"], 1500);
        assert_eq!(full["presence"]["client_status"]["desktop"], "dnd");
    }
}
