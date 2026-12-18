//! Per-server command settings from the dashboard:
//! `DATA_DIR/guild_settings.json`.
//!
//! ```json
//! { "<guild id>": { "<command>": { "<setting>": <value> } } }
//! ```
//!
//! Only settings that differ from their defaults are stored; they are
//! checked by `command_catalog::CommandInfo::validate` before saving.

use std::{
    collections::{BTreeMap, HashMap},
    path::{Path, PathBuf},
    sync::Mutex,
};

use serde_json::{Map, Value};

use crate::core::services::{
    command_catalog::CommandInfo,
    json_file::{self, StorageError},
};

pub const FILE_NAME: &str = "guild_settings.json";

static WRITE_LOCK: Mutex<()> = Mutex::new(());

/// Guild id -> command -> settings.
type AllSettings = BTreeMap<String, BTreeMap<String, Map<String, Value>>>;

fn file_path(data_dir: &Path) -> PathBuf {
    data_dir.join(FILE_NAME)
}

/// Every server's saved settings, keyed by guild id, then command.
pub fn load_all(data_dir: &Path) -> HashMap<String, BTreeMap<String, Map<String, Value>>> {
    json_file::load(&file_path(data_dir))
}

/// The settings saved for one command in one server (defaults not filled).
pub fn load(data_dir: &Path, guild_id: u64, command: &str) -> Map<String, Value> {
    load_all(data_dir)
        .remove(&guild_id.to_string())
        .and_then(|mut commands| commands.remove(command))
        .unwrap_or_default()
}

/// Every setting of `command` in one server, defaults filled in.
pub fn load_with_defaults(
    data_dir: &Path,
    guild_id: u64,
    command: &CommandInfo,
) -> Map<String, Value> {
    command.with_defaults(&load(data_dir, guild_id, command.name))
}

/// Replaces one command's saved settings in one server. `settings` must
/// come from `CommandInfo::validate`; empty removes the entry.
pub fn save(
    data_dir: &Path,
    guild_id: u64,
    command: &str,
    settings: Map<String, Value>,
) -> Result<(), StorageError> {
    json_file::update(
        &WRITE_LOCK,
        &file_path(data_dir),
        |all: &mut AllSettings| {
            let guild_key = guild_id.to_string();
            let commands = all.entry(guild_key.clone()).or_default();
            if settings.is_empty() {
                commands.remove(command);
            } else {
                commands.insert(command.to_owned(), settings);
            }
            if commands.is_empty() {
                all.remove(&guild_key);
            }
        },
    )
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::core::services::command_catalog;
    use serde_json::json;

    #[test]
    fn saves_and_clears_settings() {
        let dir = std::env::temp_dir().join(format!("fluffs-settings-{}", std::process::id()));
        let _ = std::fs::remove_dir_all(&dir);
        let theme = command_catalog::find("theme").unwrap();

        let settings = json!({ "separator": "┃" }).as_object().unwrap().clone();
        save(&dir, 1, "theme", settings).unwrap();
        assert_eq!(load(&dir, 1, "theme")["separator"], "┃");
        assert_eq!(load_with_defaults(&dir, 1, theme)["include_voice"], true);
        assert!(load(&dir, 2, "theme").is_empty());

        save(&dir, 1, "theme", Map::new()).unwrap();
        assert!(load_all(&dir).is_empty());
    }
}
