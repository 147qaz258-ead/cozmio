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
///
/// Recovery fields (`requested_path`, `resolved_path`, `allowed_roots`,
/// `accepted_path_forms`) are mechanical facts that help the model
/// retry with a correct path form. No semantic guidance — just the
/// raw path data.
#[derive(Debug, Clone, PartialEq, Serialize)]
pub struct ToolError {
    pub error_kind: String,
    pub message: String,
    /// The path the model originally requested.
    #[serde(skip_serializing_if = "String::is_empty")]
    pub requested_path: String,
    /// The resolved absolute path (best-effort; empty if resolution failed early).
    #[serde(skip_serializing_if = "String::is_empty")]
    pub resolved_path: String,
    /// Allowed root directories.
    #[serde(skip_serializing_if = "Vec::is_empty")]
    pub allowed_roots: Vec<String>,
    /// Path forms the tool accepts (e.g. `~/.cozmio/world/current.md`, `world/current.md`).
    #[serde(skip_serializing_if = "Vec::is_empty")]
    pub accepted_path_forms: Vec<String>,
}

impl ToolError {
    pub fn new(kind: &str, message: impl Into<String>) -> Self {
        Self {
            error_kind: kind.to_string(),
            message: message.into(),
            requested_path: String::new(),
            resolved_path: String::new(),
            allowed_roots: Vec::new(),
            accepted_path_forms: Vec::new(),
        }
    }

    /// Build a file_not_found error with recovery information.
    pub fn file_not_found_with_recovery(
        requested: &str,
        resolved: &str,
        roots: &[String],
    ) -> Self {
        let mut forms = Vec::new();
        // Derive accepted path forms from the requested path.
        if let Some(rest) = requested.strip_prefix("world/") {
            forms.push(format!("~/.cozmio/world/{}", rest));
            forms.push(format!("world/{}", rest));
        } else if let Some(rest) = requested.strip_prefix("memory/") {
            forms.push(format!("~/.cozmio/memory/{}", rest));
            forms.push(format!("memory/{}", rest));
        } else if let Some(rest) = requested.strip_prefix("~/.cozmio/") {
            forms.push(format!("~/.cozmio/{}", rest));
            // Also strip the prefix to get bare form.
            if let Some(bare) = rest.strip_prefix("world/") {
                forms.push(format!("world/{}", bare));
            } else if let Some(bare) = rest.strip_prefix("memory/") {
                forms.push(format!("memory/{}", bare));
            }
        }
        Self {
            error_kind: "file_not_found".to_string(),
            message: format!("{}: {}", requested, resolved),
            requested_path: requested.to_string(),
            resolved_path: resolved.to_string(),
            allowed_roots: roots.to_vec(),
            accepted_path_forms: forms,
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
///
/// Recovery fields (requested_path, resolved_path, allowed_roots,
/// accepted_path_forms) are included in the JSON body when present so
/// the model can retry with a correct path form.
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

    // Build response body with recovery fields when present.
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
    if !err.allowed_roots.is_empty() {
        body["allowed_roots"] = serde_json::json!(err.allowed_roots);
    }
    if !err.accepted_path_forms.is_empty() {
        body["accepted_path_forms"] = serde_json::json!(err.accepted_path_forms);
    }

    (status, Json(body)).into_response()
}

#[derive(Serialize)]
pub(crate) struct WorldToolResponse {
    pub output: String,
}
