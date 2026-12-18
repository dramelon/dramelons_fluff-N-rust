//! The about-me page's editable data: `DATA_DIR/about_me.json`.
//!
//! ```json
//! {
//!   "calendarEvents": { "2026-07-31": ["event text", "..."] },
//!   "profileConfig": { "pronouns": "...", "bio": "...", "bannerUrl": "...",
//!                      "theme": { ... }, "badges": [ ... ], "clan": { ... } }
//! }
//! ```
//!
//! Every field is optional; missing profile fields fall back to the defaults
//! the website uses.
//!
//! The editor page changes the file only through `add_event`,
//! `delete_event`, and `set_bio`. They check their input, keep every field
//! they do not change, and replace the file in one step so a crash cannot
//! leave it half written.

use std::{
    io::ErrorKind,
    path::Path,
    sync::{Mutex, PoisonError},
};

use serde::Deserialize;
use serde_json::{Map, Value};

use crate::core::services::calendar::Date;

pub const FILE_NAME: &str = "about_me.json";

/// Longest event text, in characters.
pub const MAX_EVENT_CHARS: usize = 300;
/// Most events one day can hold.
pub const MAX_EVENTS_PER_DAY: usize = 20;
/// Longest bio, in characters.
pub const MAX_BIO_CHARS: usize = 5000;

/// Shown when `profileConfig.bio` is not set. An empty bio hides the section.
pub const DEFAULT_BIO: &str = r#"<img src="https://cdn.discordapp.com/emojis/918640347561742368.webp?size=80" alt="alert" class="bio-emoji"> <strong>NO ANY KIND OF "DM" ADVERTISING</strong>
~~~~
<img src="https://cdn.discordapp.com/emojis/1484350743518384198.webp?size=80" alt="MelonWawa" class="bio-emoji"> lvl21, is programmer uwu
✏️ Rbx: 0xRaw | ENFP
🍉 hybrid furred feral dergon-cat 🐟"#;

/// Lets one edit at a time read, change, and write the file.
static WRITE_LOCK: Mutex<()> = Mutex::new(());

#[derive(Deserialize, Default)]
#[serde(rename_all = "camelCase")]
pub struct AboutMeData {
    /// Date key (`YYYY-MM-DD`) -> list of event texts, passed to the page as is.
    #[serde(default = "empty_object")]
    pub calendar_events: Value,
    #[serde(default)]
    pub profile_config: ProfileConfig,
}

impl AboutMeData {
    /// The event texts saved for `date`; entries that are not text are skipped.
    pub fn events_on(&self, date: Date) -> Vec<String> {
        self.calendar_events
            .get(date.to_string())
            .and_then(Value::as_array)
            .map(|events| {
                events
                    .iter()
                    .filter_map(Value::as_str)
                    .map(str::to_owned)
                    .collect()
            })
            .unwrap_or_default()
    }
}

/// Owner-edited profile settings that Discord does not give to bots.
#[derive(Deserialize, Default)]
#[serde(rename_all = "camelCase")]
pub struct ProfileConfig {
    pub pronouns: Option<String>,
    /// Trusted HTML written by the owner; the page sanitizes it again.
    pub bio: Option<String>,
    /// Used when Discord returns no banner.
    pub banner_url: Option<String>,
    /// Keys here replace the matching default theme colors.
    #[serde(default)]
    pub theme: Map<String, Value>,
    /// Replaces the default badge list when present.
    pub badges: Option<Vec<ProfileBadge>>,
    #[serde(default)]
    pub clan: ProfileClan,
}

impl ProfileConfig {
    /// The bio the profile page shows: the saved one, or `DEFAULT_BIO`.
    pub fn bio_or_default(&self) -> &str {
        self.bio.as_deref().unwrap_or(DEFAULT_BIO)
    }
}

#[derive(Deserialize, Clone)]
pub struct ProfileBadge {
    pub title: String,
    pub icon: String,
}

#[derive(Deserialize, Default)]
pub struct ProfileClan {
    pub tag: Option<String>,
    pub badge: Option<String>,
}

/// Reads the file, or returns empty data when it is missing or invalid.
/// Problems are logged, never returned, so the page still loads.
pub fn load(data_dir: &Path) -> AboutMeData {
    let path = data_dir.join(FILE_NAME);
    match std::fs::read_to_string(&path) {
        Ok(contents) => serde_json::from_str(&contents).unwrap_or_else(|error| {
            eprintln!("Invalid JSON in {}: {error}", path.display());
            AboutMeData::default()
        }),
        Err(error) if error.kind() == ErrorKind::NotFound => AboutMeData::default(),
        Err(error) => {
            eprintln!("Could not read {}: {error}", path.display());
            AboutMeData::default()
        }
    }
}

fn empty_object() -> Value {
    Value::Object(Map::new())
}

/// Why an edit was refused.
#[derive(Debug)]
pub enum EditError {
    /// The input is not acceptable; the message can be shown to the editor.
    Invalid(String),
    /// The saved data changed since the editor loaded it; the message can be
    /// shown to the editor.
    Conflict(String),
    /// The file could not be read, parsed, or written. The message is for
    /// the server log only.
    Storage(String),
}

/// Adds `text` to the end of the events on `date_key` (`YYYY-MM-DD`).
pub fn add_event(data_dir: &Path, date_key: &str, text: &str) -> Result<(), EditError> {
    let date = parse_date(date_key)?;
    let text = clean_event_text(text)?;
    update_file(data_dir, |root| {
        let calendar = calendar_events_mut(root)?;
        let events = calendar
            .entry(date.to_string())
            .or_insert_with(|| Value::Array(Vec::new()));
        let Value::Array(events) = events else {
            return Err(EditError::Storage(format!(
                "calendarEvents.{date} is not an array"
            )));
        };
        if events.len() >= MAX_EVENTS_PER_DAY {
            return Err(EditError::Invalid(format!(
                "A day can hold at most {MAX_EVENTS_PER_DAY} events."
            )));
        }
        events.push(Value::String(text));
        Ok(())
    })
}

/// Removes the event at `index` on `date_key`, but only if its text is still
/// `expected_text`, so a page showing old data cannot delete the wrong
/// event. A day left with no events is removed from the file.
pub fn delete_event(
    data_dir: &Path,
    date_key: &str,
    index: usize,
    expected_text: &str,
) -> Result<(), EditError> {
    let key = parse_date(date_key)?.to_string();
    update_file(data_dir, |root| {
        let calendar = calendar_events_mut(root)?;
        let stale = || {
            EditError::Conflict(
                "That event changed since the page loaded. Reload and try again.".to_owned(),
            )
        };
        let Some(Value::Array(events)) = calendar.get_mut(&key) else {
            return Err(stale());
        };
        if events.get(index).and_then(Value::as_str) != Some(expected_text) {
            return Err(stale());
        }
        events.remove(index);
        if events.is_empty() {
            calendar.remove(&key);
        }
        Ok(())
    })
}

/// Saves the bio (trusted HTML from the owner), trimmed and with `\n` line
/// endings. An empty bio hides the section on the profile page. Returns the
/// saved text.
pub fn set_bio(data_dir: &Path, bio: &str) -> Result<String, EditError> {
    let bio = bio.replace("\r\n", "\n").trim().to_owned();
    if bio.chars().count() > MAX_BIO_CHARS {
        return Err(EditError::Invalid(format!(
            "The bio can be at most {MAX_BIO_CHARS} characters."
        )));
    }
    update_file(data_dir, |root| {
        let Value::Object(config) = root.entry("profileConfig").or_insert_with(empty_object) else {
            return Err(EditError::Storage(
                "profileConfig is not an object".to_owned(),
            ));
        };
        config.insert("bio".to_owned(), Value::String(bio.clone()));
        Ok(())
    })?;
    Ok(bio)
}

fn parse_date(date_key: &str) -> Result<Date, EditError> {
    Date::parse(date_key).ok_or_else(|| {
        EditError::Invalid("The date must be a real date written as YYYY-MM-DD.".to_owned())
    })
}

/// Trims the text and checks that it fits on one line of the calendar.
fn clean_event_text(text: &str) -> Result<String, EditError> {
    let text = text.trim();
    if text.is_empty() {
        return Err(EditError::Invalid("The event text is empty.".to_owned()));
    }
    if text.chars().count() > MAX_EVENT_CHARS {
        return Err(EditError::Invalid(format!(
            "An event can be at most {MAX_EVENT_CHARS} characters."
        )));
    }
    if text.chars().any(char::is_control) {
        return Err(EditError::Invalid(
            "An event cannot contain line breaks or other control characters.".to_owned(),
        ));
    }
    Ok(text.to_owned())
}

fn calendar_events_mut(
    root: &mut Map<String, Value>,
) -> Result<&mut Map<String, Value>, EditError> {
    match root.entry("calendarEvents").or_insert_with(empty_object) {
        Value::Object(calendar) => Ok(calendar),
        _ => Err(EditError::Storage(
            "calendarEvents is not an object".to_owned(),
        )),
    }
}

/// Reads the whole file as JSON, lets `change` edit it, then replaces the
/// file through a temporary file and a rename. Fields this crate does not
/// know about are kept. A file that is not valid JSON is never overwritten.
fn update_file(
    data_dir: &Path,
    change: impl FnOnce(&mut Map<String, Value>) -> Result<(), EditError>,
) -> Result<(), EditError> {
    let _guard = WRITE_LOCK.lock().unwrap_or_else(PoisonError::into_inner);
    let path = data_dir.join(FILE_NAME);
    let storage = |action: &str, error: &dyn std::fmt::Display| {
        EditError::Storage(format!("could not {action} {}: {error}", path.display()))
    };

    let mut root = match std::fs::read_to_string(&path) {
        Ok(contents) if contents.trim().is_empty() => Map::new(),
        Ok(contents) => match serde_json::from_str::<Value>(&contents) {
            Ok(Value::Object(root)) => root,
            Ok(_) => return Err(storage("edit", &"its top level is not an object")),
            Err(error) => return Err(storage("parse", &error)),
        },
        Err(error) if error.kind() == ErrorKind::NotFound => Map::new(),
        Err(error) => return Err(storage("read", &error)),
    };

    change(&mut root)?;

    let mut contents = serde_json::to_string_pretty(&Value::Object(root))
        .map_err(|error| storage("serialize", &error))?;
    contents.push('\n');
    std::fs::create_dir_all(data_dir).map_err(|error| storage("create the folder of", &error))?;
    let temp_path = data_dir.join(format!("{FILE_NAME}.tmp"));
    std::fs::write(&temp_path, contents).map_err(|error| storage("write", &error))?;
    std::fs::rename(&temp_path, &path).map_err(|error| storage("replace", &error))
}

#[cfg(test)]
mod tests {
    use super::*;
    use serde_json::json;

    #[test]
    fn missing_fields_use_defaults() {
        let data: AboutMeData =
            serde_json::from_str(r#"{ "profileConfig": { "bio": "hi" } }"#).unwrap();
        assert_eq!(data.calendar_events, empty_object());
        assert_eq!(data.profile_config.bio.as_deref(), Some("hi"));
        assert!(data.profile_config.badges.is_none());
        assert!(data.profile_config.theme.is_empty());
        assert_eq!(
            AboutMeData::default().profile_config.bio_or_default(),
            DEFAULT_BIO
        );
    }

    #[test]
    fn reads_the_events_of_one_day() {
        let data: AboutMeData = serde_json::from_value(
            json!({ "calendarEvents": { "2026-12-07": ["a", 1, "b"], "2026-12-08": "bad" } }),
        )
        .unwrap();
        assert_eq!(
            data.events_on(Date::parse("2026-12-07").unwrap()),
            ["a", "b"]
        );
        assert!(
            data.events_on(Date::parse("2026-12-08").unwrap())
                .is_empty()
        );
        assert!(
            data.events_on(Date::parse("2026-12-09").unwrap())
                .is_empty()
        );
    }

    /// A data folder under the system temp folder that does not exist yet.
    fn temp_data_dir(name: &str) -> std::path::PathBuf {
        let dir = std::env::temp_dir().join(format!(
            "fluffs-and-rust-about-me-{name}-{}",
            std::process::id()
        ));
        let _ = std::fs::remove_dir_all(&dir);
        dir
    }

    fn read_file(dir: &Path) -> Value {
        serde_json::from_str(&std::fs::read_to_string(dir.join(FILE_NAME)).unwrap()).unwrap()
    }

    #[test]
    fn adds_and_deletes_events_keeping_other_fields() {
        let dir = temp_data_dir("events");
        std::fs::create_dir_all(&dir).unwrap();
        std::fs::write(
            dir.join(FILE_NAME),
            r#"{ "calendarEvents": { "2026-01-02": ["old"] }, "profileConfig": { "pronouns": "x" }, "extra": 1 }"#,
        )
        .unwrap();

        add_event(&dir, "2026-12-07", "  Stream at 8 PM ").unwrap();
        add_event(&dir, "2026-12-07", "Second").unwrap();
        let file = read_file(&dir);
        assert_eq!(
            file["calendarEvents"]["2026-12-07"],
            json!(["Stream at 8 PM", "Second"])
        );
        assert_eq!(file["calendarEvents"]["2026-01-02"], json!(["old"]));
        assert_eq!(file["profileConfig"]["pronouns"], "x");
        assert_eq!(file["extra"], 1);

        assert!(matches!(
            delete_event(&dir, "2026-12-07", 0, "Second"),
            Err(EditError::Conflict(_))
        ));
        assert!(matches!(
            delete_event(&dir, "2026-12-08", 0, "Second"),
            Err(EditError::Conflict(_))
        ));
        delete_event(&dir, "2026-12-07", 1, "Second").unwrap();
        delete_event(&dir, "2026-12-07", 0, "Stream at 8 PM").unwrap();
        assert!(
            read_file(&dir)["calendarEvents"]
                .get("2026-12-07")
                .is_none()
        );

        let _ = std::fs::remove_dir_all(&dir);
    }

    #[test]
    fn rejects_bad_event_input_without_writing() {
        let dir = temp_data_dir("invalid");
        let invalid = |result| matches!(result, Err(EditError::Invalid(_)));
        assert!(invalid(add_event(&dir, "2026-02-30", "x")));
        assert!(invalid(add_event(&dir, "2026-12-07", "   ")));
        assert!(invalid(add_event(&dir, "2026-12-07", "a\nb")));
        assert!(invalid(add_event(
            &dir,
            "2026-12-07",
            &"x".repeat(MAX_EVENT_CHARS + 1)
        )));
        assert!(!dir.join(FILE_NAME).exists());

        for _ in 0..MAX_EVENTS_PER_DAY {
            add_event(&dir, "2026-12-07", "x").unwrap();
        }
        assert!(invalid(add_event(&dir, "2026-12-07", "one too many")));
        let _ = std::fs::remove_dir_all(&dir);
    }

    #[test]
    fn never_overwrites_an_invalid_file() {
        let dir = temp_data_dir("corrupt");
        std::fs::create_dir_all(&dir).unwrap();
        std::fs::write(dir.join(FILE_NAME), "{ not json").unwrap();
        assert!(matches!(set_bio(&dir, "hi"), Err(EditError::Storage(_))));
        assert_eq!(
            std::fs::read_to_string(dir.join(FILE_NAME)).unwrap(),
            "{ not json"
        );
        let _ = std::fs::remove_dir_all(&dir);
    }

    #[test]
    fn saves_a_trimmed_bio() {
        let dir = temp_data_dir("bio");
        assert_eq!(
            set_bio(&dir, "  <b>hi</b>\r\nthere \n").unwrap(),
            "<b>hi</b>\nthere"
        );
        assert_eq!(
            load(&dir).profile_config.bio_or_default(),
            "<b>hi</b>\nthere"
        );
        assert!(matches!(
            set_bio(&dir, &"x".repeat(MAX_BIO_CHARS + 1)),
            Err(EditError::Invalid(_))
        ));
        set_bio(&dir, "").unwrap();
        assert_eq!(load(&dir).profile_config.bio_or_default(), "");
        let _ = std::fs::remove_dir_all(&dir);
    }
}
