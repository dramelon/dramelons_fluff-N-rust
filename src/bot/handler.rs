//! Gateway event handler. Keep this thin: route events to `commands`,
//! `context_menu`, or `events`.

use std::path::PathBuf;

use serenity::{
    async_trait,
    model::{
        application::Interaction,
        channel::{GuildChannel, Message},
        gateway::{Presence, Ready},
        guild::{Guild, PartialGuild, UnavailableGuild},
        id::UserId,
    },
    prelude::*,
};

use crate::bot::{
    commands,
    events::{guild_directory, owner_presence},
};
use crate::core::state::SharedState;

pub struct Handler {
    /// The site owner, whose profile and presence feed the about-me page.
    pub owner_id: UserId,
    pub state: SharedState,
    /// `DATA_DIR`, for command data such as `channel_themes.json`.
    pub data_dir: PathBuf,
    /// `DASHBOARD_URL`, for links to the bot dashboard.
    pub dashboard_url: String,
}

#[async_trait]
impl EventHandler for Handler {
    async fn ready(&self, ctx: Context, ready: Ready) {
        guild_directory::ready(&ready, &self.state.guilds);
        commands::register_all(&ctx).await;
        owner_presence::refresh_profile(&ctx, self.owner_id, &self.state.owner).await;
        println!("{} is online.", ready.user.name);
    }

    async fn guild_create(&self, _ctx: Context, guild: Guild, _is_new: Option<bool>) {
        guild_directory::guild_create(&guild, &self.state.guilds);
        // Discord only includes presences of members who are not offline.
        if let Some(presence) = guild.presences.get(&self.owner_id) {
            owner_presence::store(presence, &self.state.owner);
        }
    }

    async fn guild_update(&self, _ctx: Context, _old: Option<Guild>, new_data: PartialGuild) {
        guild_directory::guild_update(&new_data, &self.state.guilds);
    }

    async fn guild_delete(
        &self,
        _ctx: Context,
        incomplete: UnavailableGuild,
        _full: Option<Guild>,
    ) {
        guild_directory::guild_delete(&incomplete, &self.state.guilds);
    }

    async fn channel_create(&self, _ctx: Context, channel: GuildChannel) {
        guild_directory::channel_upsert(&channel, &self.state.guilds);
    }

    async fn channel_update(&self, _ctx: Context, _old: Option<GuildChannel>, new: GuildChannel) {
        guild_directory::channel_upsert(&new, &self.state.guilds);
    }

    async fn channel_delete(
        &self,
        _ctx: Context,
        channel: GuildChannel,
        _messages: Option<Vec<Message>>,
    ) {
        guild_directory::channel_delete(&channel, &self.state.guilds);
    }

    async fn presence_update(&self, ctx: Context, presence: Presence) {
        if presence.user.id != self.owner_id {
            return;
        }
        owner_presence::store(&presence, &self.state.owner);
        owner_presence::refresh_profile_if_stale(&ctx, self.owner_id, &self.state.owner).await;
    }

    async fn interaction_create(&self, ctx: Context, interaction: Interaction) {
        let Interaction::Command(command) = interaction else {
            return;
        };

        commands::dispatch(ctx, command, self).await;
    }
}
