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
pub mod registry;
pub mod shared;
pub mod write;

/// Per-call configuration injected by the HTTP layer (or tests). The
/// pure functions take `data_dir` so they have a stable answer for
/// "is this path inside our roots?" without consulting any
/// process-global state.
///
/// When a `CapabilityManifest` is loaded, path resolution uses the
/// manifest's alias→path mapping instead of hardcoded world/memory roots.
#[derive(Debug, Clone)]
pub struct ToolContext {
    pub data_dir: PathBuf,
    /// Optional capability root manifest. When present, all path
    /// resolution goes through the manifest. When absent, falls back
    /// to legacy hardcoded world/memory roots.
    pub manifest: Option<crate::memory_runtime::CapabilityManifest>,
}

impl ToolContext {
    pub fn new(data_dir: PathBuf) -> Self {
        Self {
            data_dir,
            manifest: None,
        }
    }

    /// Construct with an explicit capability manifest.
    pub fn with_manifest(
        data_dir: PathBuf,
        manifest: crate::memory_runtime::CapabilityManifest,
    ) -> Self {
        Self {
            data_dir,
            manifest: Some(manifest),
        }
    }

    /// Construct from data_dir, loading the manifest from disk if present.
    /// Falls back to no-manifest mode if the file is missing or unparseable.
    pub fn from_data_dir(data_dir: PathBuf) -> Self {
        let roots_json = data_dir.join("capabilities").join("roots.json");
        match crate::memory_runtime::workspace_bootstrap::load_capability_manifest(&roots_json) {
            Ok(Some(manifest)) => Self {
                data_dir,
                manifest: Some(manifest),
            },
            _ => Self {
                data_dir,
                manifest: None,
            },
        }
    }

    /// Roots where `read=true`. For read/grep/glob tools.
    /// If no manifest, falls back to legacy world + memory.
    pub fn readable_roots(&self) -> Vec<PathBuf> {
        if let Some(m) = &self.manifest {
            m.roots
                .iter()
                .filter(|r| r.read)
                .map(|r| PathBuf::from(&r.path))
                .collect()
        } else {
            vec![self.data_dir.join("world"), self.data_dir.join("memory")]
        }
    }

    /// Roots where `write=true`. For the write tool.
    pub fn writable_roots(&self) -> Vec<PathBuf> {
        if let Some(m) = &self.manifest {
            m.roots
                .iter()
                .filter(|r| r.write)
                .map(|r| PathBuf::from(&r.path))
                .collect()
        } else {
            // Legacy: only memory is writable by default
            vec![self.data_dir.join("memory")]
        }
    }

    /// All known alias→path mappings from the manifest.
    /// Returns empty vec if no manifest (legacy mode uses hardcoded expansion).
    pub fn alias_paths(&self) -> Vec<(String, PathBuf)> {
        if let Some(m) = &self.manifest {
            m.roots
                .iter()
                .map(|r| (r.alias.clone(), PathBuf::from(&r.path)))
                .collect()
        } else {
            vec![
                ("world".to_string(), self.data_dir.join("world")),
                ("memory".to_string(), self.data_dir.join("memory")),
            ]
        }
    }

    /// Check if a root alias has a specific capability.
    pub fn root_has_capability(&self, alias: &str, cap: &str) -> bool {
        if let Some(m) = &self.manifest {
            m.roots
                .iter()
                .find(|r| r.alias == alias)
                .map(|r| match cap {
                    "read" => r.read,
                    "write" => r.write,
                    _ => false,
                })
                .unwrap_or(false)
        } else {
            // Legacy fallback
            match (alias, cap) {
                ("world", "read") | ("memory", "read") | ("memory", "write") => true,
                _ => false,
            }
        }
    }

    /// `<data_dir>/world` and `<data_dir>/memory`. Both roots are
    /// canonicalized at validation time so symlinks pointing outside
    /// still get rejected.
    ///
    /// Deprecated: use `readable_roots()` or `writable_roots()` instead.
    pub fn allowed_roots(&self) -> Vec<PathBuf> {
        self.readable_roots()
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
    ///
    /// Generates accepted path forms for all known aliases (world, memory,
    /// workspace, skills, and any custom aliases).
    pub fn file_not_found_with_recovery(
        requested: &str,
        resolved: &str,
        roots: &[String],
    ) -> Self {
        let mut forms = Vec::new();
        // Derive accepted path forms from the requested path.
        // Try all common aliases.
        for alias in &["world", "memory", "workspace", "skills"] {
            let prefix_bare = format!("{}/", alias);
            if let Some(rest) = requested.strip_prefix(&prefix_bare) {
                forms.push(format!("~/.cozmio/{}/{}", alias, rest));
                forms.push(format!("{}/{}", alias, rest));
            }
        }
        if let Some(rest) = requested.strip_prefix("~/.cozmio/") {
            forms.push(format!("~/.cozmio/{}", rest));
            for alias in &["world", "memory", "workspace", "skills"] {
                let prefix = format!("{}/", alias);
                if let Some(bare) = rest.strip_prefix(&prefix) {
                    forms.push(format!("{}/{}", alias, bare));
                }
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
    use axum::routing::{get, post};
    axum::Router::new()
        .route("/tools/read", get(read::handler::read_handler))
        .route("/tools/grep", get(grep::handler::grep_handler))
        .route("/tools/glob", get(glob::handler::glob_handler))
        .route("/tools/write", post(write::handler::write_handler))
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
        "path_out_of_allowed_roots" | "missing_capability" => StatusCode::FORBIDDEN,
        "file_not_found" => StatusCode::NOT_FOUND,
        "is_a_directory" | "invalid_argument" | "invalid_pattern"
        | "hash_mismatch" | "invalid_range" => StatusCode::BAD_REQUEST,
        "permission_denied" | "write_failed" => StatusCode::FORBIDDEN,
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
