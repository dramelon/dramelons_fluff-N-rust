//! Gateway event adapters (other than interactions).
//!
//! Still to port from `archived/latest server dashboard/src/events/guild/`: memberAdd, memberRemove,
//! voiceStateUpdate. `archived/latest server dashboard/src/bot.js` also wires message listeners (levels,
//! automod, achievements, random replies), which need the
//! `GUILD_MESSAGES` and privileged `MESSAGE_CONTENT` intents.

pub mod guild_directory;
pub mod owner_presence;
