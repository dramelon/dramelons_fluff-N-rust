//! Keeps `core::services::guilds::GuildStore` up to date for the dashboard's
//! server pages, from the `GUILDS` intent's events: `READY`, guild create,
//! update, and delete, and channel create, update, and delete.

use serenity::model::{
    channel::{ChannelType, GuildChannel},
    gateway::Ready,
    guild::{Guild, PartialGuild, UnavailableGuild},
};

use crate::core::services::guilds::{BotIdentity, ChannelInfo, ChannelKind, GuildInfo, GuildStore};

pub fn ready(ready: &Ready, store: &GuildStore) {
    let guild_ids: Vec<u64> = ready.guilds.iter().map(|guild| guild.id.get()).collect();
    store.set_ready(
        BotIdentity {
            application_id: ready.application.id.get(),
            name: ready.user.name.clone(),
        },
        &guild_ids,
    );
}

pub fn guild_create(guild: &Guild, store: &GuildStore) {
    store.upsert_guild(GuildInfo {
        id: guild.id.get(),
        name: guild.name.clone(),
        icon_url: guild.icon_url(),
        member_count: guild.member_count,
        channels: guild.channels.values().map(channel_info).collect(),
    });
}

pub fn guild_update(guild: &PartialGuild, store: &GuildStore) {
    store.update_guild(guild.id.get(), guild.name.clone(), guild.icon_url());
}

pub fn guild_delete(guild: &UnavailableGuild, store: &GuildStore) {
    // `unavailable` means a Discord outage, not that the bot left.
    if !guild.unavailable {
        store.remove_guild(guild.id.get());
    }
}

pub fn channel_upsert(channel: &GuildChannel, store: &GuildStore) {
    store.upsert_channel(channel.guild_id.get(), channel_info(channel));
}

pub fn channel_delete(channel: &GuildChannel, store: &GuildStore) {
    store.remove_channel(channel.guild_id.get(), channel.id.get());
}

pub fn channel_info(channel: &GuildChannel) -> ChannelInfo {
    ChannelInfo {
        id: channel.id.get(),
        name: channel.name.clone(),
        kind: channel_kind(channel.kind),
        position: i32::from(channel.position),
        parent_id: channel.parent_id.map(|id| id.get()),
    }
}

fn channel_kind(kind: ChannelType) -> ChannelKind {
    match kind {
        ChannelType::Text => ChannelKind::Text,
        ChannelType::News => ChannelKind::Announcement,
        ChannelType::Voice => ChannelKind::Voice,
        ChannelType::Stage => ChannelKind::Stage,
        ChannelType::Category => ChannelKind::Category,
        ChannelType::Forum => ChannelKind::Forum,
        // Media channels (16) have no name in serenity 0.12.
        ChannelType::Unknown(16) => ChannelKind::Media,
        _ => ChannelKind::Other,
    }
}
