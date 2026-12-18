//! Typed application configuration loaded from the environment.

use std::{io::ErrorKind, net::SocketAddr, path::PathBuf};

use crate::core::AppError;

const DEFAULT_OWNER_ID: &str = "389264086753345548";

/// Settings shared by the bot and the website.
pub struct AppConfig {
    /// Discord bot token, or `None` when `RUN_BOT=false` (website only).
    /// Never log or display this value.
    pub discord_token: Option<String>,
    /// Address the web server listens on (`WEB_ADDR`).
    pub web_addr: SocketAddr,
    /// Directory holding the website's static files and config (`WEB_ROOT`).
    pub web_root: PathBuf,
    /// Directory holding runtime data such as databases (`DATA_DIR`).
    pub data_dir: PathBuf,
    /// Discord user id of the site owner shown on the about-me page
    /// (`OWNER_DISCORD_ID`).
    pub owner_id: u64,
    /// Gives requests from this machine every access level, so every page
    /// and feature works locally before login is ported (`LOCAL_ACCESS`;
    /// default true in debug builds, false in release builds). Clients
    /// elsewhere never get it; see `web::middleware::auth`.
    pub local_access: bool,
    /// The bot dashboard's address, without a trailing `/`, for links the
    /// bot sends (`DASHBOARD_URL`; default `https://bot.furred.site`).
    pub dashboard_url: String,
}

impl AppConfig {
    /// Loads `.env` when present, then reads the environment.
    pub fn load() -> Result<Self, AppError> {
        if let Err(error) = dotenvy::dotenv() {
            let missing_file = matches!(
                &error,
                dotenvy::Error::Io(io_error) if io_error.kind() == ErrorKind::NotFound
            );
            if !missing_file {
                return Err(error.into());
            }
        }

        let run_bot = env_or("RUN_BOT", "true")
            .parse::<bool>()
            .map_err(|_| "RUN_BOT must be true or false")?;
        let discord_token = if run_bot {
            Some(std::env::var("DISCORD_DEV_TOKEN").map_err(
                |_| "DISCORD_DEV_TOKEN is missing; copy .env.example to .env and set it",
            )?)
        } else {
            None
        };
        let web_addr = env_or("WEB_ADDR", "127.0.0.1:3000")
            .parse::<SocketAddr>()
            .map_err(|error| format!("WEB_ADDR is not a valid socket address: {error}"))?;

        let default_local_access = if cfg!(debug_assertions) {
            "true"
        } else {
            "false"
        };
        let local_access = env_or("LOCAL_ACCESS", default_local_access)
            .parse::<bool>()
            .map_err(|_| "LOCAL_ACCESS must be true or false")?;
        if std::env::var_os("EDITOR_WITHOUT_LOGIN").is_some() {
            eprintln!(
                "EDITOR_WITHOUT_LOGIN is no longer read and gives nobody access; \
                 the editor now works only from this machine when LOCAL_ACCESS=true."
            );
        }

        let owner_id = env_or("OWNER_DISCORD_ID", DEFAULT_OWNER_ID)
            .parse::<u64>()
            .ok()
            .filter(|id| *id != 0)
            .ok_or("OWNER_DISCORD_ID must be a Discord user id")?;

        let dashboard_url = env_or("DASHBOARD_URL", "https://bot.furred.site")
            .trim_end_matches('/')
            .to_owned();
        let has_host = dashboard_url
            .strip_prefix("https://")
            .or_else(|| dashboard_url.strip_prefix("http://"))
            .is_some_and(|rest| !rest.is_empty());
        if !has_host {
            return Err("DASHBOARD_URL must start with https:// or http://".into());
        }

        Ok(Self {
            discord_token,
            web_addr,
            web_root: PathBuf::from(env_or("WEB_ROOT", "www")),
            data_dir: PathBuf::from(env_or("DATA_DIR", "data")),
            owner_id,
            local_access,
            dashboard_url,
        })
    }
}

fn env_or(name: &str, default: &str) -> String {
    std::env::var(name).unwrap_or_else(|_| default.to_owned())
}
