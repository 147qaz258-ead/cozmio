//! Branch compactor — routing and rewrite chain.
//!
//! Routes chunks to source/daily/topic branches and rewrites
//! branches when they exceed the token threshold.
//!
//! Anchor: `docs/superpowers/plans/2026-06-01-stage1-11-world-digestion-pipeline-plan.md` RP-6

use std::path::Path;

use super::budget::{
    estimate_tokens, BRANCH_HARD_REJECT_TOKENS, BRANCH_TARGET_TOKENS, BRANCH_TRIGGER_TOKENS,
};
use super::gold_writer::{GoldWriteInput, GoldWriteKind, GoldWriteOutput, validate_gold_output};

/// Branch kind for routing.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum BranchKind {
    /// Deterministic from packet source kind.
    Source,
    /// Deterministic from date.
    Daily,
    /// Proposed from vector neighbors or model-written title.
    Topic,
}

/// Route a chunk to its deterministic branch paths.
///
/// Returns (source_branch_rel, daily_branch_rel) paths.
pub fn route_chunk_to_branches(
    source_kind: &str,
    date_str: &str,
) -> (String, String) {
    let source_branch = format!("source/{source_kind}.md");
    let daily_branch = format!("daily/{date_str}.md");
    (source_branch, daily_branch)
}

/// Build the GoldWriteInput for branch rewrite.
pub fn build_branch_rewrite_input(
    old_branch_content: &str,
    new_chunk_summaries: &[String],
    source_refs: Vec<String>,
) -> GoldWriteInput {
    let mut evidence = String::new();
    if !old_branch_content.is_empty() {
        evidence.push_str("## Previous Branch\n\n");
        evidence.push_str(old_branch_content);
        evidence.push_str("\n\n");
    }
    evidence.push_str("## New Chunks\n\n");
    for (i, chunk) in new_chunk_summaries.iter().enumerate() {
        evidence.push_str(&format!("### Chunk {i}\n\n{chunk}\n\n"));
    }

    GoldWriteInput {
        kind: GoldWriteKind::BranchRewrite,
        previous_summary: None,
        evidence_markdown: evidence,
        source_refs,
        target_tokens: BRANCH_TARGET_TOKENS,
        hard_reject_tokens: BRANCH_HARD_REJECT_TOKENS,
    }
}

/// Check if a branch needs rewrite.
pub fn branch_needs_rewrite(branch_path: &Path) -> bool {
    super::branch::branch_needs_compaction(branch_path)
}

/// Validate branch rewrite output.
pub fn validate_branch_output(
    body: &str,
    source_refs: &[String],
) -> Result<GoldWriteOutput, String> {
    validate_gold_output(
        body,
        GoldWriteKind::BranchRewrite,
        BRANCH_HARD_REJECT_TOKENS,
        source_refs,
    )
}

/// Archive old branch content before rewrite.
pub fn archive_branch(
    compaction_runs_dir: &Path,
    run_id: &str,
    date_str: &str,
    branch_rel_path: &str,
    old_content: &str,
) -> Result<(), String> {
    let archive_dir = compaction_runs_dir.join(date_str);
    std::fs::create_dir_all(&archive_dir)
        .map_err(|e| format!("create archive dir failed: {e}"))?;

    let slug = branch_rel_path.replace('/', "_").replace(".md", "");
    let archive_path = archive_dir.join(format!("{run_id}.{slug}.archive.md"));
    std::fs::write(&archive_path, old_content)
        .map_err(|e| format!("write archive failed: {e}"))?;

    Ok(())
}

/// Propose a topic branch name from chunk text.
///
/// If vector neighbors suggest a branch with similarity >= 0.82,
/// that branch is reused. Otherwise, the model proposes a title
/// and code slugifies it.
pub fn slugify_topic_name(title: &str) -> String {
    let slug: String = title
        .chars()
        .map(|c| {
            if c.is_ascii_alphanumeric() || c == '-' || c == '_' {
                c.to_ascii_lowercase()
            } else if c.is_whitespace() || c == '/' || c == '\\' {
                '-'
            } else {
                '-'
            }
        })
        .collect();

    // Collapse multiple dashes
    let mut result = String::new();
    let mut last_dash = false;
    for c in slug.chars() {
        if c == '-' {
            if !last_dash {
                result.push(c);
            }
            last_dash = true;
        } else {
            result.push(c);
            last_dash = false;
        }
    }

    // Trim leading/trailing dashes
    result.trim_matches('-').to_string()
}

/// Append a chunk pointer to a branch candidate buffer.
pub fn append_chunk_pointer(
    branch_buffer_dir: &Path,
    branch_rel: &str,
    chunk_id: &str,
    chunk_summary: &str,
) -> Result<bool, String> {
    let buffer_path = branch_buffer_dir.join(format!("{}.buffer.md", branch_rel.replace('/', "_")));

    let entry = format!(
        "<!-- chunk_ref:{} -->\n{}\n\n",
        chunk_id, chunk_summary
    );

    use std::io::Write;
    let mut file = std::fs::OpenOptions::new()
        .create(true)
        .append(true)
        .open(&buffer_path)
        .map_err(|e| format!("open branch buffer failed: {e}"))?;
    file.write_all(entry.as_bytes())
        .map_err(|e| format!("write branch buffer failed: {e}"))?;

    // Check if buffer exceeds trigger
    let buffer_content = std::fs::read_to_string(&buffer_path)
        .map_err(|e| format!("read branch buffer failed: {e}"))?;
    let buffer_tokens = estimate_tokens(&buffer_content);

    Ok(buffer_tokens >= BRANCH_TRIGGER_TOKENS)
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn route_chunk_to_branches_deterministic() {
        let (source, daily) = route_chunk_to_branches("world-session", "2026-06-01");
        assert_eq!(source, "source/world-session.md");
        assert_eq!(daily, "daily/2026-06-01.md");
    }

    #[test]
    fn build_branch_rewrite_input_includes_old_and_new() {
        let input = build_branch_rewrite_input(
            "Old branch content.",
            &["Chunk 1 summary.".to_string()],
            vec!["[frame_id:ABC]".to_string()],
        );
        assert!(input.evidence_markdown.contains("Previous Branch"));
        assert!(input.evidence_markdown.contains("Old branch content."));
        assert!(input.evidence_markdown.contains("New Chunks"));
        assert_eq!(input.kind, GoldWriteKind::BranchRewrite);
    }

    #[test]
    fn validate_branch_output_accepts_valid() {
        let body = "# Branch\n\nSummary [frame_id:ABC12345].\n";
        let result = validate_branch_output(body, &["[frame_id:ABC12345]".to_string()]);
        assert!(result.is_ok());
    }

    #[test]
    fn validate_branch_output_rejects_empty() {
        let result = validate_branch_output("", &[]);
        assert!(result.is_err());
    }

    #[test]
    fn archive_branch_creates_file() {
        let dir = tempfile::tempdir().unwrap();
        archive_branch(
            dir.path(),
            "run-001",
            "2026-06-01",
            "source/world-session.md",
            "old content",
        )
        .unwrap();

        let archive_path = dir
            .path()
            .join("2026-06-01")
            .join("run-001.source_world-session.archive.md");
        assert!(archive_path.exists());
    }

    #[test]
    fn slugify_topic_name_basic() {
        assert_eq!(slugify_topic_name("Rust Programming"), "rust-programming");
        assert_eq!(slugify_topic_name("Memory/Runtime"), "memory-runtime");
        assert_eq!(slugify_topic_name("  spaces  "), "spaces");
    }

    #[test]
    fn slugify_topic_name_collapses_dashes() {
        assert_eq!(slugify_topic_name("a---b"), "a-b");
    }

    #[test]
    fn append_chunk_pointer_and_check_trigger() {
        let dir = tempfile::tempdir().unwrap();
        let buffer_dir = dir.path().join("buffers");
        std::fs::create_dir_all(&buffer_dir).unwrap();

        let triggered = append_chunk_pointer(
            &buffer_dir,
            "source/world-session.md",
            "chunk-001",
            "Short summary.",
        )
        .unwrap();
        assert!(!triggered); // small, no trigger
    }

    #[test]
    fn branch_needs_rewrite_false_on_missing() {
        let dir = tempfile::tempdir().unwrap();
        assert!(!branch_needs_rewrite(&dir.path().join("nonexistent.md")));
    }

    #[test]
    fn branch_needs_rewrite_false_on_small() {
        let dir = tempfile::tempdir().unwrap();
        let path = dir.path().join("small.md");
        std::fs::write(&path, "small content").unwrap();
        assert!(!branch_needs_rewrite(&path));
    }
}
