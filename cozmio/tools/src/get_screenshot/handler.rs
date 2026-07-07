//! HTTP handler for the `get_screenshot` tool.

use axum::extract::Query;
use axum::response::Json;
use serde::Deserialize;
use serde_json::{json, Value};

use crate::get_screenshot::tool_get_screenshot;

#[derive(Debug, Deserialize, Default)]
pub struct GetScreenshotParams {}

pub async fn handle_get_screenshot(Query(_params): Query<GetScreenshotParams>) -> Json<Value> {
    match tool_get_screenshot() {
        Ok(result) => {
            Json(serde_json::to_value(&result).unwrap_or_else(
                |_| json!({"ok": true, "status": "ok", "error": "serialize_failed"}),
            ))
        }
        Err(e) => Json(json!({
            "ok": false,
            "status": "error",
            "error": {
                "kind": e.error_kind,
                "message": e.message,
            }
        })),
    }
}
