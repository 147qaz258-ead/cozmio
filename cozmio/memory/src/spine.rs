use std::path::Path;

use super::budget::{
    estimate_tokens, SPINE_HARD_REJECT_TOKENS, SPINE_TARGET_TOKENS, SPINE_TRIGGER_TOKENS,
};
use super::paths::MemoryRuntimePaths;

/// Input for building the initial spine from migration evidence.
pub struct SpineBuildInput {
    pub previous_spine: Option<String>,
    pub profile_evidence: Option<String>,
    pub context_spine_evidence: Option<String>,
    pub branch_index_summary: String,
}

/// Input for building a spine refresh from branch summaries.
pub struct SpineRefreshInput {
    pub previous_spine: Option<String>,
    pub branch_summaries: Vec<(String, String)>, // (path, summary) pairs
    pub tree_index_summary: String,
}

/// Build the initial spine content from migration evidence.
///
/// The spine is a bounded Markdown file that serves as the single
/// default model-visible memory entrance. It must:
/// - Be <= SPINE_HARD_REJECT_TOKENS estimated tokens
/// - Contain a source section with mechanical refs
/// - Not contain full raw world/day content
/// - Not reference legacy paths like human_context.md or memory_compaction
pub fn build_initial_spine(input: &SpineBuildInput) -> String {
    let mut sections: Vec<String> = Vec::new();

    sections.push("# Memory Spine\n".to_string());
    sections.push(
        "This is the living memory entrance for the Recall agent.\n\
         It is automatically maintained by the memory runtime.\n"
            .to_string(),
    );

    // Branch index section
    sections.push(format!(
        "## Branch Index\n\n{}\n",
        input.branch_index_summary
    ));

    // Migration evidence section — extract durable facts only
    if let Some(profile) = &input.profile_evidence {
        let durable = extract_durable_facts(profile);
        if !durable.is_empty() {
            sections.push(format!("## Profile Evidence\n\n{}\n", durable));
        }
    }

    if let Some(cs) = &input.context_spine_evidence {
        let durable = extract_durable_facts(cs);
        if !durable.is_empty() {
            sections.push(format!("## Previous Spine Evidence\n\n{}\n", durable));
        }
    }

    // Previous spine — extract durable facts only to avoid recursive growth
    if let Some(prev) = &input.previous_spine {
        let durable = extract_durable_facts(prev);
        if !durable.is_empty() {
            sections.push(format!("## Previous Spine Facts\n\n{}\n", durable));
        }
    }

    let mut content = sections.join("\n");

    // Truncate to hard reject tokens
    let hard_bytes = (SPINE_HARD_REJECT_TOKENS as f32 * 3.5) as usize;
    if content.len() > hard_bytes {
        content.truncate(hard_bytes - 20);
        content.push_str("\n\n<!-- truncated -->\n");
    }

    content
}

/// Build the GoldWriteInput for spine refresh from branch summaries.
pub fn build_spine_refresh_input(
    previous_spine: Option<String>,
    branch_summaries: &[(String, String)],
    tree_index_summary: &str,
) -> super::gold_writer::GoldWriteInput {
    let mut evidence = String::new();

    evidence.push_str("## Branch Summaries\n\n");
    for (path, summary) in branch_summaries {
        evidence.push_str(&format!("### {path}\n\n{summary}\n\n"));
    }

    evidence.push_str("## Tree Index\n\n");
    evidence.push_str(tree_index_summary);

    super::gold_writer::GoldWriteInput {
        kind: super::gold_writer::GoldWriteKind::SpineRefresh,
        previous_summary: previous_spine,
        evidence_markdown: evidence,
        source_refs: vec![],
        target_tokens: SPINE_TARGET_TOKENS,
        hard_reject_tokens: SPINE_HARD_REJECT_TOKENS,
    }
}

/// Write spine atomically (tmp + rename).
pub fn write_spine_atomic(data_dir: &Path, content: &str) -> Result<std::path::PathBuf, String> {
    let paths = MemoryRuntimePaths::from_app_paths(&crate::utils::paths::AppPaths::new(data_dir));
    let spine_path = &paths.spine_path;
    let tmp_path = spine_path.with_extension("md.tmp");

    std::fs::write(&tmp_path, content).map_err(|e| format!("write spine tmp failed: {e}"))?;
    std::fs::rename(&tmp_path, spine_path).map_err(|e| format!("rename spine failed: {e}"))?;

    Ok(spine_path.clone())
}

/// Validate spine content against the contract rules.
pub fn validate_spine(content: &str) -> Result<(), SpineValidationError> {
    // Token size check
    let tokens = estimate_tokens(content);
    if tokens > SPINE_HARD_REJECT_TOKENS {
        return Err(SpineValidationError::TooLarge {
            actual_tokens: tokens,
            max_tokens: SPINE_HARD_REJECT_TOKENS,
        });
    }

    // Must not contain legacy path references
    let forbidden_refs = [
        "human_context.md",
        "memory_compaction",
        "memory_protocol",
        "docs/context",
    ];
    for forbidden in &forbidden_refs {
        if content.contains(forbidden) {
            return Err(SpineValidationError::ContainsLegacyRef {
                reference: forbidden.to_string(),
            });
        }
    }

    // Must not contain full raw world/day content markers
    let target_tokens = SPINE_TARGET_TOKENS;
    if content.contains("```ocr") && tokens > target_tokens {
        return Err(SpineValidationError::ContainsRawContent);
    }

    Ok(())
}

/// Read the current spine content from disk, if it exists.
pub fn read_spine(data_dir: &Path) -> Option<String> {
    let paths = MemoryRuntimePaths::from_app_paths(&crate::utils::paths::AppPaths::new(data_dir));
    std::fs::read_to_string(&paths.spine_path).ok()
}

/// Check if the spine needs a refresh (missing, too old, or too large).
pub fn spine_needs_refresh(data_dir: &Path) -> bool {
    let paths = MemoryRuntimePaths::from_app_paths(&crate::utils::paths::AppPaths::new(data_dir));
    if !paths.spine_path.exists() {
        return true;
    }
    // Check token size
    if let Ok(content) = std::fs::read_to_string(&paths.spine_path) {
        let tokens = estimate_tokens(&content);
        if tokens >= SPINE_TRIGGER_TOKENS {
            return true;
        }
    }
    // Check age — refresh if older than 5 minutes
    if let Ok(meta) = std::fs::metadata(&paths.spine_path) {
        if let Ok(modified) = meta.modified() {
            let age = std::time::SystemTime::now()
                .duration_since(modified)
                .unwrap_or_default();
            if age.as_secs() > 300 {
                return true;
            }
        }
    }
    false
}

/// Extract durable path-independent facts from legacy file content.
/// Only keeps lines that contain explicit file/path runtime facts.
/// Filters out legacy references that should not appear in the spine.
fn extract_durable_facts(content: &str) -> String {
    let legacy_refs = [
        "docs/context",
        "human_context.md",
        "memory_compaction",
        "memory_protocol",
    ];
    let mut facts = Vec::new();
    for line in content.lines() {
        let trimmed = line.trim();
        // Skip empty lines and headers
        if trimmed.is_empty() || trimmed.starts_with('#') {
            continue;
        }
        // Skip lines containing legacy references
        if legacy_refs.iter().any(|r| trimmed.contains(r)) {
            continue;
        }
        // Old context files often contained imperative lookup instructions.
        // Those instructions are not durable memory and must not become the
        // living spine; the new tree decides entrances through spine/index.
        if trimmed.contains("先读")
            || trimmed.contains("先 grep")
            || trimmed.contains("最近问题")
            || trimmed.contains("旧问题")
            || trimmed.contains("Profile:")
            || trimmed.contains("profile.md")
            || trimmed.contains("state/world/current.md")
            || trimmed.contains("state/world/days")
            || trimmed.contains("memory/daily")
        {
            continue;
        }
        // Keep lines that look like factual path/file references
        if trimmed.contains("path")
            || trimmed.contains("file")
            || trimmed.contains("dir")
            || trimmed.contains("memory/")
            || trimmed.contains("state/world/")
            || trimmed.contains("fact_stream")
            || trimmed.contains("screen_memory")
        {
            facts.push(trimmed.to_string());
        }
    }
    facts.join("\n")
}

#[derive(Debug, Clone, PartialEq)]
pub enum SpineValidationError {
    TooLarge { actual_tokens: u32, max_tokens: u32 },
    ContainsLegacyRef { reference: String },
    ContainsRawContent,
}

impl std::fmt::Display for SpineValidationError {
    fn fmt(&self, f: &mut std::fmt::Formatter<'_>) -> std::fmt::Result {
        match self {
            SpineValidationError::TooLarge {
                actual_tokens,
                max_tokens,
            } => {
                write!(
                    f,
                    "spine too large: ~{actual_tokens} tokens (max {max_tokens})"
                )
            }
            SpineValidationError::ContainsLegacyRef { reference } => {
                write!(f, "spine contains legacy reference: {reference}")
            }
            SpineValidationError::ContainsRawContent => {
                write!(f, "spine contains raw OCR content above target size")
            }
        }
    }
}

impl std::error::Error for SpineValidationError {}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn build_spine_basic() {
        let input = SpineBuildInput {
            previous_spine: None,
            profile_evidence: Some("memory/skills/ exists\nother noise".to_string()),
            context_spine_evidence: Some("world/current.md is at path\nrandom text".to_string()),
            branch_index_summary: "- projects/cozmio.md (1200 bytes)".to_string(),
        };
        let content = build_initial_spine(&input);
        assert!(content.contains("Memory Spine"));
        assert!(content.contains("Branch Index"));
        assert!(content.contains("projects/cozmio.md"));
    }

    #[test]
    fn validate_rejects_legacy_refs() {
        let content = "# Spine\n\nSee memory_compaction for details.\n";
        assert_eq!(
            validate_spine(content),
            Err(SpineValidationError::ContainsLegacyRef {
                reference: "memory_compaction".to_string()
            })
        );
    }

    #[test]
    fn validate_rejects_human_context() {
        let content = "# Spine\n\nBased on human_context.md we know...\n";
        assert!(validate_spine(content).is_err());
    }

    #[test]
    fn validate_accepts_clean_content() {
        let content = "# Memory Spine\n\n## Branch Index\n\n- projects/cozmio.md\n";
        assert!(validate_spine(content).is_ok());
    }

    #[test]
    fn validate_rejects_oversized() {
        let content = "x".repeat((SPINE_HARD_REJECT_TOKENS as f32 * 3.5) as usize + 100);
        assert!(matches!(
            validate_spine(&content),
            Err(SpineValidationError::TooLarge { .. })
        ));
    }

    #[test]
    fn write_and_read_spine_roundtrip() {
        let dir = tempfile::tempdir().unwrap();
        let paths =
            MemoryRuntimePaths::from_app_paths(&crate::utils::paths::AppPaths::new(dir.path()));
        paths.ensure_dirs().unwrap();

        let content = "# Test Spine\n\nContent here.\n";
        write_spine_atomic(dir.path(), content).unwrap();

        let loaded = read_spine(dir.path()).unwrap();
        assert_eq!(loaded, content);
    }

    #[test]
    fn spine_needs_refresh_when_missing() {
        let dir = tempfile::tempdir().unwrap();
        assert!(spine_needs_refresh(dir.path()));
    }

    #[test]
    fn spine_does_not_need_refresh_when_fresh() {
        let dir = tempfile::tempdir().unwrap();
        let paths =
            MemoryRuntimePaths::from_app_paths(&crate::utils::paths::AppPaths::new(dir.path()));
        paths.ensure_dirs().unwrap();
        write_spine_atomic(dir.path(), "# Fresh\n").unwrap();
        assert!(!spine_needs_refresh(dir.path()));
    }

    #[test]
    fn extract_durable_facts_filters_correctly() {
        let content = "# Profile\n\nSome general text\nmemory/skills/ exists\nworld/current.md is at path\nRandom observation\n";
        let facts = extract_durable_facts(content);
        assert!(facts.contains("memory/skills/"));
        assert!(facts.contains("world/current.md"));
        assert!(!facts.contains("Random observation"));
    }

    #[test]
    fn build_spine_refresh_input_includes_branches() {
        let branches = vec![
            (
                "source/world-session.md".to_string(),
                "Session summary.".to_string(),
            ),
            (
                "daily/2026-06-01.md".to_string(),
                "Daily summary.".to_string(),
            ),
        ];
        let input = build_spine_refresh_input(
            Some("Old spine.".to_string()),
            &branches,
            "- 2 branches, 3 chunks",
        );
        assert_eq!(
            input.kind,
            super::super::gold_writer::GoldWriteKind::SpineRefresh
        );
        assert!(input.evidence_markdown.contains("source/world-session.md"));
        assert!(input
            .previous_summary
            .as_ref()
            .unwrap()
            .contains("Old spine."));
    }
}
