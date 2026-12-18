//! The site owner's Discord profile and live presence.
//!
//! The bot keeps this up to date from gateway events (it needs the
//! `GUILD_PRESENCES` intent and must share a server with the owner), and the
//! website reads it. The types here are plain data so `core` does not depend
//! on serenity.

use std::{
    sync::{Arc, RwLock},
    time::{Duration, Instant, SystemTime},
};

use serde_json::Value;

/// Profile fields the bot can read with `GET /users/{id}`.
#[derive(Clone, Debug)]
pub struct OwnerProfile {
    pub username: String,
    pub global_name: Option<String>,
    pub avatar_url: String,
    pub banner_url: Option<String>,
    pub accent_color: Option<u32>,
}

/// The owner's status and activities, as last seen in a shared server.
#[derive(Clone, Debug)]
pub struct OwnerPresence {
    /// `online`, `idle`, `dnd`, or `offline`.
    pub status: String,
    pub activities: Vec<OwnerActivity>,
}

#[derive(Clone, Debug)]
pub struct OwnerActivity {
    /// Discord activity type: 0 playing, 1 streaming, 2 listening,
    /// 3 watching, 4 custom status, 5 competing.
    pub kind: u8,
    pub name: String,
    pub application_id: Option<u64>,
    pub details: Option<String>,
    pub state: Option<String>,
    /// Unix milliseconds.
    pub start: Option<u64>,
    /// Unix milliseconds.
    pub end: Option<u64>,
    pub large_image: Option<String>,
    pub large_text: Option<String>,
    pub small_image: Option<String>,
    pub small_text: Option<String>,
    pub emoji: Option<OwnerEmoji>,
}

#[derive(Clone, Debug)]
pub struct OwnerEmoji {
    pub name: String,
    pub id: Option<u64>,
    pub animated: bool,
}

/// What the website reads; `None` means the bot has not seen it yet.
#[derive(Clone, Debug, Default)]
pub struct OwnerSnapshot {
    pub profile: Option<OwnerProfile>,
    pub presence: Option<OwnerPresence>,
}

/// Everything the bot received about the owner, exactly as Discord sent it
/// (serialized from serenity's models). `None` means not seen yet.
#[derive(Clone, Debug, Default)]
pub struct OwnerRaw {
    /// The user object from `GET /users/{id}`.
    pub user: Option<Value>,
    pub user_fetched_at: Option<SystemTime>,
    /// The latest presence from a shared server.
    pub presence: Option<Value>,
    pub presence_seen_at: Option<SystemTime>,
}

#[derive(Default)]
struct OwnerData {
    snapshot: OwnerSnapshot,
    raw: OwnerRaw,
    profile_fetched_at: Option<Instant>,
}

/// Thread-safe holder for the owner's data. Clones share the same data.
#[derive(Clone, Default)]
pub struct OwnerStore {
    inner: Arc<RwLock<OwnerData>>,
}

impl OwnerStore {
    pub fn snapshot(&self) -> OwnerSnapshot {
        self.read(|data| data.snapshot.clone())
    }

    pub fn raw(&self) -> OwnerRaw {
        self.read(|data| data.raw.clone())
    }

    /// `raw_user` is the whole user object the profile was built from.
    pub fn set_profile(&self, profile: OwnerProfile, raw_user: Value) {
        self.write(|data| {
            data.snapshot.profile = Some(profile);
            data.raw.user = Some(raw_user);
            data.raw.user_fetched_at = Some(SystemTime::now());
            data.profile_fetched_at = Some(Instant::now());
        });
    }

    /// `raw_presence` is the whole presence the summary was built from.
    pub fn set_presence(&self, presence: OwnerPresence, raw_presence: Value) {
        self.write(|data| {
            data.snapshot.presence = Some(presence);
            data.raw.presence = Some(raw_presence);
            data.raw.presence_seen_at = Some(SystemTime::now());
        });
    }

    /// True when the profile was never fetched or is older than `max_age`.
    pub fn profile_is_stale(&self, max_age: Duration) -> bool {
        self.read(|data| {
            data.profile_fetched_at
                .is_none_or(|fetched_at| fetched_at.elapsed() >= max_age)
        })
    }

    // A panic while holding the lock cannot leave this data half-written in
    // a harmful way, so a poisoned lock is still used.
    fn read<T>(&self, f: impl FnOnce(&OwnerData) -> T) -> T {
        let guard = self.inner.read().unwrap_or_else(|error| error.into_inner());
        f(&guard)
    }

    fn write(&self, f: impl FnOnce(&mut OwnerData)) {
        let mut guard = self
            .inner
            .write()
            .unwrap_or_else(|error| error.into_inner());
        f(&mut guard);
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn profile_staleness_follows_fetch_time() {
        let store = OwnerStore::default();
        assert!(store.profile_is_stale(Duration::from_secs(60)));

        store.set_profile(
            OwnerProfile {
                username: "melon".to_owned(),
                global_name: None,
                avatar_url: String::new(),
                banner_url: None,
                accent_color: None,
            },
            serde_json::json!({ "username": "melon" }),
        );
        assert!(!store.profile_is_stale(Duration::from_secs(60)));
        assert!(store.profile_is_stale(Duration::ZERO));
        assert_eq!(store.snapshot().profile.unwrap().username, "melon");
        let raw = store.raw();
        assert_eq!(raw.user.unwrap()["username"], "melon");
        assert!(raw.user_fetched_at.is_some());
        assert!(raw.presence.is_none());
    }
}
