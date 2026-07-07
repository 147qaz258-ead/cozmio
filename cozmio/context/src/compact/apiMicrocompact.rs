//! API-based microcompact — context management strategies for the Anthropic API.
//!
//! Builds the `context_management` configuration object that tells the API
//! to clear tool results and/or thinking blocks when token thresholds are
//! exceeded. This is the server-side equivalent of client-side microcompact.
//!
//! Translated from the TS reference `apiMicrocompact.rs`.

use super::types::*;

/// Default values for context management strategies.
/// Match client-side microcompact token values.
const DEFAULT_MAX_INPUT_TOKENS: usize = 180_000;
const DEFAULT_TARGET_INPUT_TOKENS: usize = 40_000;

/// Tool names whose results can be content-cleared.
const TOOLS_CLEARABLE_RESULTS: &[&str] = &[
    "Bash", "Glob", "Grep", "Read", "WebFetch", "WebSearch",
];

/// Tool names whose tool_use blocks can be cleared (but keep results).
const TOOLS_CLEARABLE_USES: &[&str] = &[
    "Edit", "Write", "NotebookEdit",
];

/// Options for building API context management configuration.
#[derive(Debug, Clone, Default)]
pub struct ApiMicrocompactOptions {
    pub has_thinking: bool,
    pub is_redact_thinking_active: bool,
    pub clear_all_thinking: bool,
    pub use_clear_tool_results: bool,
    pub use_clear_tool_uses: bool,
    pub max_input_tokens: Option<usize>,
    pub target_input_tokens: Option<usize>,
}

/// Build the API context management configuration.
///
/// Returns `None` when no strategies apply (nothing to clear).
pub fn get_api_context_management(opts: &ApiMicrocompactOptions) -> Option<ContextManagementConfig> {
    let mut strategies: Vec<ContextEditStrategy> = Vec::new();

    // Preserve thinking blocks in previous assistant turns.
    // Skip when redact-thinking is active (redacted blocks have no visible content).
    if opts.has_thinking && !opts.is_redact_thinking_active {
        strategies.push(ContextEditStrategy::ClearThinking {
            keep: if opts.clear_all_thinking {
                ThinkingKeep::Turns { value: 1 }
            } else {
                ThinkingKeep::All("all".to_string())
            },
        });
    }

    let max_input = opts.max_input_tokens.unwrap_or(DEFAULT_MAX_INPUT_TOKENS);
    let target_input = opts.target_input_tokens.unwrap_or(DEFAULT_TARGET_INPUT_TOKENS);

    if opts.use_clear_tool_results {
        strategies.push(ContextEditStrategy::ClearToolUses {
            trigger: Some(InputTokenTrigger {
                trigger_type: "input_tokens".to_string(),
                value: max_input,
            }),
            keep: None,
            clear_tool_inputs: Some(ClearToolInputs::List(
                TOOLS_CLEARABLE_RESULTS.iter().map(|s| s.to_string()).collect(),
            )),
            exclude_tools: None,
            clear_at_least: Some(InputTokenTrigger {
                trigger_type: "input_tokens".to_string(),
                value: max_input.saturating_sub(target_input),
            }),
        });
    }

    if opts.use_clear_tool_uses {
        strategies.push(ContextEditStrategy::ClearToolUses {
            trigger: Some(InputTokenTrigger {
                trigger_type: "input_tokens".to_string(),
                value: max_input,
            }),
            keep: None,
            clear_tool_inputs: None,
            exclude_tools: Some(
                TOOLS_CLEARABLE_USES.iter().map(|s| s.to_string()).collect(),
            ),
            clear_at_least: Some(InputTokenTrigger {
                trigger_type: "input_tokens".to_string(),
                value: max_input.saturating_sub(target_input),
            }),
        });
    }

    if strategies.is_empty() {
        None
    } else {
        Some(ContextManagementConfig { edits: strategies })
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn no_strategies_when_nothing_enabled() {
        let opts = ApiMicrocompactOptions::default();
        assert!(get_api_context_management(&opts).is_none());
    }

    #[test]
    fn thinking_strategy_when_has_thinking() {
        let opts = ApiMicrocompactOptions {
            has_thinking: true,
            ..Default::default()
        };
        let config = get_api_context_management(&opts).unwrap();
        assert_eq!(config.edits.len(), 1);
        assert!(matches!(config.edits[0], ContextEditStrategy::ClearThinking { .. }));
    }

    #[test]
    fn thinking_strategy_clear_all() {
        let opts = ApiMicrocompactOptions {
            has_thinking: true,
            clear_all_thinking: true,
            ..Default::default()
        };
        let config = get_api_context_management(&opts).unwrap();
        if let ContextEditStrategy::ClearThinking { keep: ThinkingKeep::Turns { value } } = &config.edits[0] {
            assert_eq!(*value, 1);
        } else {
            panic!("Expected ClearThinking with Turns(1)");
        }
    }

    #[test]
    fn thinking_skipped_when_redacted() {
        let opts = ApiMicrocompactOptions {
            has_thinking: true,
            is_redact_thinking_active: true,
            ..Default::default()
        };
        assert!(get_api_context_management(&opts).is_none());
    }

    #[test]
    fn clear_tool_results_strategy() {
        let opts = ApiMicrocompactOptions {
            use_clear_tool_results: true,
            ..Default::default()
        };
        let config = get_api_context_management(&opts).unwrap();
        assert!(config.edits.iter().any(|e| matches!(
            e,
            ContextEditStrategy::ClearToolUses { .. }
        )));
    }

    #[test]
    fn clear_tool_uses_strategy() {
        let opts = ApiMicrocompactOptions {
            use_clear_tool_uses: true,
            ..Default::default()
        };
        let config = get_api_context_management(&opts).unwrap();
        assert!(config.edits.iter().any(|e| matches!(
            e,
            ContextEditStrategy::ClearToolUses { .. }
        )));
    }

    #[test]
    fn custom_token_thresholds() {
        let opts = ApiMicrocompactOptions {
            use_clear_tool_results: true,
            max_input_tokens: Some(100_000),
            target_input_tokens: Some(20_000),
            ..Default::default()
        };
        let config = get_api_context_management(&opts).unwrap();
        if let ContextEditStrategy::ClearToolUses { trigger, clear_at_least, .. } = &config.edits[0] {
            assert_eq!(trigger.as_ref().unwrap().value, 100_000);
            assert_eq!(clear_at_least.as_ref().unwrap().value, 80_000);
        }
    }
}
