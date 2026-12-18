//! Keeps `core::services::owner::OwnerStore` up to date for the about-me page.
//!
//! - Presence (status, custom status, games, Spotify) comes from gateway
//!   events in servers the bot shares with the owner.
//! - Profile (names, avatar, banner, accent color) comes from
//!   `GET /users/{id}`, refreshed at startup and then at most every
//!   `PROFILE_MAX_AGE` while the owner's presence changes.
//! - The whole user object and presence are also kept as JSON for
//!   `/v1/root/presence/owner/full`.

use std::time::Duration;

use serenity::{
    model::{
        gateway::{Activity, Presence},
        id::UserId,
        user::OnlineStatus,
    },
    prelude::*,
};

use crate::core::services::owner::{
    OwnerActivity, OwnerEmoji, OwnerPresence, OwnerProfile, OwnerStore,
};

const PROFILE_MAX_AGE: Duration = Duration::from_secs(10 * 60);

pub async fn refresh_profile(ctx: &Context, owner_id: UserId, store: &OwnerStore) {
    match ctx.http.get_user(owner_id).await {
        Ok(user) => store.set_profile(
            OwnerProfile {
                username: user.name.clone(),
                global_name: user.global_name.clone(),
                avatar_url: user.face(),
                banner_url: user.banner_url(),
                accent_color: user.accent_colour.map(|colour| colour.0),
            },
            to_raw(&user),
        ),
        Err(error) => eprintln!("Failed to fetch the owner's Discord profile: {error}"),
    }
}

pub async fn refresh_profile_if_stale(ctx: &Context, owner_id: UserId, store: &OwnerStore) {
    if store.profile_is_stale(PROFILE_MAX_AGE) {
        refresh_profile(ctx, owner_id, store).await;
    }
}

pub fn store(presence: &Presence, store: &OwnerStore) {
    let status = match presence.status {
        OnlineStatus::Online => "online",
        OnlineStatus::Idle => "idle",
        OnlineStatus::DoNotDisturb => "dnd",
        _ => "offline",
    };
    store.set_presence(
        OwnerPresence {
            status: status.to_owned(),
            activities: presence.activities.iter().map(convert_activity).collect(),
        },
        to_raw(presence),
    );
}

/// Serializes a serenity model back to Discord's JSON shape for
/// `/v1/root/presence/owner/full`.
fn to_raw(value: &impl serde::Serialize) -> serde_json::Value {
    serde_json::to_value(value).unwrap_or_else(|error| {
        eprintln!("Failed to serialize the owner's Discord data: {error}");
        serde_json::Value::Null
    })
}

fn convert_activity(activity: &Activity) -> OwnerActivity {
    let timestamps = activity.timestamps.as_ref();
    let assets = activity.assets.as_ref();
    OwnerActivity {
        kind: u8::from(activity.kind),
        name: activity.name.clone(),
        application_id: activity.application_id.map(|id| id.get()),
        details: activity.details.clone(),
        state: activity.state.clone(),
        start: timestamps.and_then(|timestamps| timestamps.start),
        end: timestamps.and_then(|timestamps| timestamps.end),
        large_image: assets.and_then(|assets| assets.large_image.clone()),
        large_text: assets.and_then(|assets| assets.large_text.clone()),
        small_image: assets.and_then(|assets| assets.small_image.clone()),
        small_text: assets.and_then(|assets| assets.small_text.clone()),
        emoji: activity.emoji.as_ref().map(|emoji| OwnerEmoji {
            name: emoji.name.clone(),
            id: emoji.id.map(|id| id.get()),
            animated: emoji.animated.unwrap_or(false),
        }),
    }
}
