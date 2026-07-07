//! System prompt rendering for the Memory Curator agent.
//!
//! Loads prompts/system.md at compile time via include_str! and injects
//! runtime constants (MAX_STEPS) using `{{...}}` placeholders. Following
//! the same convention as recall_agent::session::build_system_prompt
//! to avoid drift between code const and prompt literal.

use crate::schema::CURATOR_MAX_STEPS;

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
    fn template_defers_paths_to_runtime_context() {
        assert!(TEMPLATE.contains("entrypoints"));
        assert!(TEMPLATE.contains("source entrypoints"));
        for path in &[
            "memory/MEMORY.md",
            "memory/USER.md",
            "memory/user.md",
            "memory/world.md",
            "memory/workflow.md",
            "world/current.md",
        ] {
            assert!(!TEMPLATE.contains(path), "path leaked into prompt: {path}");
        }
    }

    #[test]
    fn template_allows_read_world_and_frame_id() {
        assert!(TEMPLATE.contains("read_world"));
        assert!(TEMPLATE.contains("frame_id"));
    }
}
