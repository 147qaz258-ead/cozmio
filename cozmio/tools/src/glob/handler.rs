//! HTTP handler for `GET /tools/glob`.

use axum::extract::{Query, State};
use axum::response::{IntoResponse, Response};
use axum::Json;
use serde::Deserialize;

use super::super::map_tool_error;
use super::super::ToolContext;
use crate::AppState;

#[derive(Deserialize, Debug, Default)]
pub struct GlobQuery {
    pub pattern: String,
}

pub async fn glob_handler(State(state): State<AppState>, Query(q): Query<GlobQuery>) -> Response {
    let ctx = ToolContext::from_data_dir(state.data_dir.clone());
    match super::tool_glob(&ctx, &q.pattern) {
        Ok(glob_result) => (
            axum::http::StatusCode::OK,
            Json(serde_json::to_value(&glob_result).unwrap_or_default()),
        )
            .into_response(),
        Err(e) => map_tool_error(e),
    }
}
