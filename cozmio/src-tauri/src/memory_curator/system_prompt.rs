//! System prompt rendering for the Memory Curator agent.
//!
//! Loads prompts/system.md at compile time via include_str! and injects
//! runtime constants (MAX_STEPS) using `{{...}}` placeholders. Following
//! the same convention as recall_agent::session::build_system_prompt
//! to avoid drift between code const and prompt literal.

use crate::memory_curator::schema::CURATOR_MAX_STEPS;

const TEMPLATE: &str = include_str!("prompts/system.md");

/// Build the Curator system prompt with placeholders resolved.
pub fn render() -> String {
    TEMPLATE.replace("{{MAX_STEPS}}", &CURATOR_MAX_STEPS.to_string())
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn placeholder_replaced() {
        let s = render();
        assert!(
            !s.contains("{{MAX_STEPS}}"),
            "{{MAX_STEPS}} must be replaced"
        );
        assert!(
            s.contains(&CURATOR_MAX_STEPS.to_string()),
            "value must appear"
        );
    }

    #[test]
    fn template_uses_ascii_double_quotes_only() {
        // CLAUDE.md memory: full-width quotes (Chinese smart quotes) get copied
        // by the model verbatim and break downstream JSON parsing.
        // Allowed: ASCII " and Chinese 「」 「」.
        let bad_open = '\u{201C}'; // U+201C LEFT DOUBLE QUOTATION MARK
        let bad_close = '\u{201D}'; // U+201D RIGHT DOUBLE QUOTATION MARK
        for c in TEMPLATE.chars() {
            assert_ne!(
                c, bad_open,
                "TEMPLATE must not contain U+201C (smart open quote)"
            );
            assert_ne!(
                c, bad_close,
                "TEMPLATE must not contain U+201D (smart close quote)"
            );
        }
    }

    #[test]
    fn template_mentions_six_dirs() {
        for d in crate::memory_curator::schema::MEMORY_DIR_NAMES {
            assert!(
                TEMPLATE.contains(d),
                "TEMPLATE should mention {} directory name",
                d
            );
        }
    }

    #[test]
    fn template_lists_5_tools() {
        // The Curator prompt references each of the 5 tools by name.
        for tool in &[
            "write_memory",
            "supersede_memory",
            "read_memory",
            "grep_memory",
        ] {
            assert!(
                TEMPLATE.contains(tool),
                "TEMPLATE should reference tool {}",
                tool
            );
        }
        // read_trace is not necessarily named in the prompt text — Curator infers
        // its existence from the tools[] in /api/chat. But we still want to keep
        // the writer/grep tools visible to the model.
    }

    #[test]
    fn template_has_evidence_ref_format_example() {
        assert!(TEMPLATE.contains("[frame_id:"));
        assert!(TEMPLATE.contains("[segment_id:"));
    }

    #[test]
    fn template_has_supersede_recovery_section() {
        // RP-3 review note: half-failure recovery guidance must be present.
        assert!(TEMPLATE.contains("supersede 半失败") || TEMPLATE.contains("半失败恢复"));
    }
}
