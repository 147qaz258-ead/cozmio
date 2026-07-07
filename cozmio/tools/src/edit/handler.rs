//! HTTP handler for `POST /tools/edit`.

use axum::extract::State;
use axum::response::{IntoResponse, Response};
use axum::Json;
use serde::Deserialize;

use super::super::map_tool_error;
use super::super::ToolContext;
use crate::AppState;

#[derive(Deserialize, Debug)]
pub struct EditQuery {
    pub path: String,
    pub old_string: String,
    pub new_string: String,
    #[serde(default)]
    pub replace_all: bool,
}

pub async fn edit_handler(State(state): State<AppState>, Json(q): Json<EditQuery>) -> Response {
    let ctx = ToolContext::from_data_dir(state.data_dir.clone());
    match super::tool_edit(&ctx, &q.path, &q.old_string, &q.new_string, q.replace_all) {
        Ok(out) => (
            axum::http::StatusCode::OK,
            Json(serde_json::to_value(&out).unwrap_or_default()),
        )
            .into_response(),
        Err(e) => map_tool_error(e),
    }
}
