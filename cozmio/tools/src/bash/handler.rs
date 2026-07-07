//! HTTP handler for `POST /tools/bash`.

use axum::extract::State;
use axum::response::{IntoResponse, Response};
use axum::Json;
use serde::Deserialize;

use super::super::map_tool_error;
use super::super::ToolContext;
use crate::AppState;

#[derive(Deserialize, Debug)]
pub struct BashQuery {
    pub command: String,
    #[serde(default)]
    pub timeout_ms: Option<u64>,
    /// Optional shell type override ("bash" or "powershell"/"pwsh").
    /// When omitted, uses the default shell resolution.
    #[serde(default)]
    pub shell_type: Option<String>,
}

pub async fn bash_handler(State(state): State<AppState>, Json(q): Json<BashQuery>) -> Response {
    let ctx = ToolContext::from_data_dir(state.data_dir.clone());
    match super::tool_bash_with_shell(&ctx, &q.command, q.timeout_ms, q.shell_type.as_deref()).await
    {
        Ok(out) => (
            axum::http::StatusCode::OK,
            Json(serde_json::to_value(&out).unwrap_or_default()),
        )
            .into_response(),
        Err(e) => map_tool_error(e),
    }
}
