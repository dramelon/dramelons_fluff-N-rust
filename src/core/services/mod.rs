//! Reusable application logic used by both the bot and the website.
//!
//! Still to port from `archived/latest server dashboard/src/`:
//! - `backend/dbManager.js`: SQLite storage (users, minecraft_players);
//!   the about-me level widget needs `getUserLevelData` from it
//! - `utils/` levels, achievements, and the Minecraft game service
//! - `utils/configManager.js`: per-user settings (per-server command settings
//!   are in `guild_settings`)

pub mod about_me;
pub mod calendar;
pub mod channel_theme;
pub mod command_catalog;
pub mod guild_settings;
pub mod guilds;
pub mod json_file;
pub mod owner;
pub mod theme_switcher;
