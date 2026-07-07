//! HTTP handler for `GET /tools/read`. Serializes ToolError to the
//! right StatusCode + body via the shared `map_tool_error`.

use axum::extract::{Query, State};
use axum::response::{IntoResponse, Response};
use axum::Json;
use serde::Deserialize;

use super::super::map_tool_error;
use super::super::ToolContext;
use crate::AppState;

#[derive(Deserialize, Debug, Default)]
pub struct ReadQuery {
    pub path: String,
    #[serde(default)]
    pub offset: Option<usize>,
    #[serde(default)]
    pub limit: Option<usize>,
}

pub async fn read_handler(State(state): State<AppState>, Query(q): Query<ReadQuery>) -> Response {
    let ctx = ToolContext::from_data_dir(state.data_dir.clone());
    match super::tool_read(&ctx, &q.path, q.offset, q.limit) {
        Ok(read_result) => (
            axum::http::StatusCode::OK,
            Json(serde_json::to_value(&read_result).unwrap_or_default()),
        )
            .into_response(),
        Err(e) => map_tool_error(e),
    }
}
