use std::{
    sync::Arc,
    time::{Duration, Instant},
};

use serenity::{
    builder::{
        CreateCommand, CreateEmbed, CreateEmbedFooter, CreateInteractionResponse,
        CreateInteractionResponseMessage, EditInteractionResponse,
    },
    model::application::{Command, CommandInteraction},
    prelude::*,
};

pub struct ShardManagerKey;

impl TypeMapKey for ShardManagerKey {
    type Value = Arc<serenity::gateway::ShardManager>;
}

pub async fn register(ctx: &Context) {
    let command = CreateCommand::new("ping").description("Check the bot's gateway latency");
    if let Err(error) = Command::create_global_command(&ctx.http, command).await {
        eprintln!("Failed to register /ping command: {error}");
    }
}

pub async fn run(ctx: Context, command: CommandInteraction) {
    let execution_started = Instant::now();

    if let Err(error) = command
        .create_response(
            &ctx.http,
            CreateInteractionResponse::Defer(CreateInteractionResponseMessage::new()),
        )
        .await
    {
        eprintln!("Failed to acknowledge /ping: {error}");
        return;
    }

    let original_message = match command.get_response(&ctx.http).await {
        Ok(message) => message,
        Err(error) => {
            eprintln!("Failed to fetch the initial /ping response: {error}");
            return;
        }
    };

    let shard_manager = {
        let data = ctx.data.read().await;
        data.get::<ShardManagerKey>().cloned()
    };

    let latency = if let Some(shard_manager) = shard_manager {
        let runners = shard_manager.runners.lock().await;
        runners.get(&ctx.shard_id).and_then(|runner| runner.latency)
    } else {
        None
    };

    let interaction_created_at = command.id.created_at().unix_timestamp_nanos();
    let response_created_at = original_message.timestamp.unix_timestamp_nanos();
    let round_trip_latency_ms = (response_created_at - interaction_created_at) as f64 / 1_000_000.0;
    let shard_id = ctx.shard_id.get();

    let measuring_embed = create_embed(
        format_latency(latency),
        format!("{round_trip_latency_ms:.2}"),
        "Measuring...".to_owned(),
        shard_id,
        "Calculating execution time...".to_owned(),
    );

    // Measure the first embed update; the final update below displays this result.
    let edit_started = Instant::now();
    let first_edit = command
        .edit_response(
            &ctx.http,
            EditInteractionResponse::new().embed(measuring_embed),
        )
        .await;
    let edit_elapsed = edit_started.elapsed();
    let edit_latency = match first_edit {
        Ok(message) if message.edited_timestamp.is_some() => Some(edit_elapsed),
        Ok(_) => None,
        Err(error) => {
            eprintln!("Failed to update the /ping response: {error}");
            return;
        }
    };

    let execution_time = execution_started.elapsed().saturating_sub(edit_elapsed);
    let final_embed = create_embed(
        format_latency(latency),
        format!("{round_trip_latency_ms:.2}"),
        format_latency(edit_latency),
        shard_id,
        format!("{:.2} ms", execution_time.as_secs_f64() * 1_000.0),
    );

    if let Err(error) = command
        .edit_response(&ctx.http, EditInteractionResponse::new().embed(final_embed))
        .await
    {
        eprintln!("Failed to send final /ping metrics: {error}");
    }
}

fn create_embed(
    gateway_latency: String,
    round_trip_latency: String,
    edit_latency: String,
    shard_id: u32,
    execution_time: String,
) -> CreateEmbed {
    CreateEmbed::new()
        .title("Pong! 🏓")
        .description(format!(
            "> **Gateway Latency** : {gateway_latency}\n\
             > **Round-Trip Latency** : {round_trip_latency}ms\n\
             > **Message Edit Latency** : {edit_latency}\n\
             > **Shard ID** : #{shard_id}"
        ))
        .footer(CreateEmbedFooter::new(format!(
            "Execution time: {execution_time}"
        )))
}

fn format_latency(latency: Option<Duration>) -> String {
    latency
        .map(|duration| format!("{:.2}ms", duration.as_secs_f64() * 1_000.0))
        .unwrap_or_else(|| "N/A".to_owned())
}
