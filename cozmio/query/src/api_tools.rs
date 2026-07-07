//! HTTP compatibility facade for the generic model tool surface.
//!
//! Tool definitions and pure implementations live in `crate::tools`.
//! This module remains so existing HTTP route paths and older imports keep
//! working while ownership sits in the top-level tools feature.

pub use super::api_tool_registry as registry;

pub use crate::tools::{
    bash, edit, get_screenshot, glob, grep, memory_search, read, web_fetch, write, ToolContext,
    ToolError,
};

pub fn router() -> axum::Router<super::api_handlers::AppState> {
    use axum::routing::{get, post};
    axum::Router::new()
        .route(
            "/tools/read",
            get(crate::tools::read::handler::read_handler),
        )
        .route(
            "/tools/grep",
            get(crate::tools::grep::handler::grep_handler),
        )
        .route(
            "/tools/glob",
            get(crate::tools::glob::handler::glob_handler),
        )
        .route(
            "/tools/write",
            post(crate::tools::write::handler::write_handler),
        )
        .route(
            "/tools/edit",
            post(crate::tools::edit::handler::edit_handler),
        )
        .route(
            "/tools/bash",
            post(crate::tools::bash::handler::bash_handler),
        )
        .route(
            "/tools/web_fetch",
            post(crate::tools::web_fetch::handler::web_fetch_handler),
        )
        .route(
            "/tools/get_screenshot",
            get(crate::tools::get_screenshot::handler::handle_get_screenshot),
        )
        .route(
            "/tools/memory_search",
            get(crate::tools::memory_search::handler::memory_search_handler),
        )
}

/// Local replica of `cozmio_tools::WorldToolResponse` (which is `pub(crate)`
/// and therefore inaccessible cross-crate). Same shape: a single `output`
/// string serialised as JSON.
#[derive(serde::Serialize)]
pub(crate) struct WorldToolResponse {
    pub output: String,
}

/// Local replica of `cozmio_tools::map_tool_error` (which is `pub(crate)` and
/// therefore inaccessible cross-crate). Uses the public `ToolError` fields.
pub(crate) fn map_tool_error(err: ToolError) -> axum::response::Response {
    use axum::http::StatusCode;
    use axum::response::IntoResponse;
    use axum::Json;

    let status = match err.error_kind.as_str() {
        "path_out_of_allowed_roots" | "missing_capability" => StatusCode::FORBIDDEN,
        "not_found" | "file_not_found" => StatusCode::NOT_FOUND,
        "is_a_directory" | "invalid_argument" | "invalid_pattern" | "hash_mismatch"
        | "invalid_range" => StatusCode::BAD_REQUEST,
        "permission_denied" | "write_failed" => StatusCode::FORBIDDEN,
        _ => StatusCode::INTERNAL_SERVER_ERROR,
    };

    let mut body = serde_json::json!({
        "error": err.error_kind,
        "detail": err.message,
    });
    if !err.requested_path.is_empty() {
        body["requested_path"] = serde_json::json!(err.requested_path);
    }
    if !err.resolved_path.is_empty() {
        body["resolved_path"] = serde_json::json!(err.resolved_path);
    }
    if !err.cwd_or_runtime_root.is_empty() {
        body["cwd_or_runtime_root"] = serde_json::json!(err.cwd_or_runtime_root);
    }
    if !err.status.is_empty() {
        body["status"] = serde_json::json!(err.status);
    }
    if !err.suggestion.is_empty() {
        body["suggestion"] = serde_json::json!(err.suggestion);
    }

    (status, Json(body)).into_response()
}

/// Allow axum handlers typed with `cozmio_tools::AppState` to be served from a
/// `Router<api_handlers::AppState>`. The tools handlers only need `data_dir`,
/// which is present on both state types.
impl axum::extract::FromRef<super::api_handlers::AppState> for cozmio_tools::AppState {
    fn from_ref(state: &super::api_handlers::AppState) -> Self {
        Self {
            data_dir: state.data_dir.clone(),
            tasks: std::sync::Arc::new(std::sync::Mutex::new(cozmio_tools::TaskStore::default())),
            teams: std::sync::Arc::new(std::sync::Mutex::new(cozmio_tools::TeamStore::default())),
            plan_mode: std::sync::Arc::new(std::sync::Mutex::new(
                cozmio_tools::PlanModeState::default(),
            )),
            worktrees: std::sync::Arc::new(std::sync::Mutex::new(
                cozmio_tools::WorktreeStore::default(),
            )),
            hook_config: None,
        }
    }
}
