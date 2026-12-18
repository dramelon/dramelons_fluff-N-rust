//! `/theme`: seasonal channel themes.
//!
//! - `/theme switch theme:<theme>` puts the theme's emoji in every channel
//!   name; `theme:Original names` switches back.
//! - `/theme config` links to the command's settings on the dashboard
//!   (`<DASHBOARD_URL>/servers/<guild>/configs/theme`).
//! - The dashboard's "Apply" buttons run the same switch through
//!   `dashboard_launcher` (see `core::services::theme_switcher`).
//!
//! The renaming rules, the saved state, and the themes are in
//! `core::services::channel_theme`; this file only talks to Discord.

use std::{
    future::Future,
    path::{Path, PathBuf},
    sync::Arc,
    time::{Duration, Instant, SystemTime, UNIX_EPOCH},
};

use serenity::{
    builder::{
        CreateActionRow, CreateButton, CreateCommand, CreateCommandOption, CreateEmbed,
        CreateEmbedFooter, CreateInteractionResponse, CreateInteractionResponseMessage,
        EditChannel, EditInteractionResponse,
    },
    http::Http,
    model::{
        Colour,
        application::{
            Command, CommandInteraction, CommandOptionType, InteractionContext, ResolvedValue,
        },
        id::{ChannelId, GuildId},
        permissions::Permissions,
    },
    prelude::*,
};

use crate::bot::{events::guild_directory, handler::Handler};
use crate::core::services::{
    channel_theme::{
        self, ChannelRecord, GuildThemeState, PlanEntry, RESTORE_ID, THEMES, Theme, ThemeOptions,
    },
    command_catalog, guild_settings,
    guilds::{ChannelInfo, sort_channels},
    theme_switcher::{Launcher, RunningSwitch, SwitchJob, SwitchSummary},
};

const NAME: &str = "theme";
/// How often the "Renaming…" message is updated during a switch.
const PROGRESS_EVERY: Duration = Duration::from_secs(3);
/// Failed channels listed in the summary; the rest are counted.
const MAX_FAILURES_SHOWN: usize = 5;
const COLOUR_DONE: Colour = Colour(0xCABEFF);
const COLOUR_PROBLEM: Colour = Colour(0xF59E0B);
const ORIGINAL_NAMES: &str = "Original names";

pub async fn register(ctx: &Context) {
    let Some(info) = command_catalog::find(NAME) else {
        eprintln!("/{NAME} is missing from command_catalog; not registering it.");
        return;
    };
    let describe = |name: &str| {
        info.subcommands
            .iter()
            .find(|subcommand| subcommand.name == name)
            .map_or_else(
                || name.to_owned(),
                |subcommand| subcommand.description.to_owned(),
            )
    };

    let mut theme_option =
        CreateCommandOption::new(CommandOptionType::String, "theme", "The theme to switch to")
            .required(true);
    for theme in THEMES {
        theme_option = theme_option.add_string_choice(theme_label(theme), theme.id);
    }
    theme_option = theme_option.add_string_choice(format!("↩️ {ORIGINAL_NAMES}"), RESTORE_ID);

    let command = CreateCommand::new(NAME)
        .description(info.description)
        .default_member_permissions(Permissions::MANAGE_CHANNELS)
        .contexts(vec![InteractionContext::Guild])
        .add_option(
            CreateCommandOption::new(CommandOptionType::SubCommand, "switch", describe("switch"))
                .add_sub_option(theme_option),
        )
        .add_option(CreateCommandOption::new(
            CommandOptionType::SubCommand,
            "config",
            describe("config"),
        ));
    if let Err(error) = Command::create_global_command(&ctx.http, command).await {
        eprintln!("Failed to register /{NAME} command: {error}");
    }
}

pub async fn run(ctx: Context, command: CommandInteraction, handler: &Handler) {
    let Some(guild_id) = command.guild_id else {
        reply_error(&ctx, &command, "Use this command in a server.").await;
        return;
    };

    let options = command.data.options();
    let Some(subcommand) = options.first() else {
        return;
    };
    match (subcommand.name, &subcommand.value) {
        ("switch", ResolvedValue::SubCommand(options)) => {
            let theme_id = options
                .iter()
                .find(|option| option.name == "theme")
                .and_then(|option| match option.value {
                    ResolvedValue::String(value) => Some(value.to_owned()),
                    _ => None,
                })
                .unwrap_or_else(|| RESTORE_ID.to_owned());
            switch(&ctx, &command, handler, guild_id, &theme_id).await;
        }
        ("config", _) => config(&ctx, &command, handler, guild_id).await,
        (other, _) => eprintln!("Received unknown subcommand: /{NAME} {other}"),
    }
}

async fn switch(
    ctx: &Context,
    command: &CommandInteraction,
    handler: &Handler,
    guild_id: GuildId,
    theme_id: &str,
) {
    let target = if theme_id == RESTORE_ID {
        None
    } else {
        match channel_theme::find_theme(theme_id) {
            Some(theme) => Some(theme),
            None => {
                reply_error(ctx, command, "That theme does not exist.").await;
                return;
            }
        }
    };

    let data_dir = &handler.data_dir;
    let heading = Heading::new(&load_options(data_dir, guild_id), target);
    let Some(running) = handler.state.theme_switcher.start(
        guild_id.get(),
        target.map(|theme| theme.id.to_owned()),
        heading.name.clone(),
        "discord",
    ) else {
        reply_error(
            ctx,
            command,
            "A theme switch is already running in this server. Wait for it to finish.",
        )
        .await;
        return;
    };
    if let Some(message) = cooldown_message(data_dir, guild_id) {
        running.fail(message.clone());
        reply_error(ctx, command, &message).await;
        return;
    }

    // Renaming many channels takes a while: answer "thinking…" first.
    let defer = CreateInteractionResponse::Defer(CreateInteractionResponseMessage::new());
    if let Err(error) = command.create_response(&ctx.http, defer).await {
        eprintln!("Failed to acknowledge /{NAME} switch: {error}");
        running.fail("Discord did not accept the command's answer.".to_owned());
        return;
    }

    let reason = format!("/{NAME} switch by {}", command.user.name);
    let mut last_progress: Option<Instant> = None;
    let result = perform_switch(
        &ctx.http,
        data_dir,
        guild_id,
        target,
        &reason,
        &running,
        |done, total| {
            let due = last_progress.is_none_or(|at| at.elapsed() >= PROGRESS_EVERY);
            if due {
                last_progress = Some(Instant::now());
            }
            let embed = heading.progress_embed(done, total);
            async move {
                if due {
                    edit(ctx, command, embed).await;
                }
            }
        },
    )
    .await;
    match result {
        Ok(summary) => {
            edit(ctx, command, heading.summary_embed(&summary)).await;
            running.finish(summary);
        }
        Err(message) => {
            edit(ctx, command, problem_embed(&message)).await;
            running.fail(message);
        }
    }
}

/// Runs switches the dashboard asks for, in the background.
pub fn dashboard_launcher(http: Arc<Http>, data_dir: PathBuf) -> Launcher {
    Arc::new(move |job: SwitchJob| {
        let http = Arc::clone(&http);
        let data_dir = data_dir.clone();
        tokio::spawn(async move {
            let SwitchJob {
                guild_id,
                target,
                requested_by,
                running,
            } = job;
            let target = target.as_deref().and_then(channel_theme::find_theme);
            let reason = format!("/{NAME} switch from the dashboard ({requested_by})");
            let result = perform_switch(
                &http,
                &data_dir,
                GuildId::new(guild_id),
                target,
                &reason,
                &running,
                |_, _| std::future::ready(()),
            )
            .await;
            match result {
                Ok(summary) => running.finish(summary),
                Err(message) => {
                    eprintln!("/{NAME} switch from the dashboard failed: {message}");
                    running.fail(message);
                }
            }
        });
    })
}

/// The server's `theme` settings.
fn load_options(data_dir: &Path, guild_id: GuildId) -> ThemeOptions {
    match command_catalog::find(NAME) {
        Some(info) => ThemeOptions::from_settings(&guild_settings::load_with_defaults(
            data_dir,
            guild_id.get(),
            info,
        )),
        None => ThemeOptions::default(),
    }
}

/// Why a switch cannot run yet (Discord's rename limit), if it cannot.
fn cooldown_message(data_dir: &Path, guild_id: GuildId) -> Option<String> {
    let now = unix_now();
    channel_theme::load(data_dir, guild_id.get())
        .wait_before_switch(now)
        .map(|wait| {
            format!(
                "Discord lets a channel be renamed only twice every 10 minutes, and this server \
                 has switched twice already. Try again <t:{}:R>.",
                now + wait
            )
        })
}

/// Renames the server's channels to `target` (`None`: the original names).
/// Reports progress to `running` and to `on_progress(done, total)`.
async fn perform_switch<F, Fut>(
    http: &Http,
    data_dir: &Path,
    guild_id: GuildId,
    target: Option<&'static Theme>,
    reason: &str,
    running: &RunningSwitch,
    mut on_progress: F,
) -> Result<SwitchSummary, String>
where
    F: FnMut(usize, usize) -> Fut,
    Fut: Future<Output = ()>,
{
    if let Some(message) = cooldown_message(data_dir, guild_id) {
        return Err(message);
    }
    let state = channel_theme::load(data_dir, guild_id.get());
    let now = unix_now();
    let channels = match guild_id.channels(http).await {
        Ok(channels) => {
            let mut list: Vec<ChannelInfo> = channels
                .values()
                .map(guild_directory::channel_info)
                .collect();
            sort_channels(&mut list);
            list
        }
        Err(error) => {
            eprintln!("/{NAME}: could not list the channels of {guild_id}: {error}");
            return Err("I could not read this server's channels.".to_owned());
        }
    };
    let options = load_options(data_dir, guild_id);

    let plan = channel_theme::plan(&state, &channels, target, &options, now);
    let renames: Vec<PlanEntry> = plan.renames().cloned().collect();
    let mut next = plan.next.clone();
    // Save first, so the original names are known even if the bot stops
    // halfway through.
    if let Err(error) = channel_theme::save(data_dir, guild_id.get(), &next) {
        eprintln!("/{NAME}: {error}");
        return Err("I could not save the theme, so nothing was renamed.".to_owned());
    }

    let total = renames.len();
    running.progress(0, total);
    if total > 0 {
        on_progress(0, total).await;
    }
    let mut renamed = 0;
    let mut failures = Vec::new();
    for (done, entry) in renames.iter().enumerate() {
        let change = EditChannel::new()
            .name(&entry.desired)
            .audit_log_reason(reason);
        match ChannelId::new(entry.channel_id).edit(http, change).await {
            Ok(channel) => {
                renamed += 1;
                // Discord may adjust the name; remember the one it kept.
                record_applied(&mut next, entry.channel_id, channel.name);
            }
            Err(error) => {
                failures.push(format!("{}: {error}", entry.current));
                next.set_record(entry.channel_id, entry.record_if_failed.clone());
            }
        }
        running.progress(done + 1, total);
        on_progress(done + 1, total).await;
    }
    if total > 0 && renamed == 0 {
        // Nothing changed: the server keeps its old theme, and this does
        // not count towards Discord's rename limit.
        next.active = state.active.clone();
        next.switches.retain(|at| *at != now);
    }
    if let Err(error) = channel_theme::save(data_dir, guild_id.get(), &next) {
        eprintln!("/{NAME}: {error}");
    }

    Ok(SwitchSummary {
        renamed,
        failures,
        unchanged: plan
            .entries
            .iter()
            .filter(|entry| entry.included && !entry.needs_rename())
            .count(),
        kept: plan
            .entries
            .iter()
            .filter(|entry| entry.renamed_by_someone)
            .count(),
        skipped: plan.entries.iter().filter(|entry| !entry.included).count(),
    })
}

/// Updates the themed name saved for a channel after Discord renamed it.
fn record_applied(state: &mut GuildThemeState, channel_id: u64, applied: String) {
    if let Some(original) = state
        .channels
        .get(&channel_id.to_string())
        .map(|record| record.original.clone())
    {
        state.set_record(channel_id, Some(ChannelRecord { original, applied }));
    }
}

/// The theme's emoji and (possibly custom) name, for embeds.
struct Heading {
    /// `None` when switching back to the original names.
    emoji: Option<String>,
    name: String,
}

impl Heading {
    fn new(options: &ThemeOptions, target: Option<&'static Theme>) -> Self {
        match target {
            Some(theme) => Self {
                emoji: Some(
                    options
                        .rules(theme)
                        .main_emoji()
                        .unwrap_or(theme.emojis[0])
                        .to_owned(),
                ),
                name: options.display_name(theme),
            },
            None => Self {
                emoji: None,
                name: ORIGINAL_NAMES.to_owned(),
            },
        }
    }

    fn progress_embed(&self, done: usize, total: usize) -> CreateEmbed {
        let title = match &self.emoji {
            Some(emoji) => format!("{emoji} Switching to {}…", self.name),
            None => "↩️ Restoring the original names…".to_owned(),
        };
        CreateEmbed::new()
            .title(title)
            .description(format!("Renamed {done} of {total} channel(s)."))
            .colour(COLOUR_DONE)
    }

    fn summary_embed(&self, summary: &SwitchSummary) -> CreateEmbed {
        let worked = summary.renamed > 0 || summary.failures.is_empty();
        let title = match &self.emoji {
            Some(emoji) if worked => format!("{emoji} The {} theme is on", self.name),
            None if worked => "↩️ The original channel names are back".to_owned(),
            _ => "⚠️ No channel was renamed".to_owned(),
        };
        let mut description = if summary.renamed == 0 && summary.failures.is_empty() {
            "Every channel already had the right name.".to_owned()
        } else {
            format!("Renamed **{}** channel(s).", summary.renamed)
        };
        if !summary.failures.is_empty() {
            description.push_str(&format!(
                "\n\nCould not rename **{}** channel(s):",
                summary.failures.len()
            ));
            for failure in summary.failures.iter().take(MAX_FAILURES_SHOWN) {
                let short: String = failure.chars().take(120).collect();
                description.push_str(&format!("\n- {short}"));
            }
            if summary.failures.len() > MAX_FAILURES_SHOWN {
                description.push_str(&format!(
                    "\n- …and {} more",
                    summary.failures.len() - MAX_FAILURES_SHOWN
                ));
            }
            if summary
                .failures
                .iter()
                .any(|failure| failure.contains("Missing Permissions"))
            {
                description.push_str(
                    "\n\nGive me the **Manage Channels** permission, and check that channel \
                     overrides don't take it away.",
                );
            }
        }

        let colour = if summary.failures.is_empty() {
            COLOUR_DONE
        } else {
            COLOUR_PROBLEM
        };
        CreateEmbed::new()
            .title(title)
            .description(description)
            .colour(colour)
            .field("Unchanged", summary.unchanged.to_string(), true)
            .field("Renamed by someone (kept)", summary.kept.to_string(), true)
            .field("Left out by settings", summary.skipped.to_string(), true)
            .footer(CreateEmbedFooter::new(format!(
                "Choose which channels change with /{NAME} config"
            )))
    }
}

async fn config(ctx: &Context, command: &CommandInteraction, handler: &Handler, guild_id: GuildId) {
    let url = format!(
        "{}/servers/{guild_id}/configs/{NAME}",
        handler.dashboard_url
    );
    let state = channel_theme::load(&handler.data_dir, guild_id.get());
    let current = match state.active_theme() {
        Some(theme) => {
            let heading = Heading::new(&load_options(&handler.data_dir, guild_id), Some(theme));
            format!("{} {}", heading.emoji.unwrap_or_default(), heading.name)
        }
        None => ORIGINAL_NAMES.to_owned(),
    };
    let embed = CreateEmbed::new()
        .title(format!("⚙️ /{NAME} settings"))
        .description(
            "Choose how theme emojis are added, which channels change, and preview every \
             theme on the dashboard.",
        )
        .field("Current theme", current, true)
        .colour(COLOUR_DONE);
    let button = CreateButton::new_link(url).label("Open the dashboard");
    let message = CreateInteractionResponseMessage::new()
        .embed(embed)
        .components(vec![CreateActionRow::Buttons(vec![button])])
        .ephemeral(true);
    if let Err(error) = command
        .create_response(&ctx.http, CreateInteractionResponse::Message(message))
        .await
    {
        eprintln!("Failed to answer /{NAME} config: {error}");
    }
}

fn theme_label(theme: &Theme) -> String {
    format!("{} {}", theme.emojis[0], theme.name)
}

fn problem_embed(message: &str) -> CreateEmbed {
    CreateEmbed::new()
        .title("⚠️ Something went wrong")
        .description(message)
        .colour(COLOUR_PROBLEM)
}

/// Answers with a message only the user sees.
async fn reply_error(ctx: &Context, command: &CommandInteraction, message: &str) {
    let response = CreateInteractionResponseMessage::new()
        .embed(problem_embed(message))
        .ephemeral(true);
    if let Err(error) = command
        .create_response(&ctx.http, CreateInteractionResponse::Message(response))
        .await
    {
        eprintln!("Failed to answer /{NAME}: {error}");
    }
}

/// Replaces the deferred answer.
async fn edit(ctx: &Context, command: &CommandInteraction, embed: CreateEmbed) {
    if let Err(error) = command
        .edit_response(&ctx.http, EditInteractionResponse::new().embed(embed))
        .await
    {
        eprintln!("Failed to update the /{NAME} answer: {error}");
    }
}

fn unix_now() -> u64 {
    SystemTime::now()
        .duration_since(UNIX_EPOCH)
        .map(|elapsed| elapsed.as_secs())
        .unwrap_or(0)
}
