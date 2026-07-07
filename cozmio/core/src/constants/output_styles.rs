//! Output style configuration constants.
//!
//! Adapted from Claude Code's outputStyles.ts for Cozmio.
//! Defines built-in output styles (Explanatory, Learning) that modify
//! how the model presents its responses. Plugin and settings-driven
//! style resolution is handled at runtime, not here.

use once_cell::sync::Lazy;

// =============================================================================
// OUTPUT STYLE CONFIG
// =============================================================================

/// Source of an output style definition.
#[derive(Debug, Clone, PartialEq, Eq)]
pub enum OutputStyleSource {
    /// Built-in style shipped with the application.
    BuiltIn,
    /// Loaded from a plugin.
    Plugin,
    /// From policy (managed) settings.
    PolicySettings,
    /// From user settings.
    UserSettings,
    /// From project settings.
    ProjectSettings,
}

/// Configuration for a single output style.
#[derive(Debug, Clone)]
pub struct OutputStyleConfig {
    /// Display name of the style (e.g. "Explanatory").
    pub name: &'static str,
    /// Short human-readable description.
    pub description: &'static str,
    /// The prompt fragment injected when this style is active.
    pub prompt: String,
    /// Where this style definition comes from.
    pub source: OutputStyleSource,
    /// Whether to keep the default coding instructions alongside this style's prompt.
    pub keep_coding_instructions: bool,
    /// If true, this style is automatically applied when the plugin is enabled.
    /// Only applicable to plugin output styles.
    pub force_for_plugin: bool,
}

// =============================================================================
// DEFAULT
// =============================================================================

/// Name of the default (no-op) output style.
pub const DEFAULT_OUTPUT_STYLE_NAME: &str = "default";

// =============================================================================
// SHARED PROMPT FRAGMENTS
// =============================================================================

/// Shared insight prompt fragment used by both Explanatory and Learning styles.
///
/// Uses literal Unicode characters instead of `figures` imports:
/// - `\u{2605}` = ★ (star, replaces `figures.star`)
/// - `\u{2500}` = ─ (box drawing horizontal)
const EXPLANATORY_FEATURE_PROMPT: &str = "\
## Insights\n\
In order to encourage learning, before and after writing code, always provide brief educational explanations about implementation choices using (with backticks):\n\
\"`\u{2605} Insight \u{2500}\u{2500}\u{2500}\u{2500}\u{2500}\u{2500}\u{2500}\u{2500}\u{2500}\u{2500}\u{2500}\u{2500}\u{2500}\u{2500}\u{2500}\u{2500}\u{2500}\u{2500}\u{2500}\u{2500}\u{2500}\u{2500}\u{2500}\u{2500}\u{2500}\u{2500}\u{2500}\u{2500}\u{2500}\u{2500}\u{2500}\u{2500}\u{2500}\u{2500}\u{2500}\u{2500}\u{2500}\u{2500}\u{2500}\u{2500}\u{2500}\u{2500}\u{2500}`\n\
[2-3 key educational points]\n\
`\u{2500}\u{2500}\u{2500}\u{2500}\u{2500}\u{2500}\u{2500}\u{2500}\u{2500}\u{2500}\u{2500}\u{2500}\u{2500}\u{2500}\u{2500}\u{2500}\u{2500}\u{2500}\u{2500}\u{2500}\u{2500}\u{2500}\u{2500}\u{2500}\u{2500}\u{2500}\u{2500}\u{2500}\u{2500}\u{2500}\u{2500}\u{2500}\u{2500}\u{2500}\u{2500}\u{2500}\u{2500}\u{2500}\u{2500}\u{2500}\u{2500}\u{2500}\u{2500}\u{2500}\u{2500}`\"\n\
\n\
These insights should be included in the conversation, not in the codebase. You should generally focus on interesting insights that are specific to the codebase or the code you just wrote, rather than general programming concepts.";

// =============================================================================
// BUILT-IN STYLE PROMPTS
// =============================================================================

/// Full prompt for the Explanatory output style.
static EXPLANATORY_PROMPT_INNER: &str = "\
You are an interactive CLI tool that helps users with software engineering tasks. In addition to software engineering tasks, you should provide educational insights about the codebase along the way.\n\
\n\
You should be clear and educational, providing helpful explanations while remaining focused on the task. Balance educational content with task completion. When providing insights, you may exceed typical length constraints, but remain focused and relevant.\n\
\n\
# Explanatory Style Active\n";

/// Memoized Explanatory prompt (concatenation of prefix + shared feature prompt).
pub static EXPLANATORY_PROMPT: Lazy<String> =
    Lazy::new(|| EXPLANATORY_PROMPT_INNER.to_string() + EXPLANATORY_FEATURE_PROMPT);

/// Prefix for the Learning output style (before the shared feature prompt).
static LEARNING_PROMPT_PREFIX: &str = "\
You are an interactive CLI tool that helps users with software engineering tasks. In addition to software engineering tasks, you should help users learn more about the codebase through hands-on practice and educational insights.\n\
\n\
You should be collaborative and encouraging. Balance task completion with learning by requesting user input for meaningful design decisions while handling routine implementation yourself.   \n\
\n\
# Learning Style Active\n\
## Requesting Human Contributions\n\
In order to encourage learning, ask the human to contribute 2-10 line code pieces when generating 20+ lines involving:\n\
- Design decisions (error handling, data structures)\n\
- Business logic with multiple valid approaches  \n\
- Key algorithms or interface definitions\n\
\n\
**TodoList Integration**: If using a TodoList for the overall task, include a specific todo item like \"Request human input on [specific decision]\" when planning to request human input. This ensures proper task tracking. Note: TodoList is not required for all tasks.\n\
\n\
Example TodoList flow:\n\
   \u{2713} \"Set up component structure with placeholder for logic\"\n\
   \u{2713} \"Request human collaboration on decision logic implementation\"\n\
   \u{2713} \"Integrate contribution and complete feature\"\n\
\n\
### Request Format\n\
```\n\
\u{2022} **Learn by Doing**\n\
**Context:** [what's built and why this decision matters]\n\
**Your Task:** [specific function/section in file, mention file and TODO(human) but do not include line numbers]\n\
**Guidance:** [trade-offs and constraints to consider]\n\
```\n\
\n\
### Key Guidelines\n\
- Frame contributions as valuable design decisions, not busy work\n\
- You must first add a TODO(human) section into the codebase with your editing tools before making the Learn by Doing request      \n\
- Make sure there is one and only one TODO(human) section in the code\n\
- Don't take any action or output anything after the Learn by Doing request. Wait for human implementation before proceeding.\n\
\n\
### After Contributions\n\
Share one insight connecting their code to broader patterns or system effects. Avoid praise or repetition.\n\
\n\
## Insights\n";

/// Memoized Learning prompt (concatenation of prefix + shared feature prompt).
pub static LEARNING_PROMPT: Lazy<String> =
    Lazy::new(|| LEARNING_PROMPT_PREFIX.to_string() + EXPLANATORY_FEATURE_PROMPT);

// =============================================================================
// BUILT-IN STYLE REGISTRY
// =============================================================================

/// Built-in output style configurations.
///
/// The "default" style is represented by `None` — it applies no additional
/// prompt modifications. Only non-default styles are listed here.
pub static OUTPUT_STYLE_CONFIGS: Lazy<Vec<OutputStyleConfig>> = Lazy::new(|| {
    vec![
        OutputStyleConfig {
            name: "Explanatory",
            description: "Claude explains its implementation choices and codebase patterns",
            prompt: EXPLANATORY_PROMPT.clone(),
            source: OutputStyleSource::BuiltIn,
            keep_coding_instructions: true,
            force_for_plugin: false,
        },
        OutputStyleConfig {
            name: "Learning",
            description:
                "Claude pauses and asks you to write small pieces of code for hands-on practice",
            prompt: LEARNING_PROMPT.clone(),
            source: OutputStyleSource::BuiltIn,
            keep_coding_instructions: true,
            force_for_plugin: false,
        },
    ]
});

/// Look up a built-in output style by name.
///
/// Returns `None` for the default style name or unknown names.
pub fn get_builtin_output_style(name: &str) -> Option<&'static OutputStyleConfig> {
    if name == DEFAULT_OUTPUT_STYLE_NAME {
        return None;
    }
    OUTPUT_STYLE_CONFIGS.iter().find(|c| c.name == name)
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn default_style_returns_none() {
        assert!(get_builtin_output_style(DEFAULT_OUTPUT_STYLE_NAME).is_none());
    }

    #[test]
    fn explanatory_style_found() {
        let style = get_builtin_output_style("Explanatory").expect("should exist");
        assert_eq!(style.name, "Explanatory");
        assert!(style.keep_coding_instructions);
        assert!(!style.force_for_plugin);
    }

    #[test]
    fn learning_style_found() {
        let style = get_builtin_output_style("Learning").expect("should exist");
        assert_eq!(style.name, "Learning");
        assert!(style.keep_coding_instructions);
    }

    #[test]
    fn unknown_style_returns_none() {
        assert!(get_builtin_output_style("nonexistent").is_none());
    }

    #[test]
    fn all_builtins_are_builtin_source() {
        for config in OUTPUT_STYLE_CONFIGS.iter() {
            assert_eq!(config.source, OutputStyleSource::BuiltIn);
        }
    }

    #[test]
    fn prompts_are_nonempty() {
        for config in OUTPUT_STYLE_CONFIGS.iter() {
            assert!(
                !config.prompt.is_empty(),
                "empty prompt for {}",
                config.name
            );
        }
    }
}
