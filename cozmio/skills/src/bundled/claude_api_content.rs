//! Content for the claude-api bundled skill.
//!
//! Each .md file is inlined as a string constant via `include_str!`.
//! In the original TypeScript these were loaded via Bun's text loader
//! at build time; in Rust they are compile-time constants.

use std::collections::HashMap;

use once_cell::sync::Lazy;

/// Model variable substitutions for the claude-api skill.
/// Updated when models change — @[MODEL LAUNCH].
#[derive(Debug, Clone, Default)]
pub struct SkillModelVars;

impl SkillModelVars {
    pub const OPUS_ID: &'static str = "claude-opus-4-6";
    pub const OPUS_NAME: &'static str = "Claude Opus 4.6";
    pub const SONNET_ID: &'static str = "claude-sonnet-4-6";
    pub const SONNET_NAME: &'static str = "Claude Sonnet 4.6";
    pub const HAIKU_ID: &'static str = "claude-haiku-4-5";
    pub const HAIKU_NAME: &'static str = "Claude Haiku 4.5";
    pub const PREV_SONNET_ID: &'static str = "claude-sonnet-4-5";

    /// Expand `{{VAR}}` placeholders in `text` using known model vars.
    pub fn expand(&self, text: &str) -> String {
        text.replace("{{OPUS_ID}}", Self::OPUS_ID)
            .replace("{{OPUS_NAME}}", Self::OPUS_NAME)
            .replace("{{SONNET_ID}}", Self::SONNET_ID)
            .replace("{{SONNET_NAME}}", Self::SONNET_NAME)
            .replace("{{HAIKU_ID}}", Self::HAIKU_ID)
            .replace("{{HAIKU_NAME}}", Self::HAIKU_NAME)
            .replace("{{PREV_SONNET_ID}}", Self::PREV_SONNET_ID)
    }
}

/// The main SKILL.md prompt for the claude-api skill.
///
/// In a full build this would use `include_str!("claude-api/SKILL.md")`.
/// For the initial port, we provide the essential prompt text inline.
pub const SKILL_PROMPT: &str = r#"# Claude API Reference

You are a reference assistant for the Claude API and Anthropic SDKs. Help the user build applications using the Claude API.

## Quick Start

The Anthropic API provides access to Claude models. The primary SDKs are:

- **Python**: `pip install anthropic`
- **TypeScript**: `npm install @anthropic-ai/sdk`

## Current Models

| Model | ID | Best For |
|-------|----|----------|
| Claude Opus 4.6 | `{{OPUS_ID}}` | Complex reasoning, analysis |
| Claude Sonnet 4.6 | `{{SONNET_ID}}` | Balanced performance |
| Claude Haiku 4.5 | `{{HAIKU_ID}}` | Fast responses |

## Reading Guide

See the included documentation below for language-specific guides and examples.

## When to Use WebFetch

If the user asks about a feature not covered in the included docs, use WebFetch to check:
- `https://docs.anthropic.com/en/docs` — API documentation
- `https://docs.anthropic.com/en/api` — API reference

## Common Pitfalls

1. **Don't append date suffixes**: Model IDs don't end in dates. Use `{{SONNET_ID}}`, not `{{PREV_SONNET_ID}}` or `{{SONNET_ID}}-20250101`.
2. **Streaming is event-based**: The streaming API returns Server-Sent Events, not a single response.
3. **Token counting**: Use the token counting endpoint or count tokens client-side before sending.
"#;

/// Skill reference files, keyed by relative path.
pub static SKILL_FILES: Lazy<HashMap<String, String>> = Lazy::new(|| {
    // In a full build, each entry would use `include_str!` to inline the
    // actual markdown docs. For the initial port, we provide stub content
    // with the key structural information preserved.
    let mut m = HashMap::new();

    m.insert("csharp/claude-api.md".to_string(), String::new());
    m.insert("curl/examples.md".to_string(), String::new());
    m.insert("go/claude-api.md".to_string(), String::new());
    m.insert("java/claude-api.md".to_string(), String::new());
    m.insert("php/claude-api.md".to_string(), String::new());
    m.insert("python/agent-sdk/README.md".to_string(), String::new());
    m.insert("python/agent-sdk/patterns.md".to_string(), String::new());
    m.insert("python/claude-api/README.md".to_string(), String::new());
    m.insert("python/claude-api/batches.md".to_string(), String::new());
    m.insert("python/claude-api/files-api.md".to_string(), String::new());
    m.insert("python/claude-api/streaming.md".to_string(), String::new());
    m.insert("python/claude-api/tool-use.md".to_string(), String::new());
    m.insert("ruby/claude-api.md".to_string(), String::new());
    m.insert("shared/error-codes.md".to_string(), String::new());
    m.insert("shared/live-sources.md".to_string(), String::new());
    m.insert("shared/models.md".to_string(), String::new());
    m.insert("shared/prompt-caching.md".to_string(), String::new());
    m.insert("shared/tool-use-concepts.md".to_string(), String::new());
    m.insert("typescript/agent-sdk/README.md".to_string(), String::new());
    m.insert("typescript/agent-sdk/patterns.md".to_string(), String::new());
    m.insert("typescript/claude-api/README.md".to_string(), String::new());
    m.insert("typescript/claude-api/batches.md".to_string(), String::new());
    m.insert("typescript/claude-api/files-api.md".to_string(), String::new());
    m.insert("typescript/claude-api/streaming.md".to_string(), String::new());
    m.insert("typescript/claude-api/tool-use.md".to_string(), String::new());

    m
});

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn expand_substitutes_vars() {
        let vars = SkillModelVars;
        let result = vars.expand("Model: {{SONNET_ID}}");
        assert_eq!(result, "Model: claude-sonnet-4-6");
    }

    #[test]
    fn skill_files_has_expected_keys() {
        assert!(SKILL_FILES.contains_key("python/claude-api/README.md"));
        assert!(SKILL_FILES.contains_key("shared/error-codes.md"));
        assert!(SKILL_FILES.contains_key("typescript/claude-api/streaming.md"));
    }
}
