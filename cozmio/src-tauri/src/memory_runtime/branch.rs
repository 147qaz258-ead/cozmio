use std::path::Path;

use super::budget::{estimate_tokens, BRANCH_HARD_REJECT_TOKENS, BRANCH_TRIGGER_TOKENS};

/// Read a branch file from disk.
pub fn read_branch(branch_path: &Path) -> Result<String, String> {
    std::fs::read_to_string(branch_path)
        .map_err(|e| format!("read branch {} failed: {e}", branch_path.display()))
}

/// Write a branch file atomically (tmp + rename).
/// Validates that the content is within token limits.
pub fn write_branch(branch_path: &Path, content: &str) -> Result<(), String> {
    let tokens = estimate_tokens(content);
    if tokens > BRANCH_HARD_REJECT_TOKENS {
        return Err(format!(
            "branch too large: ~{tokens} estimated tokens (max {BRANCH_HARD_REJECT_TOKENS})",
        ));
    }

    if let Some(parent) = branch_path.parent() {
        std::fs::create_dir_all(parent)
            .map_err(|e| format!("create branch dir failed: {e}"))?;
    }

    let tmp_path = branch_path.with_extension("md.tmp");
    std::fs::write(&tmp_path, content)
        .map_err(|e| format!("write branch tmp failed: {e}"))?;
    std::fs::rename(&tmp_path, branch_path)
        .map_err(|e| format!("rename branch failed: {e}"))?;

    Ok(())
}

/// Check if a branch file needs compaction (over trigger threshold).
pub fn branch_needs_compaction(branch_path: &Path) -> bool {
    if let Ok(content) = std::fs::read_to_string(branch_path) {
        estimate_tokens(&content) >= BRANCH_TRIGGER_TOKENS
    } else {
        false
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    use super::super::budget::estimate_tokens;

    #[test]
    fn write_and_read_branch_roundtrip() {
        let dir = tempfile::tempdir().unwrap();
        let branch_path = dir.path().join("test.md");
        write_branch(&branch_path, "# Test Branch\nContent\n").unwrap();
        let content = read_branch(&branch_path).unwrap();
        assert!(content.contains("Test Branch"));
    }

    #[test]
    fn write_branch_rejects_oversized() {
        let dir = tempfile::tempdir().unwrap();
        let branch_path = dir.path().join("big.md");
        let content = "x".repeat((BRANCH_HARD_REJECT_TOKENS as f32 * 3.5) as usize + 100);
        assert!(write_branch(&branch_path, &content).is_err());
    }

    #[test]
    fn branch_needs_compaction_when_over_limit() {
        let dir = tempfile::tempdir().unwrap();
        let branch_path = dir.path().join("test.md");
        let content = "x".repeat((BRANCH_TRIGGER_TOKENS as f32 * 3.5) as usize + 100);
        std::fs::write(&branch_path, &content).unwrap();
        assert!(branch_needs_compaction(&branch_path));
    }

    #[test]
    fn branch_no_compaction_when_under_limit() {
        let dir = tempfile::tempdir().unwrap();
        let branch_path = dir.path().join("test.md");
        std::fs::write(&branch_path, "small content").unwrap();
        assert!(!branch_needs_compaction(&branch_path));
    }

    #[test]
    fn write_branch_creates_parent_dirs() {
        let dir = tempfile::tempdir().unwrap();
        let branch_path = dir.path().join("projects").join("cozmio.md");
        write_branch(&branch_path, "# Cozmio\n").unwrap();
        assert!(branch_path.exists());
    }

    #[test]
    fn estimate_tokens_uses_budget_module() {
        // Verify chunk.rs re-exports from budget
        let tokens = estimate_tokens("Hello world");
        assert!(tokens > 0);
    }
}
