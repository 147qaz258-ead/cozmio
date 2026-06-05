//! HTTP handler for `GET /tools/glob`.

use axum::extract::{Query, State};
use axum::response::{IntoResponse, Response};
use axum::Json;
use serde::Deserialize;

use super::super::map_tool_error;
use super::super::WorldToolResponse;
use super::super::ToolContext;
use crate::agent_query_api::handlers::AppState;

#[derive(Deserialize, Debug, Default)]
pub struct GlobQuery {
    pub pattern: String,
}

pub async fn glob_handler(
    State(state): State<AppState>,
    Query(q): Query<GlobQuery>,
) -> Response {
    let ctx = ToolContext::from_data_dir(state.data_dir.clone());
    match super::tool_glob(&ctx, &q.pattern) {
        Ok(out) => (
            axum::http::StatusCode::OK,
            Json(WorldToolResponse { output: out }),
        )
            .into_response(),
        Err(e) => map_tool_error(e),
    }
}
