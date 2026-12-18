//! Slash commands, grouped by the same categories as the old bot.
//! Descriptions and dashboard settings live in
//! `core::services::command_catalog`.

pub mod admin;
pub mod fun;
pub mod minecraft;
pub mod qol;

use serenity::{model::application::CommandInteraction, prelude::*};

use crate::bot::handler::Handler;

/// Registers every slash command with Discord.
pub async fn register_all(ctx: &Context) {
    fun::ping::register(ctx).await;
    qol::theme::register(ctx).await;
}

/// Routes a slash command interaction to its handler by name.
pub async fn dispatch(ctx: Context, command: CommandInteraction, handler: &Handler) {
    match command.data.name.as_str() {
        "ping" => fun::ping::run(ctx, command).await,
        "theme" => qol::theme::run(ctx, command, handler).await,
        other => eprintln!("Received unknown slash command: /{other}"),
    }
}
