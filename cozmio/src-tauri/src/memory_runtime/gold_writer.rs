//! Gold writer — model prompt and provider path for Gold memory writing.
//!
//! Provides bounded model-written memory for packet-to-chunk,
//! branch rewrite, and spine refresh. Uses Low priority background
//! calls through model_call_coordinator.
//!
//! Anchor: `docs/superpowers/plans/2026-06-01-stage1-11-world-digestion-pipeline-plan.md` RP-4

use super::budget::{
    estimate_tokens, GOLD_CHUNK_HARD_REJECT_TOKENS, SPINE_HARD_REJECT_TOKENS,
};

/// The kind of Gold write operation.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum GoldWriteKind {
    PacketToChunk,
    BranchRewrite,
    SpineRefresh,
}

/// Input for a Gold memory write operation.
#[derive(Debug, Clone)]
pub struct GoldWriteInput {
    pub kind: GoldWriteKind,
    pub previous_summary: Option<String>,
    pub evidence_markdown: String,
    pub source_refs: Vec<String>,
    pub target_tokens: u32,
    pub hard_reject_tokens: u32,
}

/// Output from a Gold memory write operation.
#[derive(Debug, Clone)]
pub struct GoldWriteOutput {
    pub markdown: String,
    pub estimated_tokens: u32,
    pub source_refs_found: Vec<String>,
}

/// Build the model prompt for a Gold write operation.
///
/// The prompt contract:
/// - Natural language Markdown output
/// - Use only supplied evidence and previous summary
/// - Preserve source refs
/// - Write concise future-use memory
/// - Mention uncertainty in prose
/// - No JSON schema output
/// - No fixed recap card
/// - No workflow stage fields
pub fn build_gold_prompt(input: &GoldWriteInput) -> String {
    let kind_instruction = match input.kind {
        GoldWriteKind::PacketToChunk => {
            "Compress the following evidence into a concise memory chunk. \
             Preserve all source references ([frame_id:...] and [segment_id:...]). \
             Write in natural Chinese or English prose. \
             Focus on durable facts that will be useful for future recall."
        }
        GoldWriteKind::BranchRewrite => {
            "Rewrite the branch summary incorporating the new evidence below. \
             Preserve all source references. \
             The rewritten branch should be a coherent summary, not a list. \
             Write in natural Chinese or English prose."
        }
        GoldWriteKind::SpineRefresh => {
            "Rewrite the memory spine from the branch summaries below. \
             The spine is the single entrance for the Recall agent. \
             List each branch path and a one-line description. \
             Do NOT direct the reader to raw world/days/*.md files as primary entrance. \
             Write in natural Chinese or English prose."
        }
    };

    let target_hint = format!(
        "\n\nTarget: keep the output under {} estimated tokens. \
         Hard limit: {} tokens — output exceeding this will be rejected.",
        input.target_tokens, input.hard_reject_tokens
    );

    let mut prompt = String::new();
    prompt.push_str(kind_instruction);
    prompt.push_str(&target_hint);

    if let Some(prev) = &input.previous_summary {
        prompt.push_str("\n\n## Previous Summary\n\n");
        prompt.push_str(prev);
    }

    prompt.push_str("\n\n## New Evidence\n\n");
    prompt.push_str(&input.evidence_markdown);

    if !input.source_refs.is_empty() {
        prompt.push_str("\n\n## Source References (must appear in output)\n\n");
        for r in &input.source_refs {
            prompt.push_str(&format!("- {r}\n"));
        }
    }

    prompt
}

/// Validate Gold write output against the contract.
///
/// Returns Ok(GoldWriteOutput) if valid, Err(reason) if rejected.
pub fn validate_gold_output(
    markdown: &str,
    kind: GoldWriteKind,
    hard_reject_tokens: u32,
    required_source_refs: &[String],
) -> Result<GoldWriteOutput, String> {
    // Empty output
    if markdown.trim().is_empty() {
        return Err("output is empty".to_string());
    }

    let estimated_tokens = estimate_tokens(markdown);

    // Oversize output — must not truncate, must reject
    if estimated_tokens > hard_reject_tokens {
        return Err(format!(
            "output exceeds hard reject: ~{estimated_tokens} tokens (max {hard_reject_tokens})"
        ));
    }

    // Source refs check for chunk and branch
    let source_refs_found = extract_source_refs(markdown);
    if kind == GoldWriteKind::PacketToChunk || kind == GoldWriteKind::BranchRewrite {
        if !required_source_refs.is_empty() && source_refs_found.is_empty() {
            return Err("output contains no source references".to_string());
        }
    }

    // Spine must not contain legacy path refs
    if kind == GoldWriteKind::SpineRefresh {
        let legacy_refs = [
            "human_context.md",
            "memory_compaction",
            "memory_protocol",
            "docs/context",
        ];
        for legacy in &legacy_refs {
            if markdown.contains(legacy) {
                return Err(format!("spine contains legacy reference: {legacy}"));
            }
        }
        // Spine must not direct to raw world/days as primary entrance
        if markdown.contains("world/days/") && !markdown.contains("branches/") {
            return Err("spine directs to raw world/days without branch references".to_string());
        }
    }

    Ok(GoldWriteOutput {
        markdown: markdown.to_string(),
        estimated_tokens,
        source_refs_found,
    })
}

/// Extract source refs from text.
fn extract_source_refs(text: &str) -> Vec<String> {
    let mut refs = Vec::new();
    for cap in regex::Regex::new(r"\[(frame_id|segment_id):[A-Za-z0-9]+\]")
        .unwrap()
        .find_iter(text)
    {
        refs.push(cap.as_str().to_string());
    }
    refs.dedup();
    refs
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn build_gold_prompt_packet_to_chunk() {
        let input = GoldWriteInput {
            kind: GoldWriteKind::PacketToChunk,
            previous_summary: None,
            evidence_markdown: "User was editing Rust code.".to_string(),
            source_refs: vec!["[frame_id:ABC12345]".to_string()],
            target_tokens: 1200,
            hard_reject_tokens: 1500,
        };
        let prompt = build_gold_prompt(&input);
        assert!(prompt.contains("Compress"));
        assert!(prompt.contains("[frame_id:ABC12345]"));
        assert!(prompt.contains("1200"));
    }

    #[test]
    fn build_gold_prompt_branch_rewrite_with_previous() {
        let input = GoldWriteInput {
            kind: GoldWriteKind::BranchRewrite,
            previous_summary: Some("Old branch summary.".to_string()),
            evidence_markdown: "New chunk content.".to_string(),
            source_refs: vec![],
            target_tokens: 1800,
            hard_reject_tokens: 2200,
        };
        let prompt = build_gold_prompt(&input);
        assert!(prompt.contains("Previous Summary"));
        assert!(prompt.contains("Old branch summary."));
    }

    #[test]
    fn build_gold_prompt_spine_refresh() {
        let input = GoldWriteInput {
            kind: GoldWriteKind::SpineRefresh,
            previous_summary: Some("Old spine.".to_string()),
            evidence_markdown: "Branch summaries.".to_string(),
            source_refs: vec![],
            target_tokens: 1200,
            hard_reject_tokens: 1500,
        };
        let prompt = build_gold_prompt(&input);
        assert!(prompt.contains("Rewrite the memory spine"));
        assert!(prompt.contains("NOT direct"));
    }

    #[test]
    fn validate_gold_output_accepts_clean_chunk() {
        let md = "# Summary\n\nUser was working on Rust code [frame_id:ABC12345].\n";
        let result = validate_gold_output(
            md,
            GoldWriteKind::PacketToChunk,
            GOLD_CHUNK_HARD_REJECT_TOKENS,
            &["[frame_id:ABC12345]".to_string()],
        );
        assert!(result.is_ok());
        let output = result.unwrap();
        assert!(output.source_refs_found.len() >= 1);
    }

    #[test]
    fn validate_gold_output_rejects_empty() {
        let result = validate_gold_output(
            "",
            GoldWriteKind::PacketToChunk,
            GOLD_CHUNK_HARD_REJECT_TOKENS,
            &[],
        );
        assert!(result.is_err());
        assert!(result.unwrap_err().contains("empty"));
    }

    #[test]
    fn validate_gold_output_rejects_oversized() {
        let md = "x".repeat((GOLD_CHUNK_HARD_REJECT_TOKENS as f32 * 3.5) as usize + 100);
        let result = validate_gold_output(
            &md,
            GoldWriteKind::PacketToChunk,
            GOLD_CHUNK_HARD_REJECT_TOKENS,
            &[],
        );
        assert!(result.is_err());
        assert!(result.unwrap_err().contains("exceeds hard reject"));
    }

    #[test]
    fn validate_gold_output_rejects_spine_with_legacy_refs() {
        let md = "# Spine\n\nSee memory_compaction for details.\n";
        let result = validate_gold_output(
            md,
            GoldWriteKind::SpineRefresh,
            SPINE_HARD_REJECT_TOKENS,
            &[],
        );
        assert!(result.is_err());
        assert!(result.unwrap_err().contains("legacy reference"));
    }

    #[test]
    fn validate_gold_output_rejects_spine_without_branch_refs() {
        let md = "# Spine\n\nGo to world/days/2026-06-01.md for details.\n";
        let result = validate_gold_output(
            md,
            GoldWriteKind::SpineRefresh,
            SPINE_HARD_REJECT_TOKENS,
            &[],
        );
        assert!(result.is_err());
        assert!(result.unwrap_err().contains("raw world/days"));
    }

    #[test]
    fn validate_gold_output_accepts_spine_with_branch_refs() {
        let md = "# Spine\n\nSee branches/source/world-session.md for details.\n";
        let result = validate_gold_output(
            md,
            GoldWriteKind::SpineRefresh,
            SPINE_HARD_REJECT_TOKENS,
            &[],
        );
        assert!(result.is_ok());
    }

    #[test]
    fn extract_source_refs_from_text() {
        let text = "Summary [frame_id:ABC12345] and [segment_id:XYZ98765]";
        let refs = extract_source_refs(text);
        assert_eq!(refs.len(), 2);
    }
}
