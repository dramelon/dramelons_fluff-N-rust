//! Runtime state shared by the bot and the website in this process.

use crate::core::services::{guilds::GuildStore, owner::OwnerStore, theme_switcher::ThemeSwitcher};

/// Cheap to clone; every clone points at the same data.
#[derive(Clone, Default)]
pub struct SharedState {
    /// The site owner's Discord profile and presence, written by the bot and
    /// read by the website.
    pub owner: OwnerStore,
    /// The servers the bot is in, with their channels, for the dashboard.
    pub guilds: GuildStore,
    /// `/theme` switches: one at a time per server, started by the slash
    /// command or the dashboard, run by the bot.
    pub theme_switcher: ThemeSwitcher,
}
