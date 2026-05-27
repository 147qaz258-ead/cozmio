//! Claude-Code-style一目录一工具 layout for the放权 tool surface.
//!
//! Each tool lives in its own subdirectory:
//! * `mod.rs` — pure function (`tool_*`) + tests
//! * `prompt.rs` — `NAME` / `DESCRIPTION` / `SPEC` (the JSON the model sees)
//! * `handler.rs` — Axum HTTP handler + Query struct
//!
//! Cross-tool concerns (path validation, shared types) live in
//! `shared/`. Adding a new tool = `mkdir tools/<name>/`, drop in
//! `mod.rs` + `prompt.rs` + `handler.rs`, and add it to
//! `register_routes` + `recall_tool_specs`.

use std::path::PathBuf;

use serde::Serialize;

pub mod glob;
pub mod grep;
pub mod read;
pub mod shared;

/// Per-call configuration injected by the HTTP layer (or tests). The
/// pure functions take `data_dir` so they have a stable answer for
/// "is this path inside our roots?" without consulting any
/// process-global state.
#[derive(Debug, Clone)]
pub struct ToolContext {
    pub data_dir: PathBuf,
}

impl ToolContext {
    pub fn new(data_dir: PathBuf) -> Self {
        Self { data_dir }
    }

    /// `<data_dir>/world` and `<data_dir>/memory`. Both roots are
    /// canonicalized at validation time so symlinks pointing outside
    /// still get rejected.
    pub fn allowed_roots(&self) -> [PathBuf; 2] {
        [self.data_dir.join("world"), self.data_dir.join("memory")]
    }
}

/// Structured error returned by every tool. JSON-serialized at the
/// HTTP boundary; consumed in-process by tests + future Tauri callers.
#[derive(Debug, Clone, PartialEq, Serialize)]
pub struct ToolError {
    pub error_kind: String,
    pub message: String,
}

impl ToolError {
    pub fn new(kind: &str, message: impl Into<String>) -> Self {
        Self {
            error_kind: kind.to_string(),
            message: message.into(),
        }
    }
}

/// Wire the three tool routes into an `axum::Router`. Called by
/// `agent_query_api::server::QueryApiServer::serve` via `.merge()`.
/// Returns a `Router<AppState>` (state generic but state value not yet
/// applied) so the outer router applies `with_state` once.
pub fn router() -> axum::Router<super::handlers::AppState> {
    use axum::routing::get;
    axum::Router::new()
        .route("/tools/read", get(read::handler::read_handler))
        .route("/tools/grep", get(grep::handler::grep_handler))
        .route("/tools/glob", get(glob::handler::glob_handler))
}

/// Map a `ToolError` to an HTTP response with the right StatusCode.
/// Shared across the three handlers.
pub(crate) fn map_tool_error(err: ToolError) -> axum::response::Response {
    use axum::http::StatusCode;
    use axum::response::IntoResponse;
    use axum::Json;

    let status = match err.error_kind.as_str() {
        "path_out_of_allowed_roots" => StatusCode::FORBIDDEN,
        "file_not_found" => StatusCode::NOT_FOUND,
        "is_a_directory" | "invalid_argument" | "invalid_pattern" => StatusCode::BAD_REQUEST,
        "permission_denied" => StatusCode::FORBIDDEN,
        _ => StatusCode::INTERNAL_SERVER_ERROR,
    };
    (
        status,
        Json(super::handlers::ErrorResponse {
            error: err.error_kind,
            detail: Some(err.message),
        }),
    )
        .into_response()
}

#[derive(Serialize)]
pub(crate) struct WorldToolResponse {
    pub output: String,
}
