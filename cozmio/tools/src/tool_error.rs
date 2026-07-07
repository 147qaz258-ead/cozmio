//! Tool error types and HTTP response mapping.

use serde::Serialize;
use std::fmt;
use std::path::{Path, PathBuf};

use crate::shared::display_path::display_path_for_tool;

use super::tool_context::ToolContext;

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
    #[serde(skip_serializing_if = "Vec::is_empty")]
    pub available_roots: Vec<String>,
    #[serde(skip_serializing_if = "Vec::is_empty")]
    pub accepted_path_forms: Vec<String>,
    #[serde(skip_serializing_if = "Vec::is_empty")]
    pub available_matches: Vec<String>,
}

impl fmt::Display for ToolError {
    fn fmt(&self, f: &mut fmt::Formatter<'_>) -> fmt::Result {
        if self.message.is_empty() {
            write!(f, "{}", self.error_kind)
        } else {
            write!(f, "{}: {}", self.error_kind, self.message)
        }
    }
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
            available_roots: Vec::new(),
            accepted_path_forms: Vec::new(),
            available_matches: Vec::new(),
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
            available_roots: available_roots(ctx),
            accepted_path_forms: accepted_path_forms(ctx),
            available_matches: available_path_matches(ctx, requested),
        }
    }

    /// Generate a recovery suggestion based on the error kind.
    /// Returns an empty string for kinds where no suggestion is useful.
    pub fn suggestion_for_kind(kind: &str) -> String {
        match kind {
            "not_found" | "file_not_found" => {
                "Check the path or use glob to find the file".to_string()
            }
            "path_out_of_allowed_roots" | "missing_capability" => {
                "Use a path within the allowed roots".to_string()
            }
            "permission_denied" | "security_denied" => {
                "Check file permissions or command safety".to_string()
            }
            _ => String::new(),
        }
    }
}

fn available_roots(ctx: &ToolContext) -> Vec<String> {
    ctx.alias_paths()
        .into_iter()
        .map(|(alias, _)| {
            let read = ctx.root_has_capability(&alias, "read");
            let write = ctx.root_has_capability(&alias, "write");
            let cap = match (read, write) {
                (true, true) => "read/write",
                (true, false) => "read-only",
                (false, true) => "write-only",
                (false, false) => "none",
            };
            format!("{alias}/ ({cap})")
        })
        .collect()
}

fn accepted_path_forms(ctx: &ToolContext) -> Vec<String> {
    ctx.alias_paths()
        .into_iter()
        .flat_map(|(alias, _)| [format!("{alias}/..."), format!("~/.cozmio/{alias}/...")])
        .collect()
}

fn available_path_matches(ctx: &ToolContext, requested: &str) -> Vec<String> {
    let normalized = requested.replace('\\', "/");
    let requested_rel = Path::new(&normalized);
    let Some(file_name) = requested_rel.file_name().and_then(|name| name.to_str()) else {
        return Vec::new();
    };

    let mut matches = Vec::new();
    for (alias, root) in ctx.alias_paths() {
        if !ctx.root_has_capability(&alias, "read") {
            continue;
        }
        let candidates: Vec<PathBuf> = if normalized.contains('/') {
            vec![root.join(&normalized), root.join(file_name)]
        } else {
            vec![root.join(file_name)]
        };
        for candidate in candidates {
            if candidate.exists() {
                let display = candidate
                    .canonicalize()
                    .ok()
                    .map(|path| display_path_for_tool(ctx, &path))
                    .unwrap_or_else(|| format!("{alias}/{file_name}"));
                if !matches.contains(&display) {
                    matches.push(display);
                }
            }
            if matches.len() >= 10 {
                return matches;
            }
        }
    }
    matches
}

#[derive(Serialize)]
pub struct WorldToolResponse {
    pub output: String,
}

pub fn map_tool_error(err: ToolError) -> axum::response::Response {
    use axum::http::StatusCode;
    use axum::response::IntoResponse;
    use axum::Json;

    let status = match err.error_kind.as_str() {
        "path_out_of_allowed_roots" | "missing_capability" => StatusCode::FORBIDDEN,
        "not_found" | "file_not_found" => StatusCode::NOT_FOUND,
        "is_a_directory" | "invalid_argument" | "invalid_pattern" | "hash_mismatch"
        | "invalid_range" => StatusCode::BAD_REQUEST,
        "permission_denied" | "security_denied" | "write_failed" => StatusCode::FORBIDDEN,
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
    if !err.available_roots.is_empty() {
        body["available_roots"] = serde_json::json!(err.available_roots);
    }
    if !err.accepted_path_forms.is_empty() {
        body["accepted_path_forms"] = serde_json::json!(err.accepted_path_forms);
    }
    if !err.available_matches.is_empty() {
        body["available_matches"] = serde_json::json!(err.available_matches);
    }

    (status, Json(body)).into_response()
}
