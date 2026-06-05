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
    /// Allowed root directories. Kept for backward compatibility;
    /// value equals `available_roots`.
    #[serde(skip_serializing_if = "Vec::is_empty")]
    pub allowed_roots: Vec<String>,
    /// Path forms the tool accepts (e.g. `~/.cozmio/world/current.md`, `world/current.md`).
    #[serde(skip_serializing_if = "Vec::is_empty")]
    pub accepted_path_forms: Vec<String>,
    /// The root alias the requested path falls under (e.g. "world", "memory").
    #[serde(skip_serializing_if = "String::is_empty")]
    pub root_alias: String,
    /// All known root aliases available in the current context.
    #[serde(skip_serializing_if = "Vec::is_empty")]
    pub available_roots: Vec<String>,
    /// Mechanically generated suggested paths for the requested alias.
    #[serde(skip_serializing_if = "Vec::is_empty")]
    pub suggested_paths: Vec<String>,
    /// Machine-readable status (e.g. "file_not_found").
    #[serde(skip_serializing_if = "String::is_empty")]
    pub status: String,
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
            root_alias: String::new(),
            available_roots: Vec::new(),
            suggested_paths: Vec::new(),
            status: String::new(),
        }
    }

    /// Build a file_not_found error with recovery information.
    ///
    /// Generates accepted path forms for all known aliases (world, memory,
    /// workspace, skills, and any custom aliases). Also populates
    /// `root_alias`, `available_roots`, `suggested_paths`, and `status`.
    pub fn file_not_found_with_recovery(
        ctx: &ToolContext,
        requested: &str,
        resolved: &str,
    ) -> Self {
        let available: Vec<String> = ctx
            .readable_roots()
            .iter()
            .map(|p| p.display().to_string())
            .collect();

        // Find which root alias the requested path falls under.
        let root_alias = find_root_alias(ctx, requested);

        // Generate suggested paths from mechanical rules only.
        let suggested = generate_suggested_paths(ctx, requested, &root_alias);

        // Keep existing accepted_path_forms logic.
        let mut forms = Vec::new();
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
            allowed_roots: available.clone(), // backward compat
            accepted_path_forms: forms,
            root_alias,
            available_roots: available,
            suggested_paths: suggested,
            status: "file_not_found".to_string(),
        }
    }
}

/// Find which root alias the requested path falls under.
/// Returns an empty string if no alias matches.
fn find_root_alias(ctx: &ToolContext, requested: &str) -> String {
    for (alias, _path) in ctx.alias_paths() {
        if requested.starts_with(&format!("{}/", alias))
            || requested.starts_with(&format!("~/.cozmio/{}/", alias))
        {
            return alias;
        }
    }
    String::new()
}

/// Generate suggested paths using mechanical rules only — no semantic
/// judgment. Two strategies:
/// 1. Root-level known entries for the matched alias.
/// 2. Same-basename sibling matching if a file with that name exists
///    under the alias root.
fn generate_suggested_paths(
    ctx: &ToolContext,
    requested: &str,
    root_alias: &str,
) -> Vec<String> {
    let mut suggestions = Vec::new();

    // 1. Root-level known entries.
    let known_entries: &[(&str, &[&str])] = &[
        ("world", &["world/current.md", "world/days/"]),
        (
            "memory",
            &[
                "memory/MEMORY.md",
                "memory/user.md",
                "memory/world.md",
                "memory/workflow.md",
            ],
        ),
    ];
    for (alias, entries) in known_entries {
        if root_alias == *alias {
            for e in *entries {
                suggestions.push(e.to_string());
            }
        }
    }

    // 2. Same basename sibling suggestion.
    if let Some(basename) = requested.rsplit('/').next() {
        if let Some((_alias, root_path)) = ctx
            .alias_paths()
            .iter()
            .find(|(a, _)| a == root_alias)
            .map(|(a, p)| (a.clone(), p.clone()))
        {
            if let Ok(entries) = std::fs::read_dir(&root_path) {
                for entry in entries.filter_map(|e| e.ok()) {
                    if entry.file_name().to_string_lossy() == basename {
                        suggestions.push(format!("{}/{}", root_alias, basename));
                    }
                }
            }
        }
    }

    suggestions.sort();
    suggestions.dedup();
    suggestions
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
/// accepted_path_forms, root_alias, available_roots, suggested_paths,
/// status) are included in the JSON body when present so the model can
/// retry with a correct path form.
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
    if !err.root_alias.is_empty() {
        body["root_alias"] = serde_json::json!(err.root_alias);
    }
    if !err.available_roots.is_empty() {
        body["available_roots"] = serde_json::json!(err.available_roots);
    }
    if !err.suggested_paths.is_empty() {
        body["suggested_paths"] = serde_json::json!(err.suggested_paths);
    }
    if !err.status.is_empty() {
        body["status"] = serde_json::json!(err.status);
    }

    (status, Json(body)).into_response()
}

#[derive(Serialize)]
pub(crate) struct WorldToolResponse {
    pub output: String,
}

#[cfg(test)]
mod tests {
    use super::*;

    fn make_ctx() -> (tempfile::TempDir, ToolContext) {
        let tmp = tempfile::tempdir().unwrap();
        let data_dir = tmp.path().to_path_buf();
        std::fs::create_dir_all(data_dir.join("world")).unwrap();
        std::fs::create_dir_all(data_dir.join("memory")).unwrap();
        let ctx = ToolContext::new(data_dir);
        (tmp, ctx)
    }

    #[test]
    fn file_not_found_new_fields_memory_alias() {
        let (_t, ctx) = make_ctx();
        let err = ToolError::file_not_found_with_recovery(
            &ctx,
            "memory/DOES_NOT_EXIST.md",
            &ctx.data_dir
                .join("memory")
                .join("DOES_NOT_EXIST.md")
                .display()
                .to_string(),
        );
        assert_eq!(err.error_kind, "file_not_found");
        assert_eq!(err.status, "file_not_found");
        assert_eq!(err.root_alias, "memory");
        assert!(!err.available_roots.is_empty());
        assert!(err.available_roots.iter().any(|r| r.contains("world")));
        assert!(err.available_roots.iter().any(|r| r.contains("memory")));
        // allowed_roots must still be present (backward compat).
        assert_eq!(err.allowed_roots, err.available_roots);
        // suggested_paths should include known memory entries.
        assert!(err.suggested_paths.iter().any(|s| s == "memory/MEMORY.md"));
    }

    #[test]
    fn file_not_found_new_fields_tilde_memory() {
        let (_t, ctx) = make_ctx();
        let err = ToolError::file_not_found_with_recovery(
            &ctx,
            "~/.cozmio/memory/foo.md",
            &ctx.data_dir
                .join("memory")
                .join("foo.md")
                .display()
                .to_string(),
        );
        assert_eq!(err.root_alias, "memory");
        assert!(!err.available_roots.is_empty());
    }

    #[test]
    fn file_not_found_new_fields_world_alias() {
        let (_t, ctx) = make_ctx();
        let err = ToolError::file_not_found_with_recovery(
            &ctx,
            "world/nope.md",
            &ctx.data_dir
                .join("world")
                .join("nope.md")
                .display()
                .to_string(),
        );
        assert_eq!(err.root_alias, "world");
        assert!(err.suggested_paths.iter().any(|s| s == "world/current.md"));
    }

    #[test]
    fn file_not_found_unknown_alias_empty_root_alias() {
        let (_t, ctx) = make_ctx();
        let err = ToolError::file_not_found_with_recovery(
            &ctx,
            "unknown/file.txt",
            "/some/path/unknown/file.txt",
        );
        assert_eq!(err.root_alias, "");
        // No known entries for unknown alias.
        assert!(err.suggested_paths.is_empty());
    }

    #[test]
    fn file_not_found_error_has_no_semantic_fields() {
        let (_t, ctx) = make_ctx();
        let err = ToolError::file_not_found_with_recovery(
            &ctx,
            "world/nope.md",
            &ctx.data_dir
                .join("world")
                .join("nope.md")
                .display()
                .to_string(),
        );
        let json = serde_json::to_string(&err).unwrap();
        for forbidden in [
            "stuck",
            "task_stage",
            "user_intent",
            "importance",
            "urgency",
            "should",
            "please",
            "请",
        ] {
            assert!(
                !json.contains(forbidden),
                "error JSON must not contain semantic field '{}'",
                forbidden
            );
        }
    }

    #[test]
    fn map_tool_error_includes_new_fields() {
        let (_t, ctx) = make_ctx();
        let err = ToolError::file_not_found_with_recovery(
            &ctx,
            "memory/MISSING.md",
            &ctx.data_dir
                .join("memory")
                .join("MISSING.md")
                .display()
                .to_string(),
        );
        // Verify JSON serialization includes new fields.
        let json = serde_json::to_value(&err).unwrap();
        assert_eq!(json["root_alias"], "memory");
        assert_eq!(json["status"], "file_not_found");
        assert!(json["available_roots"].is_array());
        assert!(json["suggested_paths"].is_array());
        // Backward compat: allowed_roots still present.
        assert!(json["allowed_roots"].is_array());
        assert_eq!(json["allowed_roots"], json["available_roots"]);
    }

    #[test]
    fn tool_error_new_initializes_empty_new_fields() {
        let err = ToolError::new("test_kind", "test message");
        assert!(err.root_alias.is_empty());
        assert!(err.available_roots.is_empty());
        assert!(err.suggested_paths.is_empty());
        assert!(err.status.is_empty());
    }
}
