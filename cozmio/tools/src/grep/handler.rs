//! HTTP handler for `GET /tools/grep`. Serializes GrepResult to JSON
//! directly (no double-encoding via WorldToolResponse).

use axum::extract::{Query, State};
use axum::response::{IntoResponse, Response};
use axum::Json;
use serde::Deserialize;

use super::super::map_tool_error;
use super::super::ToolContext;
use super::{GrepMode, GrepOptions};
use crate::AppState;

#[derive(Deserialize, Debug, Default)]
pub struct GrepQuery {
    pub pattern: String,
    #[serde(default)]
    pub path: Option<String>,
    #[serde(default)]
    pub glob: Option<String>,
    #[serde(default)]
    pub output_mode: Option<String>,
    #[serde(default)]
    pub max_results: Option<usize>,
}

pub async fn grep_handler(State(state): State<AppState>, Query(q): Query<GrepQuery>) -> Response {
    let ctx = ToolContext::from_data_dir(state.data_dir.clone());
    let mode = match GrepMode::parse(q.output_mode.as_deref().unwrap_or("")) {
        Ok(m) => m,
        Err(e) => return map_tool_error(e),
    };
    let opts = GrepOptions {
        path: q.path,
        glob: q.glob,
        output_mode: mode,
        max_results: q.max_results,
    };
    match super::tool_grep(&ctx, &q.pattern, &opts) {
        Ok(grep_result) => (
            axum::http::StatusCode::OK,
            Json(serde_json::to_value(&grep_result).unwrap_or_default()),
        )
            .into_response(),
        Err(e) => map_tool_error(e),
    }
}
