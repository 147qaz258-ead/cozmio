//! Generic model tool surface.
//!
//! This module is the shared registry and in-process dispatch surface for
//! read/grep/glob/write/edit/bash/web_fetch/agent. The HTTP query API remains
//! a transport layer.

use std::path::PathBuf;

use serde::Serialize;

pub mod agent;
pub mod ask_user;
pub mod bash;
pub mod brief;
pub mod edit;
pub mod enter_plan_mode;
pub mod enter_worktree;
pub mod exit_plan_mode;
pub mod exit_worktree;
pub mod file_history;
pub mod get_screenshot;
pub mod glob;
pub mod grep;
pub mod lsp;
pub mod memory_search;
pub mod mcp;
pub mod middleware;
pub mod path_validation;
pub mod permission;
pub mod read;
pub mod registry;
pub mod send_message;
pub mod shared;
pub mod shell;
pub mod skill;
pub mod sleep;
pub mod synthetic_output;
pub mod task_create;
pub mod task_get;
pub mod task_list;
pub mod task_stop;
pub mod task_update;
pub mod team_create;
pub mod team_delete;
pub mod tool_def;
pub mod tool_result_storage;
pub mod tool_search;
pub mod web_fetch;
pub mod web_search;
pub mod write;

pub use tool_def::{BuiltTool, ToolCapability, ToolDef, ToolExecutionKind};

#[derive(Debug, Clone)]
pub struct ToolContext {
    pub data_dir: PathBuf,
    pub manifest: Option<cozmio_memory::CapabilityManifest>,
}

impl ToolContext {
    fn tool_results_root(&self) -> PathBuf {
        self.data_dir.join("tool_results")
    }

    pub fn new(data_dir: PathBuf) -> Self {
        Self {
            data_dir,
            manifest: None,
        }
    }

    pub fn with_manifest(
        data_dir: PathBuf,
        manifest: cozmio_memory::CapabilityManifest,
    ) -> Self {
        Self {
            data_dir,
            manifest: Some(manifest),
        }
    }

    pub fn from_data_dir(data_dir: PathBuf) -> Self {
        let app_paths = cozmio_context::paths::AppPaths::new(&data_dir);
        let roots_json = app_paths.config.roots_path;
        let legacy_roots_json = data_dir.join("capabilities").join("roots.json");
        // Prefer config/roots.json; fall back to legacy capabilities/roots.json
        let path = if roots_json.exists() {
            &roots_json
        } else if legacy_roots_json.exists() {
            &legacy_roots_json
        } else {
            // Neither exists — return without manifest
            return Self {
                data_dir,
                manifest: None,
            };
        };
        match cozmio_memory::workspace_bootstrap::load_capability_manifest(
            path,
        ) {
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

    pub fn readable_roots(&self) -> Vec<PathBuf> {
        if let Some(m) = &self.manifest {
            let mut roots: Vec<PathBuf> = m
                .roots
                .iter()
                .filter(|r| r.read)
                .map(|r| PathBuf::from(&r.path))
                .collect();
            roots.push(self.tool_results_root());
            roots
        } else {
            vec![
                self.data_dir.join("state").join("world"),
                self.data_dir.join("memory"),
                self.tool_results_root(),
            ]
        }
    }

    pub fn writable_roots(&self) -> Vec<PathBuf> {
        if let Some(m) = &self.manifest {
            m.roots
                .iter()
                .filter(|r| r.write)
                .map(|r| PathBuf::from(&r.path))
                .collect()
        } else {
            vec![self.data_dir.join("memory")]
        }
    }

    pub fn alias_paths(&self) -> Vec<(String, PathBuf)> {
        if let Some(m) = &self.manifest {
            let mut aliases: Vec<(String, PathBuf)> = m
                .roots
                .iter()
                .map(|r| (r.alias.clone(), PathBuf::from(&r.path)))
                .collect();
            aliases.push(("tool_results".to_string(), self.tool_results_root()));
            aliases
        } else {
            vec![
                ("world".to_string(), self.data_dir.join("state").join("world")),
                ("memory".to_string(), self.data_dir.join("memory")),
                ("tool_results".to_string(), self.tool_results_root()),
            ]
        }
    }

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
            match (alias, cap) {
                ("world", "read")
                | ("memory", "read")
                | ("memory", "write")
                | ("tool_results", "read") => true,
                _ => false,
            }
        }
    }

    pub fn allowed_roots(&self) -> Vec<PathBuf> {
        self.readable_roots()
    }
}

#[derive(Debug, Clone, PartialEq, Serialize)]
pub struct ToolError {
    pub error_kind: String,
    pub message: String,
    #[serde(skip_serializing_if = "String::is_empty")]
    pub requested_path: String,
    #[serde(skip_serializing_if = "String::is_empty")]
    pub resolved_path: String,
    #[serde(skip_serializing_if = "String::is_empty")]
    pub cwd_or_runtime_root: String,
    #[serde(skip_serializing_if = "String::is_empty")]
    pub status: String,
    #[serde(skip_serializing_if = "String::is_empty")]
    pub suggestion: String,
}

impl ToolError {
    pub fn new(kind: &str, message: impl Into<String>) -> Self {
        let kind_owned = kind.to_string();
        let suggestion = Self::suggestion_for_kind(&kind_owned);
        Self {
            error_kind: kind_owned,
            message: message.into(),
            requested_path: String::new(),
            resolved_path: String::new(),
            cwd_or_runtime_root: String::new(),
            status: String::new(),
            suggestion,
        }
    }

    pub fn file_not_found_with_recovery(
        ctx: &ToolContext,
        requested: &str,
        resolved: &str,
    ) -> Self {
        Self {
            error_kind: "not_found".to_string(),
            message: format!("{}: {}", requested, resolved),
            requested_path: requested.to_string(),
            resolved_path: resolved.to_string(),
            cwd_or_runtime_root: ctx.data_dir.display().to_string(),
            status: "not_found".to_string(),
            suggestion: Self::suggestion_for_kind("not_found"),
        }
    }

    /// Generate a recovery suggestion based on the error kind.
    /// Returns an empty string for kinds where no suggestion is useful.
    pub(crate) fn suggestion_for_kind(kind: &str) -> String {
        match kind {
            "not_found" | "file_not_found" => {
                "Check the path or use glob to find the file".to_string()
            }
            "path_out_of_allowed_roots" | "missing_capability" => {
                "Use a path within the allowed roots".to_string()
            }
            "permission_denied" => "Check file permissions".to_string(),
            _ => String::new(),
        }
    }
}

#[derive(Serialize)]
pub(crate) struct WorldToolResponse {
    pub output: String,
}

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

#[cfg(test)]
mod tests {
    use super::*;

    fn manifest_for(
        data_dir: &std::path::Path,
    ) -> cozmio_memory::CapabilityManifest {
        cozmio_memory::CapabilityManifest {
            roots: cozmio_memory::workspace_bootstrap::default_roots(data_dir),
        }
    }

    #[test]
    fn default_context_exposes_tool_results_as_read_only_root() {
        let tmp = tempfile::tempdir().unwrap();
        let ctx = ToolContext::new(tmp.path().to_path_buf());

        assert!(ctx.root_has_capability("tool_results", "read"));
        assert!(!ctx.root_has_capability("tool_results", "write"));
        assert!(ctx
            .alias_paths()
            .iter()
            .any(|(alias, _)| alias == "tool_results"));
        assert!(ctx
            .readable_roots()
            .iter()
            .any(|path| path.ends_with("tool_results")));
        assert!(!ctx
            .writable_roots()
            .iter()
            .any(|path| path.ends_with("tool_results")));
    }

    #[test]
    fn manifest_context_adds_tool_results_alias_without_mutating_manifest() {
        let tmp = tempfile::tempdir().unwrap();
        let data_dir = tmp.path().to_path_buf();
        let manifest = manifest_for(&data_dir);
        let ctx = ToolContext::with_manifest(data_dir, manifest.clone());

        assert_eq!(manifest.roots.len(), 4);
        assert!(ctx
            .alias_paths()
            .iter()
            .any(|(alias, _)| alias == "tool_results"));
        assert!(ctx
            .readable_roots()
            .iter()
            .any(|path| path.ends_with("tool_results")));
        assert!(!ctx
            .writable_roots()
            .iter()
            .any(|path| path.ends_with("tool_results")));
    }
}
