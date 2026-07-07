//! HTTP handler for `POST /tools/web_fetch`.

use axum::extract::State;
use axum::response::{IntoResponse, Response};
use axum::Json;
use serde::Deserialize;

use super::super::map_tool_error;
use super::super::ToolContext;
use crate::AppState;

#[derive(Deserialize, Debug)]
pub struct WebFetchQuery {
    pub url: String,
    #[serde(default)]
    pub prompt: Option<String>,
    #[serde(default)]
    pub timeout_ms: Option<u64>,
}

pub async fn web_fetch_handler(
    State(state): State<AppState>,
    Json(q): Json<WebFetchQuery>,
) -> Response {
    let ctx = ToolContext::from_data_dir(state.data_dir.clone());
    match super::tool_web_fetch(&ctx, &q.url, q.prompt.as_deref(), q.timeout_ms).await {
        Ok(out) => (
            axum::http::StatusCode::OK,
            Json(serde_json::to_value(&out).unwrap_or_default()),
        )
            .into_response(),
        Err(e) => map_tool_error(e),
    }
}
