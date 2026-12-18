//! The servers (guilds) the bot is in, with their channels, for the
//! dashboard's server pages.
//!
//! The bot keeps this up to date from gateway events (the `GUILDS` intent:
//! guild and channel create, update, and delete), and the website reads it.
//! Only what the dashboard shows is kept. The types are plain data so `core`
//! does not depend on serenity.

use std::{
    collections::{HashMap, HashSet},
    sync::{Arc, RwLock},
};

use serde::Serialize;

/// Permissions the invite link asks for: what the ported commands need.
/// `/theme` renames channels, so View Channels (1 << 10) and Manage Channels
/// (1 << 4). Add bits here as commands that need more are ported.
pub const INVITE_PERMISSIONS: u64 = (1 << 10) | (1 << 4);

#[derive(Clone, Copy, Debug, PartialEq, Eq, Hash, Serialize)]
#[serde(rename_all = "snake_case")]
pub enum ChannelKind {
    Text,
    Announcement,
    Voice,
    Stage,
    Category,
    Forum,
    Media,
    /// Threads, directories, and types this crate does not know.
    Other,
}

impl ChannelKind {
    /// Voice and stage channels.
    pub fn is_voice_like(self) -> bool {
        matches!(self, Self::Voice | Self::Stage)
    }

    /// Channels whose names Discord lowercases and writes without spaces.
    pub fn has_text_style_name(self) -> bool {
        matches!(
            self,
            Self::Text | Self::Announcement | Self::Forum | Self::Media
        )
    }
}

#[derive(Clone, Debug, PartialEq, Eq)]
pub struct ChannelInfo {
    pub id: u64,
    pub name: String,
    pub kind: ChannelKind,
    pub position: i32,
    pub parent_id: Option<u64>,
}

#[derive(Clone, Debug)]
pub struct GuildInfo {
    pub id: u64,
    pub name: String,
    pub icon_url: Option<String>,
    /// From when the bot joined or reconnected; Discord only sends updates
    /// with the privileged `GUILD_MEMBERS` intent, which is not requested.
    pub member_count: u64,
    /// In Discord's order (see `sort_channels`).
    pub channels: Vec<ChannelInfo>,
}

/// A guild without its channel list, for the server list.
#[derive(Clone, Debug)]
pub struct GuildSummary {
    pub id: u64,
    pub name: String,
    pub icon_url: Option<String>,
    pub member_count: u64,
    pub channel_count: usize,
}

/// Who the bot is, from the gateway's `READY`.
#[derive(Clone, Debug)]
pub struct BotIdentity {
    pub application_id: u64,
    pub name: String,
}

#[derive(Default)]
struct GuildData {
    bot: Option<BotIdentity>,
    guilds: HashMap<u64, GuildInfo>,
}

/// Thread-safe holder for the bot's guilds. Clones share the same data.
#[derive(Clone, Default)]
pub struct GuildStore {
    inner: Arc<RwLock<GuildData>>,
}

impl GuildStore {
    pub fn bot(&self) -> Option<BotIdentity> {
        self.read(|data| data.bot.clone())
    }

    /// After `READY`: who the bot is, and which guilds it is in. Guilds it
    /// left while disconnected are dropped; the rest are filled in by the
    /// `GUILD_CREATE` events that follow.
    pub fn set_ready(&self, bot: BotIdentity, guild_ids: &[u64]) {
        let keep: HashSet<u64> = guild_ids.iter().copied().collect();
        self.write(|data| {
            data.bot = Some(bot);
            data.guilds.retain(|id, _| keep.contains(id));
        });
    }

    pub fn upsert_guild(&self, mut guild: GuildInfo) {
        sort_channels(&mut guild.channels);
        self.write(|data| {
            data.guilds.insert(guild.id, guild);
        });
    }

    /// A guild's name or icon changed.
    pub fn update_guild(&self, guild_id: u64, name: String, icon_url: Option<String>) {
        self.write(|data| {
            if let Some(guild) = data.guilds.get_mut(&guild_id) {
                guild.name = name;
                guild.icon_url = icon_url;
            }
        });
    }

    pub fn remove_guild(&self, guild_id: u64) {
        self.write(|data| {
            data.guilds.remove(&guild_id);
        });
    }

    /// A channel was created or changed.
    pub fn upsert_channel(&self, guild_id: u64, channel: ChannelInfo) {
        self.write(|data| {
            if let Some(guild) = data.guilds.get_mut(&guild_id) {
                guild.channels.retain(|existing| existing.id != channel.id);
                guild.channels.push(channel);
                sort_channels(&mut guild.channels);
            }
        });
    }

    pub fn remove_channel(&self, guild_id: u64, channel_id: u64) {
        self.write(|data| {
            if let Some(guild) = data.guilds.get_mut(&guild_id) {
                guild.channels.retain(|channel| channel.id != channel_id);
            }
        });
    }

    pub fn guild(&self, guild_id: u64) -> Option<GuildInfo> {
        self.read(|data| data.guilds.get(&guild_id).cloned())
    }

    /// Every guild, sorted by name (case ignored), then id.
    pub fn summaries(&self) -> Vec<GuildSummary> {
        let mut list: Vec<GuildSummary> = self.read(|data| {
            data.guilds
                .values()
                .map(|guild| GuildSummary {
                    id: guild.id,
                    name: guild.name.clone(),
                    icon_url: guild.icon_url.clone(),
                    member_count: guild.member_count,
                    channel_count: guild.channels.len(),
                })
                .collect()
        });
        list.sort_by_cached_key(|guild| (guild.name.to_lowercase(), guild.id));
        list
    }

    // A panic while holding the lock cannot leave this data half-written in
    // a harmful way, so a poisoned lock is still used.
    fn read<T>(&self, f: impl FnOnce(&GuildData) -> T) -> T {
        let guard = self.inner.read().unwrap_or_else(|error| error.into_inner());
        f(&guard)
    }

    fn write(&self, f: impl FnOnce(&mut GuildData)) {
        let mut guard = self
            .inner
            .write()
            .unwrap_or_else(|error| error.into_inner());
        f(&mut guard);
    }
}

/// Puts channels in the order Discord shows them: channels outside any
/// category first, then each category followed by its channels. Within a
/// group, text-style channels come before voice and stage channels, then by
/// position, then by id.
pub fn sort_channels(channels: &mut [ChannelInfo]) {
    let categories: HashMap<u64, (i32, u64)> = channels
        .iter()
        .filter(|channel| channel.kind == ChannelKind::Category)
        .map(|channel| (channel.id, (channel.position, channel.id)))
        .collect();
    channels.sort_by_key(|channel| {
        let group = if channel.kind == ChannelKind::Category {
            categories.get(&channel.id).copied()
        } else {
            channel
                .parent_id
                .and_then(|parent| categories.get(&parent).copied())
        };
        let (in_category, group_key) = match group {
            None => (false, (0, 0)),
            Some(key) => (true, key),
        };
        let rank = if channel.kind == ChannelKind::Category {
            0
        } else if channel.kind.is_voice_like() {
            2
        } else {
            1
        };
        (in_category, group_key, rank, channel.position, channel.id)
    });
}

/// The bot's OAuth2 invite link, for one guild or (`None`) any.
pub fn invite_url(application_id: u64, guild_id: Option<u64>) -> String {
    let mut url = format!(
        "https://discord.com/oauth2/authorize?client_id={application_id}&permissions={INVITE_PERMISSIONS}&scope=bot%20applications.commands"
    );
    if let Some(guild_id) = guild_id {
        url.push_str(&format!("&guild_id={guild_id}&disable_guild_select=true"));
    }
    url
}

#[cfg(test)]
mod tests {
    use super::*;

    fn channel(id: u64, kind: ChannelKind, position: i32, parent_id: Option<u64>) -> ChannelInfo {
        ChannelInfo {
            id,
            name: format!("c{id}"),
            kind,
            position,
            parent_id,
        }
    }

    #[test]
    fn sorts_channels_like_discord() {
        use ChannelKind::*;
        let mut channels = vec![
            channel(10, Voice, 0, Some(2)),
            channel(2, Category, 1, None),
            channel(11, Text, 5, Some(2)),
            channel(1, Category, 0, None),
            channel(12, Text, 0, Some(1)),
            channel(13, Voice, 0, None),
            channel(14, Text, 3, None),
        ];
        sort_channels(&mut channels);
        let order: Vec<u64> = channels.iter().map(|channel| channel.id).collect();
        assert_eq!(order, [14, 13, 1, 12, 2, 11, 10]);
    }

    #[test]
    fn keeps_guilds_and_channels_current() {
        let store = GuildStore::default();
        store.upsert_guild(GuildInfo {
            id: 1,
            name: "beta".to_owned(),
            icon_url: None,
            member_count: 3,
            channels: vec![channel(5, ChannelKind::Text, 0, None)],
        });
        store.upsert_guild(GuildInfo {
            id: 2,
            name: "Alpha".to_owned(),
            icon_url: None,
            member_count: 1,
            channels: Vec::new(),
        });
        let names: Vec<String> = store.summaries().into_iter().map(|g| g.name).collect();
        assert_eq!(names, ["Alpha", "beta"]);

        store.upsert_channel(1, channel(6, ChannelKind::Voice, 0, None));
        let mut renamed = channel(5, ChannelKind::Text, 0, None);
        renamed.name = "general".to_owned();
        store.upsert_channel(1, renamed);
        store.remove_channel(1, 6);
        let guild = store.guild(1).unwrap();
        assert_eq!(guild.channels.len(), 1);
        assert_eq!(guild.channels[0].name, "general");

        store.set_ready(
            BotIdentity {
                application_id: 9,
                name: "bot".to_owned(),
            },
            &[2],
        );
        assert!(store.guild(1).is_none());
        assert_eq!(store.bot().unwrap().application_id, 9);
    }

    #[test]
    fn invite_links_ask_for_the_needed_permissions() {
        assert_eq!(
            invite_url(42, Some(7)),
            "https://discord.com/oauth2/authorize?client_id=42&permissions=1040&scope=bot%20applications.commands&guild_id=7&disable_guild_select=true"
        );
    }
}
