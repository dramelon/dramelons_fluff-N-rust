//! Test API for the modal testing page (`/modaltesting` on the root site):
//! it answers with whatever status code the page asks for, so the page can
//! show how modals handle real server responses.
//!
//! `POST /v1/root/modaltesting/respond` with
//! `{ "status": 200, "delay_ms": 0, "value": <any JSON> }` (all optional):
//! - waits `delay_ms` (at most `MAX_DELAY_MS`), then answers `status`, which
//!   must be one of `ALLOWED_STATUSES`;
//! - 2xx: `{ "ok": true, "status", "received", "received_type", "delay_ms",
//!   "server_time_ms" }`;
//! - other statuses: `{ "error", "status", "received" }`, the same `error`
//!   shape as the other APIs;
//! - a bad request (unknown status, delay too long, unknown field, not JSON)
//!   gets a real 400 with an `error` message.
//!
//! `received` is the JSON the page sent, unchanged; pages must show it as
//! text.

use std::time::{Duration, SystemTime, UNIX_EPOCH};

use hyper::{Request, StatusCode, body::Incoming};
use serde::Deserialize;
use serde_json::{Value, json};

use crate::web::response::{self, HttpResponse};

/// Status codes the page may ask for.
const ALLOWED_STATUSES: [u16; 8] = [200, 201, 400, 403, 404, 429, 500, 503];
/// Longest wait the page may ask for.
const MAX_DELAY_MS: u64 = 3000;

#[derive(Deserialize)]
#[serde(deny_unknown_fields)]
struct RespondRequest {
    #[serde(default = "ok_status")]
    status: u16,
    #[serde(default)]
    delay_ms: u64,
    #[serde(default)]
    value: Value,
}

pub async fn respond(request: Request<Incoming>) -> HttpResponse {
    let body: RespondRequest = match super::read_json(request).await {
        Ok(body) => body,
        Err(response) => return response,
    };
    let status = match check(&body) {
        Ok(status) => status,
        Err(message) => return response::json_error(StatusCode::BAD_REQUEST, &message),
    };
    if body.delay_ms > 0 {
        tokio::time::sleep(Duration::from_millis(body.delay_ms)).await;
    }
    let now_ms = SystemTime::now()
        .duration_since(UNIX_EPOCH)
        .map_or(0, |elapsed| elapsed.as_millis());
    response::json(status, &payload(status, body.value, body.delay_ms, now_ms))
}

/// The status to answer, or why the request is refused.
fn check(body: &RespondRequest) -> Result<StatusCode, String> {
    if !ALLOWED_STATUSES.contains(&body.status) {
        return Err(format!(
            "status must be one of {ALLOWED_STATUSES:?}, not {}.",
            body.status
        ));
    }
    if body.delay_ms > MAX_DELAY_MS {
        return Err(format!(
            "delay_ms must be at most {MAX_DELAY_MS}, not {}.",
            body.delay_ms
        ));
    }
    StatusCode::from_u16(body.status).map_err(|error| error.to_string())
}

fn payload(status: StatusCode, received: Value, delay_ms: u64, now_ms: u128) -> Value {
    if status.is_success() {
        json!({
            "ok": true,
            "status": status.as_u16(),
            "received_type": type_name(&received),
            "received": received,
            "delay_ms": delay_ms,
            "server_time_ms": now_ms,
        })
    } else {
        json!({
            "error": format!(
                "The server answered {} {}, as the test asked.",
                status.as_u16(),
                status.canonical_reason().unwrap_or("")
            ),
            "status": status.as_u16(),
            "received": received,
        })
    }
}

fn type_name(value: &Value) -> &'static str {
    match value {
        Value::Null => "null",
        Value::Bool(_) => "boolean",
        Value::Number(_) => "number",
        Value::String(_) => "string",
        Value::Array(_) => "array",
        Value::Object(_) => "object",
    }
}

fn ok_status() -> u16 {
    200
}

#[cfg(test)]
mod tests {
    use super::*;

    fn request(value: Value) -> RespondRequest {
        serde_json::from_value(value).unwrap()
    }

    #[test]
    fn accepts_listed_statuses_and_short_delays() {
        assert_eq!(check(&request(json!({}))).unwrap(), StatusCode::OK);
        assert_eq!(
            check(&request(json!({ "status": 503, "delay_ms": 3000 }))).unwrap(),
            StatusCode::SERVICE_UNAVAILABLE
        );
        assert!(check(&request(json!({ "status": 302 }))).is_err());
        assert!(check(&request(json!({ "delay_ms": 3001 }))).is_err());
        assert!(serde_json::from_value::<RespondRequest>(json!({ "stat": 200 })).is_err());
    }

    #[test]
    fn echoes_the_value_with_its_type_or_an_error() {
        let ok = payload(StatusCode::CREATED, json!(["a"]), 5, 42);
        assert_eq!(ok["ok"], true);
        assert_eq!(ok["status"], 201);
        assert_eq!(ok["received"], json!(["a"]));
        assert_eq!(ok["received_type"], "array");
        assert_eq!(ok["server_time_ms"], 42);

        let failed = payload(StatusCode::NOT_FOUND, json!("<b>"), 0, 0);
        assert_eq!(
            failed["error"],
            "The server answered 404 Not Found, as the test asked."
        );
        assert_eq!(failed["received"], "<b>");
        assert!(failed.get("ok").is_none());
    }
}
