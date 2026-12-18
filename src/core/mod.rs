//! Code shared by the Discord bot and the website: configuration, shared
//! runtime state, and application services. Nothing in `core` may depend on
//! `bot` or `web`.

pub mod config;
pub mod services;
pub mod state;

/// Error type for startup and top-level tasks.
pub type AppError = Box<dyn std::error::Error + Send + Sync>;
