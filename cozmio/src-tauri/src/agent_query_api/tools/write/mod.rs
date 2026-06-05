//! `write` tool: generic file writer with append/replace/patch modes.
//!
//! All writes go through capability root validation (write=true).
//! Replace and patch modes require `expected_hash` to prevent
//! lost-update conflicts.
//!
//! Audit trail: every successful write produces a JSON audit record
//! under `memory/write_audit/YYYY-MM-DD/<id>.json`.

pub mod handler;
pub mod prompt;

use std::path::{Path, PathBuf};

use sha2::Digest;

use super::shared::path_validation::{
    canonicalize_under_writable_roots, expand_tilde_to_data_dir,
};
use super::{ToolContext, ToolError};

/// Content hash algorithm: SHA-256, hex-encoded.
/// Used consistently across read (RP-4) and write.
pub fn content_hash(content: &[u8]) -> String {
    let mut hasher = sha2::Sha256::new();
    hasher.update(content);
    format!("{:x}", hasher.finalize())
}

/// Compute hash of file content on disk.
pub fn file_hash(path: &Path) -> Result<String, ToolError> {
    let content = std::fs::read(path).map_err(|e| {
        ToolError::new("read_failed", format!("read {}: {}", path.display(), e))
    })?;
    Ok(content_hash(&content))
}

/// Result of a successful write operation.
#[derive(Debug, Clone, serde::Serialize)]
pub struct WriteResult {
    pub ok: bool,
    pub path: String,
    pub resolved_path: String,
    pub mode: String,
    pub old_hash: String,
    pub new_hash: String,
    pub bytes_before: usize,
    pub bytes_after: usize,
    pub audit_path: String,
}

/// Append content to a file. Creates the file and parent dirs if missing.
/// Adds content exactly as provided — no silent newline insertion.
pub fn tool_append(ctx: &ToolContext, raw_path: &str, content: &str) -> Result<WriteResult, ToolError> {
    let expanded = expand_tilde_to_data_dir(ctx, raw_path);

    // Create parent dirs if needed
    if let Some(parent) = expanded.parent() {
        if !parent.exists() {
            std::fs::create_dir_all(parent).map_err(|e| {
                ToolError::new("write_failed", format!("create parent {}: {}", parent.display(), e))
            })?;
        }
    }

    // For append, we need to check the parent is under writable roots
    // (the file itself may not exist yet)
    let parent = expanded.parent().unwrap_or(&expanded);
    let canonical_parent = if parent.exists() {
        parent.canonicalize().map_err(|e| {
            ToolError::new("read_failed", format!("canonicalize parent {}: {}", parent.display(), e))
        })?
    } else {
        // Create and then canonicalize
        std::fs::create_dir_all(parent).map_err(|e| {
            ToolError::new("write_failed", format!("create parent {}: {}", parent.display(), e))
        })?;
        parent.canonicalize().map_err(|e| {
            ToolError::new("read_failed", format!("canonicalize parent {}: {}", parent.display(), e))
        })?
    };
    super::shared::path_validation::ensure_under_writable_roots(ctx, &canonical_parent)?;

    let resolved_path = canonical_parent.join(
        expanded.file_name().unwrap_or_else(|| std::ffi::OsStr::new(""))
    );

    let old_hash = if resolved_path.exists() {
        file_hash(&resolved_path)?
    } else {
        String::new()
    };
    let bytes_before = if resolved_path.exists() {
        std::fs::metadata(&resolved_path).map(|m| m.len() as usize).unwrap_or(0)
    } else {
        0
    };

    // Append content
    use std::io::Write;
    let mut file = std::fs::OpenOptions::new()
        .create(true)
        .append(true)
        .open(&resolved_path)
        .map_err(|e| {
            ToolError::new("write_failed", format!("open for append {}: {}", resolved_path.display(), e))
        })?;
    file.write_all(content.as_bytes()).map_err(|e| {
        ToolError::new("write_failed", format!("write {}: {}", resolved_path.display(), e))
    })?;

    let new_hash = file_hash(&resolved_path)?;
    let bytes_after = std::fs::metadata(&resolved_path).map(|m| m.len() as usize).unwrap_or(0);

    let audit_path = write_audit(ctx, &resolved_path, "append", &old_hash, &new_hash, bytes_before, bytes_after, content.len())?;

    Ok(WriteResult {
        ok: true,
        path: raw_path.to_string(),
        resolved_path: resolved_path.display().to_string(),
        mode: "append".to_string(),
        old_hash,
        new_hash,
        bytes_before,
        bytes_after,
        audit_path,
    })
}

/// Replace entire file content. Requires expected_hash to match current content.
/// If file doesn't exist and expected_hash is empty string, creates the file.
/// Writes atomically via temp file + rename.
pub fn tool_replace(
    ctx: &ToolContext,
    raw_path: &str,
    content: &str,
    expected_hash: &str,
) -> Result<WriteResult, ToolError> {
    let canonical = if expected_hash.is_empty() {
        // File may not exist yet — use parent-aware canonicalization
        let expanded = expand_tilde_to_data_dir(ctx, raw_path);
        let parent = expanded.parent().unwrap_or(&expanded);
        let canonical_parent = if parent.exists() {
            parent.canonicalize().map_err(|e| {
                ToolError::new("read_failed", format!("canonicalize parent {}: {}", parent.display(), e))
            })?
        } else {
            std::fs::create_dir_all(parent).map_err(|e| {
                ToolError::new("write_failed", format!("create parent {}: {}", parent.display(), e))
            })?;
            parent.canonicalize().map_err(|e| {
                ToolError::new("read_failed", format!("canonicalize parent {}: {}", parent.display(), e))
            })?
        };
        super::shared::path_validation::ensure_under_writable_roots(ctx, &canonical_parent)?;
        canonical_parent.join(expanded.file_name().unwrap_or_else(|| std::ffi::OsStr::new("")))
    } else {
        canonicalize_under_writable_roots(ctx, raw_path)?
    };

    let old_hash = if canonical.exists() {
        file_hash(&canonical)?
    } else {
        String::new()
    };

    // Hash check
    if old_hash != expected_hash {
        return Err(ToolError {
            error_kind: "hash_mismatch".to_string(),
            message: format!(
                "expected hash '{}' but file has '{}'",
                expected_hash, old_hash
            ),
            requested_path: raw_path.to_string(),
            resolved_path: canonical.display().to_string(),
            allowed_roots: Vec::new(),
            accepted_path_forms: Vec::new(),
            root_alias: String::new(),
            available_roots: Vec::new(),
            suggested_paths: Vec::new(),
            status: String::new(),
        });
    }

    let bytes_before = if canonical.exists() {
        std::fs::metadata(&canonical).map(|m| m.len() as usize).unwrap_or(0)
    } else {
        0
    };

    // Atomic write: tmp + rename
    let tmp = canonical.with_extension("tmp_write");
    std::fs::write(&tmp, content.as_bytes()).map_err(|e| {
        ToolError::new("write_failed", format!("write tmp {}: {}", tmp.display(), e))
    })?;
    std::fs::rename(&tmp, &canonical).map_err(|e| {
        ToolError::new("write_failed", format!("rename {} -> {}: {}", tmp.display(), canonical.display(), e))
    })?;

    let new_hash = content_hash(content.as_bytes());
    let bytes_after = content.len();

    let audit_path = write_audit(ctx, &canonical, "replace", &old_hash, &new_hash, bytes_before, bytes_after, content.len())?;

    Ok(WriteResult {
        ok: true,
        path: raw_path.to_string(),
        resolved_path: canonical.display().to_string(),
        mode: "replace".to_string(),
        old_hash,
        new_hash,
        bytes_before,
        bytes_after,
        audit_path,
    })
}

/// Patch a line range in a file. Requires expected_hash.
/// Lines are 1-indexed. Replaces inclusive line range [start_line, end_line].
/// Writes atomically via temp file + rename.
pub fn tool_patch(
    ctx: &ToolContext,
    raw_path: &str,
    expected_hash: &str,
    start_line: usize,
    end_line: usize,
    replacement: &str,
) -> Result<WriteResult, ToolError> {
    let canonical = canonicalize_under_writable_roots(ctx, raw_path)?;

    // Read current content
    let current_content = std::fs::read_to_string(&canonical).map_err(|e| {
        ToolError::new("read_failed", format!("read {}: {}", canonical.display(), e))
    })?;

    // Hash check
    let old_hash = content_hash(current_content.as_bytes());
    if old_hash != expected_hash {
        return Err(ToolError {
            error_kind: "hash_mismatch".to_string(),
            message: format!(
                "expected hash '{}' but file has '{}'",
                expected_hash, old_hash
            ),
            requested_path: raw_path.to_string(),
            resolved_path: canonical.display().to_string(),
            allowed_roots: Vec::new(),
            accepted_path_forms: Vec::new(),
            root_alias: String::new(),
            available_roots: Vec::new(),
            suggested_paths: Vec::new(),
            status: String::new(),
        });
    }

    // Validate line range
    let lines: Vec<&str> = current_content.lines().collect();
    let total_lines = lines.len();
    if start_line == 0 || end_line == 0 {
        return Err(ToolError::new(
            "invalid_range",
            "line numbers are 1-indexed, cannot be 0",
        ));
    }
    if start_line > total_lines || end_line > total_lines || start_line > end_line {
        return Err(ToolError::new(
            "invalid_range",
            format!(
                "line range [{}, {}] invalid for file with {} lines",
                start_line, end_line, total_lines
            ),
        ));
    }

    // Build new content: lines before start + replacement + lines after end
    let mut new_content = String::new();
    for (i, line) in lines.iter().enumerate() {
        let line_num = i + 1;
        if line_num < start_line {
            new_content.push_str(line);
            new_content.push('\n');
        } else if line_num == end_line {
            // Insert replacement after skipping the range
            new_content.push_str(replacement);
            if !replacement.ends_with('\n') {
                new_content.push('\n');
            }
        } else if line_num > end_line {
            new_content.push_str(line);
            new_content.push('\n');
        }
        // Lines in [start_line, end_line) are skipped (replaced by replacement)
    }

    let bytes_before = current_content.len();

    // Atomic write
    let tmp = canonical.with_extension("tmp_write");
    std::fs::write(&tmp, new_content.as_bytes()).map_err(|e| {
        ToolError::new("write_failed", format!("write tmp {}: {}", tmp.display(), e))
    })?;
    std::fs::rename(&tmp, &canonical).map_err(|e| {
        ToolError::new("write_failed", format!("rename {} -> {}: {}", tmp.display(), canonical.display(), e))
    })?;

    let new_hash = content_hash(new_content.as_bytes());
    let bytes_after = new_content.len();

    let audit_path = write_audit(ctx, &canonical, "patch", &old_hash, &new_hash, bytes_before, bytes_after, replacement.len())?;

    Ok(WriteResult {
        ok: true,
        path: raw_path.to_string(),
        resolved_path: canonical.display().to_string(),
        mode: "patch".to_string(),
        old_hash,
        new_hash,
        bytes_before,
        bytes_after,
        audit_path,
    })
}

/// Write an audit record for a write operation.
fn write_audit(
    ctx: &ToolContext,
    resolved_path: &Path,
    mode: &str,
    old_hash: &str,
    new_hash: &str,
    bytes_before: usize,
    bytes_after: usize,
    content_chars: usize,
) -> Result<String, ToolError> {
    let now = chrono::Utc::now();
    let date_dir = now.format("%Y-%m-%d").to_string();
    let run_id = format!(
        "{}_{:016x}",
        now.format("%Y%m%dT%H%M%S"),
        now.timestamp_nanos_opt().unwrap_or(0) as u64
    );

    let audit_dir = ctx.data_dir.join("memory").join("write_audit").join(&date_dir);
    std::fs::create_dir_all(&audit_dir).map_err(|e| {
        ToolError::new("write_failed", format!("create audit dir: {}", e))
    })?;

    let audit_path = audit_dir.join(format!("{}.json", run_id));
    let diff_path = audit_dir.join(format!("{}.diff.md", run_id));

    let audit = serde_json::json!({
        "timestamp": now.to_rfc3339(),
        "path": resolved_path.file_name().map(|f| f.to_string_lossy().to_string()).unwrap_or_default(),
        "resolved_path": resolved_path.display().to_string(),
        "mode": mode,
        "old_hash": old_hash,
        "new_hash": new_hash,
        "bytes_before": bytes_before,
        "bytes_after": bytes_after,
        "content_chars": content_chars,
    });

    let json = serde_json::to_string_pretty(&audit).map_err(|e| {
        ToolError::new("write_failed", format!("serialize audit: {}", e))
    })?;
    std::fs::write(&audit_path, json).map_err(|e| {
        ToolError::new("write_failed", format!("write audit: {}", e))
    })?;

    // Write a simple diff placeholder
    let diff_content = format!(
        "# Write Audit\n\n- Path: {}\n- Mode: {}\n- Old hash: `{}`\n- New hash: `{}`\n- Bytes: {} → {}\n",
        resolved_path.display(), mode, old_hash, new_hash, bytes_before, bytes_after
    );
    let _ = std::fs::write(&diff_path, diff_content);

    Ok(audit_path.display().to_string())
}

#[cfg(test)]
mod tests {
    use super::*;

    fn setup() -> (tempfile::TempDir, ToolContext) {
        let tmp = tempfile::tempdir().unwrap();
        let data_dir = tmp.path().to_path_buf();
        std::fs::create_dir_all(data_dir.join("memory")).unwrap();
        std::fs::create_dir_all(data_dir.join("workspace")).unwrap();
        std::fs::create_dir_all(data_dir.join("world")).unwrap();
        let manifest = crate::memory_runtime::workspace_bootstrap::CapabilityManifest {
            roots: crate::memory_runtime::workspace_bootstrap::default_roots(&data_dir),
        };
        let ctx = ToolContext::with_manifest(data_dir, manifest);
        (tmp, ctx)
    }

    #[test]
    fn append_creates_file_and_appends() {
        let (_t, ctx) = setup();
        let result = tool_append(&ctx, "memory/user.md", "hello\n").unwrap();
        assert!(result.ok);
        assert_eq!(result.mode, "append");
        assert!(result.resolved_path.contains("user.md"));

        let content = std::fs::read_to_string(&result.resolved_path).unwrap();
        assert_eq!(content, "hello\n");

        // Second append
        tool_append(&ctx, "memory/user.md", "world\n").unwrap();
        let content = std::fs::read_to_string(&result.resolved_path).unwrap();
        assert_eq!(content, "hello\nworld\n");
    }

    #[test]
    fn append_creates_parent_dirs() {
        let (_t, ctx) = setup();
        let result = tool_append(&ctx, "memory/deep/nested/file.md", "content").unwrap();
        assert!(result.ok);
        assert!(std::path::Path::new(&result.resolved_path).exists());
    }

    #[test]
    fn replace_requires_matching_hash() {
        let (_t, ctx) = setup();
        // Create a file
        tool_append(&ctx, "memory/test.md", "initial").unwrap();

        // Wrong hash should fail
        let result = tool_replace(&ctx, "memory/test.md", "new content", "wrong_hash");
        assert!(result.is_err());
        assert_eq!(result.unwrap_err().error_kind, "hash_mismatch");

        // File should be unchanged
        let content = std::fs::read_to_string(ctx.data_dir.join("memory").join("test.md")).unwrap();
        assert_eq!(content, "initial");
    }

    #[test]
    fn replace_with_correct_hash_succeeds() {
        let (_t, ctx) = setup();
        let r = tool_append(&ctx, "memory/test.md", "initial").unwrap();

        let result = tool_replace(&ctx, "memory/test.md", "replaced", &r.new_hash).unwrap();
        assert!(result.ok);
        assert_eq!(result.mode, "replace");

        let content = std::fs::read_to_string(&result.resolved_path).unwrap();
        assert_eq!(content, "replaced");
    }

    #[test]
    fn replace_empty_hash_creates_new_file() {
        let (_t, ctx) = setup();
        let result = tool_replace(&ctx, "memory/new.md", "brand new", "").unwrap();
        assert!(result.ok);
        assert_eq!(result.old_hash, "");
        let content = std::fs::read_to_string(&result.resolved_path).unwrap();
        assert_eq!(content, "brand new");
    }

    #[test]
    fn patch_requires_matching_hash() {
        let (_t, ctx) = setup();
        tool_append(&ctx, "memory/test.md", "line1\nline2\nline3\n").unwrap();

        let result = tool_patch(&ctx, "memory/test.md", "wrong", 2, 2, "replaced");
        assert!(result.is_err());
        assert_eq!(result.unwrap_err().error_kind, "hash_mismatch");
    }

    #[test]
    fn patch_replaces_line_range() {
        let (_t, ctx) = setup();
        let r = tool_append(&ctx, "memory/test.md", "line1\nline2\nline3\n").unwrap();

        let result = tool_patch(&ctx, "memory/test.md", &r.new_hash, 2, 2, "replaced_line2").unwrap();
        assert!(result.ok);

        let content = std::fs::read_to_string(&result.resolved_path).unwrap();
        assert!(content.contains("line1"));
        assert!(content.contains("replaced_line2"));
        assert!(content.contains("line3"));
        assert!(!content.contains("line2\n")); // old line2 gone
    }

    #[test]
    fn patch_rejects_invalid_range() {
        let (_t, ctx) = setup();
        let r = tool_append(&ctx, "memory/test.md", "line1\nline2\n").unwrap();

        // start_line > total_lines
        let result = tool_patch(&ctx, "memory/test.md", &r.new_hash, 5, 5, "x");
        assert!(result.is_err());
        assert_eq!(result.unwrap_err().error_kind, "invalid_range");

        // start_line = 0
        let result = tool_patch(&ctx, "memory/test.md", &r.new_hash, 0, 1, "x");
        assert!(result.is_err());
        assert_eq!(result.unwrap_err().error_kind, "invalid_range");
    }

    #[test]
    fn write_to_world_rejected() {
        let (_t, ctx) = setup();
        let result = tool_append(&ctx, "world/current.md", "hack");
        assert!(result.is_err());
        assert_eq!(result.unwrap_err().error_kind, "missing_capability");
    }

    #[test]
    fn write_to_workspace_accepted() {
        let (_t, ctx) = setup();
        let result = tool_append(&ctx, "workspace/scratch.md", "notes").unwrap();
        assert!(result.ok);
    }

    #[test]
    fn write_audit_created() {
        let (_t, ctx) = setup();
        let result = tool_append(&ctx, "memory/test.md", "content").unwrap();
        assert!(!result.audit_path.is_empty());
        assert!(std::path::Path::new(&result.audit_path).exists());

        let audit: serde_json::Value = serde_json::from_str(
            &std::fs::read_to_string(&result.audit_path).unwrap()
        ).unwrap();
        assert_eq!(audit["mode"], "append");
        assert!(audit["timestamp"].is_string());
    }

    #[test]
    fn content_hash_is_deterministic() {
        let h1 = content_hash(b"hello world");
        let h2 = content_hash(b"hello world");
        assert_eq!(h1, h2);
        assert!(!h1.is_empty());
    }

    #[test]
    fn content_hash_differs_for_different_content() {
        let h1 = content_hash(b"hello");
        let h2 = content_hash(b"world");
        assert_ne!(h1, h2);
    }
}
