//! Constants related to tool result size limits.
//!
//! Adapted from Claude Code's toolLimits.ts. These constants govern
//! how large tool results can grow before they are persisted to disk
//! and replaced with file-path previews.

/// Default maximum size in characters for tool results before they get persisted
/// to disk. When exceeded, the result is saved to a file and the model receives
/// a preview with the file path instead of the full content.
///
/// Individual tools may declare a lower `max_result_size_chars`, but this constant
/// acts as a system-wide cap regardless of what tools declare.
pub const DEFAULT_MAX_RESULT_SIZE_CHARS: usize = 50_000;

/// Maximum size for tool results in tokens.
/// Based on analysis of tool result sizes, this is a reasonable upper bound
/// to prevent excessively large tool results from consuming too much context.
///
/// Approximately 400KB of text (assuming ~4 bytes per token).
pub const MAX_TOOL_RESULT_TOKENS: usize = 100_000;

/// Bytes per token estimate for calculating token count from byte size.
/// This is a conservative estimate — actual token count may vary.
pub const BYTES_PER_TOKEN: usize = 4;

/// Maximum size for tool results in bytes (derived from token limit).
pub const MAX_TOOL_RESULT_BYTES: usize = MAX_TOOL_RESULT_TOKENS * BYTES_PER_TOKEN;

/// Default maximum aggregate size in characters for tool_result blocks within
/// a SINGLE user message (one turn's batch of parallel tool results). When a
/// message's blocks together exceed this, the largest blocks in that message
/// are persisted to disk and replaced with previews until under budget.
///
/// Messages are evaluated independently — a 150K result in one turn and a
/// 150K result in the next are both untouched.
///
/// This prevents N parallel tools from each hitting the per-tool max and
/// collectively producing e.g. 10 x 40K = 400K in one turn's user message.
pub const MAX_TOOL_RESULTS_PER_MESSAGE_CHARS: usize = 200_000;

/// Maximum character length for tool summary strings in compact views.
/// Used by tool-use summary implementations to truncate long inputs
/// for display in grouped agent rendering.
pub const TOOL_SUMMARY_MAX_LENGTH: usize = 50;

// =============================================================================
// Shell / Bash output limits
// =============================================================================

/// Upper limit for shell output length (150KB).
pub const BASH_MAX_OUTPUT_UPPER_LIMIT: usize = 150_000;

/// Default maximum output length for shell commands (30KB).
pub const BASH_MAX_OUTPUT_DEFAULT: usize = 30_000;

// =============================================================================
// Inline result thresholds
// =============================================================================

/// Maximum inline tool result characters before persisting to disk.
/// Individual tools may use tighter limits.
pub const MAX_INLINE_RESULT_CHARS: usize = 10_000;

/// Maximum inline web fetch content characters before persisting to disk.
pub const MAX_INLINE_WEB_CHARS: usize = 50_000;

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn max_tool_result_bytes_is_derived() {
        assert_eq!(MAX_TOOL_RESULT_BYTES, 400_000);
        assert_eq!(
            MAX_TOOL_RESULT_BYTES,
            MAX_TOOL_RESULT_TOKENS * BYTES_PER_TOKEN
        );
    }

    #[test]
    fn per_message_exceeds_per_tool() {
        assert!(
            MAX_TOOL_RESULTS_PER_MESSAGE_CHARS > DEFAULT_MAX_RESULT_SIZE_CHARS,
            "per-message budget should exceed per-tool limit"
        );
    }

    #[test]
    fn summary_max_length_is_reasonable() {
        assert!(TOOL_SUMMARY_MAX_LENGTH > 0);
        assert!(TOOL_SUMMARY_MAX_LENGTH <= 100);
    }

    #[test]
    fn bash_output_limits_are_valid() {
        assert!(BASH_MAX_OUTPUT_UPPER_LIMIT > BASH_MAX_OUTPUT_DEFAULT);
    }

    #[test]
    fn inline_limits_are_valid() {
        assert!(MAX_INLINE_WEB_CHARS > MAX_INLINE_RESULT_CHARS);
    }
}
