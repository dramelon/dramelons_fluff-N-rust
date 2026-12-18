//! The Discord bot: client setup, event dispatch, and command adapters.

mod commands;
mod context_menu;
mod events;
mod handler;

use std::sync::Arc;

use serenity::{model::id::UserId, prelude::*};

use crate::core::{AppError, config::AppConfig, state::SharedState};

/// Connects to the Discord gateway and runs until the client stops.
/// Returns immediately when the bot is disabled (`RUN_BOT=false`).
pub async fn run(config: &AppConfig, state: SharedState) -> Result<(), AppError> {
    let Some(token) = &config.discord_token else {
        println!("RUN_BOT=false: the Discord bot is disabled.");
        return Ok(());
    };

    // Request only the intents that ported features need.
    // GUILDS: the servers and channels the dashboard lists (and /theme).
    // GUILD_PRESENCES (privileged) lets the bot see the owner's live status for
    // the about-me page; enable it in the Discord Developer Portal.
    let intents = GatewayIntents::GUILDS | GatewayIntents::GUILD_PRESENCES;
    let switcher = state.theme_switcher.clone();
    let handler = handler::Handler {
        owner_id: UserId::new(config.owner_id),
        state,
        data_dir: config.data_dir.clone(),
        dashboard_url: config.dashboard_url.clone(),
    };
    let mut client = Client::builder(token, intents)
        .event_handler(handler)
        .await?;

    // The dashboard's "Apply" buttons run /theme switches through this.
    switcher.set_launcher(commands::qol::theme::dashboard_launcher(
        Arc::clone(&client.http),
        config.data_dir.clone(),
    ));

    client
        .data
        .write()
        .await
        .insert::<commands::fun::ping::ShardManagerKey>(Arc::clone(&client.shard_manager));

    client.start().await?;
    Ok(())
}
