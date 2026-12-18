mod bot;
mod core;
mod web;

use crate::core::{AppError, config::AppConfig, state::SharedState};

#[tokio::main]
async fn main() -> Result<(), AppError> {
    let config = AppConfig::load()?;
    let state = SharedState::default();

    // The bot and the website share one runtime and one process; if either
    // fails, both stop.
    tokio::select! {
        result = async { tokio::try_join!(bot::run(&config, state.clone()), web::run(&config, state)) } => {
            result?;
        }
        signal = tokio::signal::ctrl_c() => {
            signal?;
            println!("Shutting down.");
        }
    }
    Ok(())
}
