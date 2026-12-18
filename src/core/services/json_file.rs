//! Small JSON files in `DATA_DIR` that the bot and the website both read and
//! write (`channel_themes.json`, `guild_settings.json`).
//!
//! Reads never fail: a missing or broken file reads as the default, and the
//! problem is logged. Writes go through a temporary file and a rename, so a
//! crash cannot leave a file half written, and a file that is not valid JSON
//! is never overwritten.

use std::{
    fmt,
    io::ErrorKind,
    path::Path,
    sync::{Mutex, PoisonError},
};

use serde::{Serialize, de::DeserializeOwned};

/// A file could not be read, parsed, or written. For the server log only.
#[derive(Debug)]
pub struct StorageError(pub String);

impl fmt::Display for StorageError {
    fn fmt(&self, f: &mut fmt::Formatter<'_>) -> fmt::Result {
        f.write_str(&self.0)
    }
}

impl std::error::Error for StorageError {}

/// Reads `path` as `T`, or returns `T::default()` when it is missing or
/// invalid (invalid files are logged).
pub fn load<T: DeserializeOwned + Default>(path: &Path) -> T {
    match std::fs::read_to_string(path) {
        Ok(contents) if contents.trim().is_empty() => T::default(),
        Ok(contents) => serde_json::from_str(&contents).unwrap_or_else(|error| {
            eprintln!("Invalid JSON in {}: {error}", path.display());
            T::default()
        }),
        Err(error) if error.kind() == ErrorKind::NotFound => T::default(),
        Err(error) => {
            eprintln!("Could not read {}: {error}", path.display());
            T::default()
        }
    }
}

/// Reads `path` as `T` (missing: default), lets `change` edit it, then
/// replaces the file. `lock` lets one change at a time run for this file.
pub fn update<T, R>(
    lock: &Mutex<()>,
    path: &Path,
    change: impl FnOnce(&mut T) -> R,
) -> Result<R, StorageError>
where
    T: Serialize + DeserializeOwned + Default,
{
    let _guard = lock.lock().unwrap_or_else(PoisonError::into_inner);
    let storage = |action: &str, error: &dyn fmt::Display| {
        StorageError(format!("could not {action} {}: {error}", path.display()))
    };

    let mut value: T = match std::fs::read_to_string(path) {
        Ok(contents) if contents.trim().is_empty() => T::default(),
        Ok(contents) => {
            serde_json::from_str(&contents).map_err(|error| storage("parse", &error))?
        }
        Err(error) if error.kind() == ErrorKind::NotFound => T::default(),
        Err(error) => return Err(storage("read", &error)),
    };

    let result = change(&mut value);

    let mut contents =
        serde_json::to_string_pretty(&value).map_err(|error| storage("serialize", &error))?;
    contents.push('\n');
    if let Some(folder) = path.parent() {
        std::fs::create_dir_all(folder).map_err(|error| storage("create the folder of", &error))?;
    }
    let mut temp_path = path.as_os_str().to_owned();
    temp_path.push(".tmp");
    std::fs::write(&temp_path, contents).map_err(|error| storage("write", &error))?;
    std::fs::rename(&temp_path, path).map_err(|error| storage("replace", &error))?;
    Ok(result)
}

#[cfg(test)]
mod tests {
    use super::*;
    use std::collections::BTreeMap;

    static LOCK: Mutex<()> = Mutex::new(());

    fn temp_file(name: &str) -> std::path::PathBuf {
        let dir =
            std::env::temp_dir().join(format!("fluffs-json-file-{name}-{}", std::process::id()));
        let _ = std::fs::remove_dir_all(&dir);
        dir.join("data.json")
    }

    #[test]
    fn missing_files_read_as_default_and_updates_create_them() {
        let path = temp_file("create");
        let empty: BTreeMap<String, u32> = load(&path);
        assert!(empty.is_empty());

        let count = update(&LOCK, &path, |map: &mut BTreeMap<String, u32>| {
            map.insert("a".to_owned(), 1);
            map.len()
        })
        .unwrap();
        assert_eq!(count, 1);
        let loaded: BTreeMap<String, u32> = load(&path);
        assert_eq!(loaded["a"], 1);
    }

    #[test]
    fn never_overwrites_an_invalid_file() {
        let path = temp_file("invalid");
        std::fs::create_dir_all(path.parent().unwrap()).unwrap();
        std::fs::write(&path, "{ not json").unwrap();
        let result = update(&LOCK, &path, |_: &mut BTreeMap<String, u32>| ());
        assert!(result.is_err());
        assert_eq!(std::fs::read_to_string(&path).unwrap(), "{ not json");
    }
}
