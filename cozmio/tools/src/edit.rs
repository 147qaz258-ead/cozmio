//! `edit` tool: exact string replacement for writable text files.

use once_cell::sync::Lazy;
use serde_json::Value;

use super::file_history::{create_snapshot, FileHistoryEntry};
use super::shared::display_path::display_path_for_tool;
use super::shared::path_validation::canonicalize_under_writable_roots;
use super::tool_def::required_str;
use super::tool_result_storage::ToolResultProvenance;
use super::write::content_hash;
use super::{ToolCapability, ToolContext, ToolDef, ToolError, ToolExecutionKind};

#[path = "edit/handler.rs"]
pub mod handler;
#[path = "edit/prompt.rs"]
pub mod prompt;

#[derive(Debug, Clone, serde::Serialize)]
pub struct EditResult {
    pub ok: bool,
    pub status: String,
    pub path: String,
    pub resolved_path: String,
    pub replacements: usize,
    pub matches: usize,
    pub old_hash: String,
    pub new_hash: String,
    pub bytes_before: usize,
    pub bytes_after: usize,
    #[serde(skip_serializing_if = "Option::is_none")]
    pub snapshot: Option<FileHistoryEntry>,
    #[serde(skip_serializing_if = "Option::is_none")]
    pub diff: Option<String>,
    pub provenance: ToolResultProvenance,
}

/// Model-facing subset of EditResult — only fields the model needs to see.
#[derive(Debug, Clone, serde::Serialize)]
pub struct EditResultForModel {
    pub ok: bool,
    pub status: String,
    pub path: String,
    pub replacements: usize,
    pub matches: usize,
}

impl From<EditResult> for EditResultForModel {
    fn from(r: EditResult) -> Self {
        Self {
            ok: r.ok,
            status: r.status,
            path: r.path,
            replacements: r.replacements,
            matches: r.matches,
        }
    }
}

pub fn tool_edit(
    ctx: &ToolContext,
    raw_path: &str,
    old_string: &str,
    new_string: &str,
    replace_all: bool,
) -> Result<EditResult, ToolError> {
    if old_string.is_empty() {
        return Err(ToolError::new(
            "invalid_argument",
            "old_string must not be empty",
        ));
    }

    let canonical = canonicalize_under_writable_roots(ctx, raw_path)?;
    let metadata = std::fs::metadata(&canonical).map_err(|e| {
        ToolError::new(
            "file_not_found",
            format!("metadata {}: {e}", canonical.display()),
        )
    })?;
    if metadata.is_dir() {
        return Err(ToolError::new(
            "is_a_directory",
            format!("{} is a directory", canonical.display()),
        ));
    }

    let content = std::fs::read_to_string(&canonical).map_err(|e| {
        let kind = match e.kind() {
            std::io::ErrorKind::NotFound => "file_not_found",
            std::io::ErrorKind::PermissionDenied => "permission_denied",
            _ => "read_failed",
        };
        ToolError::new(kind, format!("read {}: {e}", canonical.display()))
    })?;

    let matches = content.match_indices(old_string).count();
    let display_path = display_path_for_tool(ctx, &canonical);
    let base_provenance =
        ToolResultProvenance::new("edit", raw_path, "file").with_resolved_ref(&display_path);

    if matches == 0 {
        return Ok(EditResult {
            ok: false,
            status: "not_found".to_string(),
            path: raw_path.to_string(),
            resolved_path: canonical.display().to_string(),
            replacements: 0,
            matches: 0,
            old_hash: content_hash(content.as_bytes()),
            new_hash: content_hash(content.as_bytes()),
            bytes_before: content.len(),
            bytes_after: content.len(),
            snapshot: None,
            diff: None,
            provenance: base_provenance,
        });
    }

    if !replace_all && matches > 1 {
        return Ok(EditResult {
            ok: false,
            status: "multiple_found".to_string(),
            path: raw_path.to_string(),
            resolved_path: canonical.display().to_string(),
            replacements: 0,
            matches,
            old_hash: content_hash(content.as_bytes()),
            new_hash: content_hash(content.as_bytes()),
            bytes_before: content.len(),
            bytes_after: content.len(),
            snapshot: None,
            diff: None,
            provenance: base_provenance,
        });
    }

    let snapshot = create_snapshot(&ctx.data_dir, &canonical)?;
    let new_content = if replace_all {
        content.replace(old_string, new_string)
    } else {
        content.replacen(old_string, new_string, 1)
    };
    let replacements = if replace_all { matches } else { 1 };
    let old_hash = content_hash(content.as_bytes());
    let new_hash = content_hash(new_content.as_bytes());
    let diff = build_edit_diff(old_string, new_string, replacements);

    std::fs::write(&canonical, new_content.as_bytes()).map_err(|e| {
        ToolError::new(
            "write_failed",
            format!("write {}: {e}", canonical.display()),
        )
    })?;

    Ok(EditResult {
        ok: true,
        status: "ok".to_string(),
        path: raw_path.to_string(),
        resolved_path: canonical.display().to_string(),
        replacements,
        matches,
        old_hash,
        new_hash,
        bytes_before: content.len(),
        bytes_after: new_content.len(),
        snapshot: Some(snapshot),
        diff: Some(diff),
        provenance: base_provenance,
    })
}

fn build_edit_diff(old_string: &str, new_string: &str, replacements: usize) -> String {
    format!(
        "<edit-diff replacements=\"{}\">\n--- old\n+++ new\n-{}\n+{}\n</edit-diff>\n",
        replacements,
        clip_for_diff(old_string),
        clip_for_diff(new_string)
    )
}

fn clip_for_diff(input: &str) -> String {
    const MAX_CHARS: usize = 2000;
    let mut out = String::new();
    for (idx, ch) in input.chars().enumerate() {
        if idx >= MAX_CHARS {
            out.push_str("\n...<clipped>");
            break;
        }
        out.push(ch);
    }
    out
}

pub struct EditTool;

impl ToolDef for EditTool {
    fn name(&self) -> &'static str {
        prompt::NAME
    }

    fn description(&self) -> &'static str {
        prompt::DESCRIPTION
    }

    fn spec(&self) -> &'static Lazy<Value> {
        &prompt::SPEC
    }

    fn execution(&self) -> ToolExecutionKind {
        ToolExecutionKind::Http
    }

    fn capability(&self) -> ToolCapability {
        ToolCapability::Write
    }

    fn execute(&self, ctx: &ToolContext, args: &Value) -> Result<Value, ToolError> {
        let path = required_str(args, "path")?;
        let old_string = required_str(args, "old_string")?;
        let new_string = required_str(args, "new_string")?;
        let replace_all = args
            .get("replace_all")
            .and_then(|value| value.as_bool())
            .unwrap_or(false);
        let result = tool_edit(ctx, path, old_string, new_string, replace_all)?;
        let model_result: EditResultForModel = result.into();
        serde_json::to_value(model_result)
            .map_err(|e| ToolError::new("serialization_failed", e.to_string()))
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    fn setup() -> (tempfile::TempDir, ToolContext) {
        let tmp = tempfile::tempdir().unwrap();
        let data_dir = tmp.path().to_path_buf();
        std::fs::create_dir_all(data_dir.join("memory")).unwrap();
        std::fs::create_dir_all(data_dir.join("workspace")).unwrap();
        std::fs::create_dir_all(data_dir.join("state").join("world")).unwrap();
        let manifest = cozmio_memory::workspace_bootstrap::CapabilityManifest {
            roots: cozmio_memory::workspace_bootstrap::default_roots(&data_dir),
        };
        let ctx = ToolContext::with_manifest(data_dir, manifest);
        (tmp, ctx)
    }

    #[test]
    fn edit_single_replace() {
        let (_tmp, ctx) = setup();
        let path = ctx.data_dir.join("memory").join("note.md");
        std::fs::write(&path, "alpha\nbeta\n").unwrap();

        let result = tool_edit(&ctx, "memory/note.md", "beta", "gamma", false).unwrap();

        assert!(result.ok);
        assert_eq!(result.status, "ok");
        assert_eq!(result.replacements, 1);
        assert_eq!(std::fs::read_to_string(&path).unwrap(), "alpha\ngamma\n");
        let snapshot = result.snapshot.expect("snapshot");
        assert_eq!(
            std::fs::read_to_string(snapshot.snapshot_path).unwrap(),
            "alpha\nbeta\n"
        );
        assert_eq!(result.provenance.source_kind, "file");
    }

    #[test]
    fn edit_multiple_found() {
        let (_tmp, ctx) = setup();
        let path = ctx.data_dir.join("memory").join("note.md");
        std::fs::write(&path, "same\nsame\n").unwrap();

        let result = tool_edit(&ctx, "memory/note.md", "same", "other", false).unwrap();

        assert!(!result.ok);
        assert_eq!(result.status, "multiple_found");
        assert_eq!(result.matches, 2);
        assert_eq!(std::fs::read_to_string(&path).unwrap(), "same\nsame\n");
        assert!(result.snapshot.is_none());
    }

    #[test]
    fn edit_replace_all() {
        let (_tmp, ctx) = setup();
        let path = ctx.data_dir.join("memory").join("note.md");
        std::fs::write(&path, "same\nsame\n").unwrap();

        let result = tool_edit(&ctx, "memory/note.md", "same", "other", true).unwrap();

        assert!(result.ok);
        assert_eq!(result.replacements, 2);
        assert_eq!(std::fs::read_to_string(&path).unwrap(), "other\nother\n");
    }

    #[test]
    fn edit_not_found_does_not_snapshot_or_write() {
        let (_tmp, ctx) = setup();
        let path = ctx.data_dir.join("memory").join("note.md");
        std::fs::write(&path, "alpha\n").unwrap();

        let result = tool_edit(&ctx, "memory/note.md", "missing", "other", false).unwrap();

        assert!(!result.ok);
        assert_eq!(result.status, "not_found");
        assert_eq!(std::fs::read_to_string(&path).unwrap(), "alpha\n");
        assert!(result.snapshot.is_none());
    }

    #[test]
    fn edit_rejects_world_write() {
        let (_tmp, ctx) = setup();
        let path = ctx.data_dir.join("state").join("world").join("current.md");
        std::fs::write(&path, "alpha\n").unwrap();

        let err = tool_edit(&ctx, "world/current.md", "alpha", "beta", false).unwrap_err();

        assert_eq!(err.error_kind, "missing_capability");
    }

    #[test]
    fn edit_rejects_empty_old_string() {
        let (_tmp, ctx) = setup();
        let err = tool_edit(&ctx, "memory/note.md", "", "beta", false).unwrap_err();

        assert_eq!(err.error_kind, "invalid_argument");
    }
}
