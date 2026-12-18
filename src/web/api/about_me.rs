//! About-me data APIs, read by the profile page and the editor page.
//!
//! - `GET /v1/root/about_me/events`: `calendarEvents` as stored, for the
//!   profile page.
//! - `GET /v1/root/about_me/calendar`: the editor's four-week calendar,
//!   built here (see `CalendarPayload`).
//! - `POST /v1/root/about_me/events`: add or delete one event, then answer
//!   like `GET .../calendar`. Owner only.
//! - `GET /v1/root/about_me/config`: the bio the profile page shows.
//! - `POST /v1/root/about_me/config`: save the bio. Owner only.
//!
//! Event text is NOT HTML-escaped: pages must insert it as text. The bio is
//! trusted HTML written by the owner.
//!
//! All checks and storage live in `core::services::about_me`; the editor
//! page checks input only to give quick feedback.

use hyper::{Request, StatusCode, body::Incoming};
use serde::{Deserialize, Serialize};

use crate::core::services::{
    about_me::{self, EditError},
    calendar::Date,
};
use crate::web::{
    WebState,
    middleware::auth::Viewer,
    response::{self, HttpResponse},
};

/// Returns `calendarEvents` from `DATA_DIR/about_me.json`, or `{}`.
pub fn events(state: &WebState) -> HttpResponse {
    let data: about_me::AboutMeData = about_me::load(&state.data_dir);
    response::json(StatusCode::OK, &data.calendar_events)
}

pub fn calendar(state: &WebState) -> HttpResponse {
    response::json(
        StatusCode::OK,
        &build_calendar(Date::today(), &about_me::load(&state.data_dir)),
    )
}

pub async fn update_events(
    state: &WebState,
    viewer: Viewer,
    request: Request<Incoming>,
) -> HttpResponse {
    if let Err(response) = require_owner(viewer) {
        return response;
    }
    let change: EventChange = match super::read_json(request).await {
        Ok(change) => change,
        Err(response) => return response,
    };
    let result = match &change {
        EventChange::Add { date, text } => about_me::add_event(&state.data_dir, date, text),
        EventChange::Delete { date, index, text } => {
            about_me::delete_event(&state.data_dir, date, *index, text)
        }
    };
    if let Err(error) = result {
        return edit_error(error);
    }
    calendar(state)
}

pub fn config(state: &WebState) -> HttpResponse {
    let data = about_me::load(&state.data_dir);
    response::json(
        StatusCode::OK,
        &ConfigPayload {
            bio: data.profile_config.bio_or_default().to_owned(),
            max_bio_chars: about_me::MAX_BIO_CHARS,
        },
    )
}

pub async fn update_config(
    state: &WebState,
    viewer: Viewer,
    request: Request<Incoming>,
) -> HttpResponse {
    if let Err(response) = require_owner(viewer) {
        return response;
    }
    let change: ConfigChange = match super::read_json(request).await {
        Ok(change) => change,
        Err(response) => return response,
    };
    match about_me::set_bio(&state.data_dir, &change.bio) {
        Ok(bio) => response::json(
            StatusCode::OK,
            &ConfigPayload {
                bio,
                max_bio_chars: about_me::MAX_BIO_CHARS,
            },
        ),
        Err(error) => edit_error(error),
    }
}

fn require_owner(viewer: Viewer) -> Result<(), HttpResponse> {
    if viewer.allows("owner") {
        Ok(())
    } else {
        Err(response::json_error(
            StatusCode::FORBIDDEN,
            "Only the site owner can make changes.",
        ))
    }
}

fn edit_error(error: EditError) -> HttpResponse {
    match error {
        EditError::Invalid(message) => response::json_error(StatusCode::BAD_REQUEST, &message),
        EditError::Conflict(message) => response::json_error(StatusCode::CONFLICT, &message),
        EditError::Storage(message) => {
            eprintln!("Could not save an about-me edit: {message}");
            response::json_error(
                StatusCode::INTERNAL_SERVER_ERROR,
                "The change could not be saved.",
            )
        }
    }
}

fn build_calendar(today: Date, data: &about_me::AboutMeData) -> CalendarPayload {
    CalendarPayload {
        today: today.to_string(),
        max_event_chars: about_me::MAX_EVENT_CHARS,
        max_events_per_day: about_me::MAX_EVENTS_PER_DAY,
        days: today
            .window()
            .into_iter()
            .map(|date| CalendarDay {
                date: date.to_string(),
                day: date.day(),
                weekday: date.weekday(),
                label: date.label(),
                is_today: date == today,
                other_month: date.month() != today.month(),
                events: data.events_on(date),
            })
            .collect(),
    }
}

// --- Requests ---

/// `{ "action": "add", "date": "YYYY-MM-DD", "text": "..." }` or
/// `{ "action": "delete", "date": "...", "index": 0, "text": "<current text>" }`.
#[derive(Deserialize)]
#[serde(tag = "action", rename_all = "lowercase")]
enum EventChange {
    Add {
        date: String,
        text: String,
    },
    Delete {
        date: String,
        index: usize,
        text: String,
    },
}

#[derive(Deserialize)]
struct ConfigChange {
    bio: String,
}

// --- Responses; field names match what pages/editor/editor.js reads ---

/// Four weeks, Sunday first, from the Sunday of last week, in the owner's
/// time zone.
#[derive(Serialize)]
#[serde(rename_all = "camelCase")]
struct CalendarPayload {
    /// `YYYY-MM-DD`.
    today: String,
    max_event_chars: usize,
    max_events_per_day: usize,
    days: Vec<CalendarDay>,
}

#[derive(Serialize)]
#[serde(rename_all = "camelCase")]
struct CalendarDay {
    /// `YYYY-MM-DD`; the key to send back when editing this day.
    date: String,
    /// Day of the month.
    day: u32,
    /// 0 = Sunday ... 6 = Saturday.
    weekday: u32,
    /// For example `Monday, December 7, 2026`.
    label: String,
    is_today: bool,
    /// The day is in a different month than today.
    other_month: bool,
    /// Plain text, not escaped.
    events: Vec<String>,
}

#[derive(Serialize)]
#[serde(rename_all = "camelCase")]
struct ConfigPayload {
    bio: String,
    max_bio_chars: usize,
}

#[cfg(test)]
mod tests {
    use super::*;
    use serde_json::json;

    #[test]
    fn builds_the_four_week_calendar() {
        let data: about_me::AboutMeData = serde_json::from_value(json!({
            "calendarEvents": { "2026-12-07": ["<b>Stream</b>"], "2026-11-30": ["x"] }
        }))
        .unwrap();
        let today = Date::parse("2026-12-07").unwrap();
        let value = serde_json::to_value(build_calendar(today, &data)).unwrap();

        assert_eq!(value["today"], "2026-12-07");
        assert_eq!(value["maxEventChars"], about_me::MAX_EVENT_CHARS);
        let days = value["days"].as_array().unwrap();
        assert_eq!(days.len(), 28);
        assert_eq!(days[0]["date"], "2026-11-29");
        assert_eq!(days[0]["weekday"], 0);
        assert_eq!(days[0]["otherMonth"], true);
        assert_eq!(days[1]["events"], json!(["x"]));
        assert_eq!(days[8]["date"], "2026-12-07");
        assert_eq!(days[8]["isToday"], true);
        assert_eq!(days[8]["label"], "Monday, December 7, 2026");
        assert_eq!(days[8]["events"], json!(["<b>Stream</b>"]));
        assert_eq!(days[9]["isToday"], false);
    }

    #[test]
    fn reads_event_changes() {
        let add: EventChange =
            serde_json::from_value(json!({ "action": "add", "date": "2026-12-07", "text": "a" }))
                .unwrap();
        assert!(matches!(add, EventChange::Add { .. }));
        let delete: EventChange = serde_json::from_value(
            json!({ "action": "delete", "date": "2026-12-07", "index": 2, "text": "a" }),
        )
        .unwrap();
        assert!(matches!(delete, EventChange::Delete { index: 2, .. }));
        assert!(
            serde_json::from_value::<EventChange>(json!({ "action": "drop", "date": "x" }))
                .is_err()
        );
        assert!(
            serde_json::from_value::<EventChange>(
                json!({ "action": "delete", "date": "x", "index": -1, "text": "a" })
            )
            .is_err()
        );
    }
}
