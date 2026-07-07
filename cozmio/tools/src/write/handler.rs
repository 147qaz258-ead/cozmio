//! HTTP handler for `POST /tools/write`.

use axum::extract::State;
use axum::response::{IntoResponse, Response};
use axum::Json;
use serde::Deserialize;

use super::super::map_tool_error;
use super::super::ToolContext;
use super::super::ToolError;
use crate::AppState;

#[derive(Deserialize, Debug)]
pub struct WriteQuery {
    pub path: String,
    pub mode: String,
    #[serde(default)]
    pub content: Option<String>,
    #[serde(default)]
    pub expected_hash: Option<String>,
    #[serde(default)]
    pub patch: Option<PatchSpec>,
}

#[derive(Deserialize, Debug)]
pub struct PatchSpec {
    pub start_line: usize,
    pub end_line: usize,
    pub replacement: String,
}

pub async fn write_handler(State(state): State<AppState>, Json(q): Json<WriteQuery>) -> Response {
    let ctx = ToolContext::from_data_dir(state.data_dir.clone());

    let result = match q.mode.as_str() {
        "append" => {
            let content = q.content.as_deref().unwrap_or("");
            super::tool_append(&ctx, &q.path, content)
        }
        "replace" => {
            let content = q.content.as_deref().unwrap_or("");
            let Some(hash) = q.expected_hash.as_deref().filter(|hash| !hash.is_empty()) else {
                return map_tool_error(ToolError::new(
                    "invalid_argument",
                    "replace mode requires non-empty expected_hash from a prior read",
                ));
            };
            super::tool_replace(&ctx, &q.path, content, hash)
        }
        "patch" => {
            let Some(hash) = q.expected_hash.as_deref().filter(|hash| !hash.is_empty()) else {
                return map_tool_error(ToolError::new(
                    "invalid_argument",
                    "patch mode requires non-empty expected_hash from a prior read",
                ));
            };
            match q.patch {
                Some(p) => super::tool_patch(
                    &ctx,
                    &q.path,
                    hash,
                    p.start_line,
                    p.end_line,
                    &p.replacement,
                ),
                None => Err(ToolError::new(
                    "invalid_argument",
                    "patch mode requires 'patch' parameter with start_line, end_line, replacement",
                )),
            }
        }
        _ => Err(ToolError::new(
            "invalid_argument",
            format!(
                "unknown write mode: '{}'. Use append, replace, or patch",
                q.mode
            ),
        )),
    };

    match result {
        Ok(out) => (
            axum::http::StatusCode::OK,
            Json(serde_json::to_value(&out).unwrap_or_default()),
        )
            .into_response(),
        Err(e) => map_tool_error(e),
    }
}
