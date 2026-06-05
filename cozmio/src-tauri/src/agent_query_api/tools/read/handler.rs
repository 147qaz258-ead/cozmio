//! HTTP handler for `GET /tools/read`. Serializes ToolError to the
//! right StatusCode + body via the shared `map_tool_error`.

use axum::extract::{Query, State};
use axum::response::{IntoResponse, Response};
use axum::Json;
use serde::Deserialize;

use super::super::map_tool_error;
use super::super::WorldToolResponse;
use super::super::ToolContext;
use crate::agent_query_api::handlers::AppState;

#[derive(Deserialize, Debug, Default)]
pub struct ReadQuery {
    pub path: String,
    #[serde(default)]
    pub offset: Option<usize>,
    #[serde(default)]
    pub limit: Option<usize>,
}

pub async fn read_handler(
    State(state): State<AppState>,
    Query(q): Query<ReadQuery>,
) -> Response {
    let ctx = ToolContext::from_data_dir(state.data_dir.clone());
    match super::tool_read(&ctx, &q.path, q.offset, q.limit) {
        Ok(out) => (
            axum::http::StatusCode::OK,
            Json(WorldToolResponse { output: out }),
        )
            .into_response(),
        Err(e) => map_tool_error(e),
    }
}
