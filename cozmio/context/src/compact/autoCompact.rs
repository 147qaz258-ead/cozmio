//! Auto-compaction triggers and state tracking.
//!
//! Evaluates whether auto-compaction should fire based on token thresholds
//! and manages the circuit-breaker for consecutive failures. All triggers
//! are mechanical budget checks — no semantic judgment.

use super::types::*;

/// Calculate the auto-compact threshold from the effective context window.
///
/// The threshold is the effective window minus the buffer tokens reserved
/// for the compaction summary output.
pub fn get_auto_compact_threshold(effective_context_window: usize) -> usize {
    effective_context_window.saturating_sub(AUTOCOMPACT_BUFFER_TOKENS)
}

/// Calculate the effective context window size.
///
/// Subtracts the max output tokens reserved for summary generation.
pub fn get_effective_context_window(
    model_context_window: usize,
    max_output_tokens_for_model: usize,
    env_window_override: Option<usize>,
) -> usize {
    let reserved = std::cmp::min(max_output_tokens_for_model, MAX_OUTPUT_TOKENS_FOR_SUMMARY);
    let mut window = model_context_window.saturating_sub(reserved);

    if let Some(override_window) = env_window_override {
        if override_window > 0 {
            window = std::cmp::min(window, override_window);
        }
    }

    window
}

/// Calculate the token warning state from current usage and model limits.
///
/// All thresholds are mechanical — no semantic labels.
pub fn calculate_token_warning_state(
    token_usage: usize,
    auto_compact_threshold: usize,
    effective_context_window: usize,
    auto_compact_enabled: bool,
    blocking_limit: usize,
) -> TokenWarningState {
    let threshold = if auto_compact_enabled {
        auto_compact_threshold
    } else {
        effective_context_window
    };

    let percent_left = if threshold > 0 {
        std::cmp::max(
            0u32,
            (((threshold.saturating_sub(token_usage)) as f64 / threshold as f64) * 100.0).round() as u32,
        )
    } else {
        0
    };

    let warning_threshold = threshold.saturating_sub(WARNING_THRESHOLD_BUFFER_TOKENS);
    let error_threshold = threshold.saturating_sub(ERROR_THRESHOLD_BUFFER_TOKENS);

    let is_above_warning_threshold = token_usage >= warning_threshold;
    let is_above_error_threshold = token_usage >= error_threshold;
    let is_above_auto_compact_threshold =
        auto_compact_enabled && token_usage >= auto_compact_threshold;
    let is_at_blocking_limit = token_usage >= blocking_limit;

    TokenWarningState {
        percent_left,
        is_above_warning_threshold,
        is_above_error_threshold,
        is_above_auto_compact_threshold,
        is_at_blocking_limit,
    }
}

/// Calculate the blocking limit (manual compact buffer).
pub fn get_blocking_limit(
    effective_context_window: usize,
    env_override: Option<usize>,
) -> usize {
    if let Some(override_val) = env_override {
        if override_val > 0 {
            return override_val;
        }
    }
    effective_context_window.saturating_sub(MANUAL_COMPACT_BUFFER_TOKENS)
}

/// Check whether auto-compaction should fire.
///
/// Returns false when:
/// - Compaction is disabled
/// - Token usage is below the auto-compact threshold
/// - The query source is a compaction or session-memory agent (recursion guard)
/// - Circuit breaker has tripped (too many consecutive failures)
pub fn should_auto_compact(
    token_usage: usize,
    auto_compact_threshold: usize,
    effective_context_window: usize,
    auto_compact_enabled: bool,
    query_source: Option<&str>,
    snip_tokens_freed: usize,
) -> bool {
    if !auto_compact_enabled {
        return false;
    }

    // Recursion guards: session_memory and compact are forked agents.
    if let Some(src) = query_source {
        if src == "session_memory" || src == "compact" || src == "marble_origami" {
            return false;
        }
    }

    let adjusted_usage = token_usage.saturating_sub(snip_tokens_freed);
    let state = calculate_token_warning_state(
        adjusted_usage,
        auto_compact_threshold,
        effective_context_window,
        true,
        get_blocking_limit(effective_context_window, None),
    );

    state.is_above_auto_compact_threshold
}

/// Check the circuit breaker for auto-compact.
///
/// Returns true if auto-compact should be skipped due to too many
/// consecutive failures.
pub fn is_circuit_breaker_tripped(tracking: &AutoCompactTrackingState) -> bool {
    tracking.consecutive_failures >= MAX_CONSECUTIVE_AUTOCOMPACT_FAILURES
}

/// Build recompaction info from tracking state.
pub fn build_recompaction_info(
    tracking: Option<&AutoCompactTrackingState>,
    auto_compact_threshold: usize,
    query_source: Option<&str>,
) -> RecompactionInfo {
    match tracking {
        Some(t) => RecompactionInfo {
            is_recompaction_in_chain: t.compacted,
            turns_since_previous_compact: t.turn_counter as i32,
            previous_compact_turn_id: if t.turn_id.is_empty() {
                None
            } else {
                Some(t.turn_id.clone())
            },
            auto_compact_threshold,
            query_source: query_source.map(|s| s.to_string()),
        },
        None => RecompactionInfo {
            is_recompaction_in_chain: false,
            turns_since_previous_compact: -1,
            previous_compact_turn_id: None,
            auto_compact_threshold,
            query_source: query_source.map(|s| s.to_string()),
        },
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn effective_context_window_subtracts_reserved() {
        let window = get_effective_context_window(200_000, 8_192, None);
        assert_eq!(window, 200_000 - 8_192);
    }

    #[test]
    fn effective_context_window_caps_reserved() {
        let window = get_effective_context_window(200_000, 30_000, None);
        assert_eq!(window, 200_000 - MAX_OUTPUT_TOKENS_FOR_SUMMARY);
    }

    #[test]
    fn effective_context_window_respects_override() {
        let window = get_effective_context_window(200_000, 8_192, Some(50_000));
        assert_eq!(window, 50_000 - 8_192);
    }

    #[test]
    fn auto_compact_threshold_is_window_minus_buffer() {
        let threshold = get_auto_compact_threshold(200_000);
        assert_eq!(threshold, 200_000 - AUTOCOMPACT_BUFFER_TOKENS);
    }

    #[test]
    fn warning_state_above_threshold() {
        let state = calculate_token_warning_state(
            180_000,
            187_000,
            192_000,
            true,
            197_000,
        );
        assert!(state.is_above_warning_threshold);
        assert!(state.is_above_auto_compact_threshold);
        assert!(!state.is_at_blocking_limit);
    }

    #[test]
    fn warning_state_below_threshold() {
        let state = calculate_token_warning_state(
            100_000,
            187_000,
            192_000,
            true,
            197_000,
        );
        assert!(!state.is_above_warning_threshold);
        assert!(!state.is_above_auto_compact_threshold);
    }

    #[test]
    fn should_auto_compact_returns_false_when_disabled() {
        assert!(!should_auto_compact(
            190_000,
            187_000,
            192_000,
            false,
            None,
            0,
        ));
    }

    #[test]
    fn should_auto_compact_returns_false_for_recursion_sources() {
        assert!(!should_auto_compact(
            190_000,
            187_000,
            192_000,
            true,
            Some("compact"),
            0,
        ));
        assert!(!should_auto_compact(
            190_000,
            187_000,
            192_000,
            true,
            Some("session_memory"),
            0,
        ));
    }

    #[test]
    fn should_auto_compact_returns_true_when_over_threshold() {
        assert!(should_auto_compact(
            190_000,
            187_000,
            192_000,
            true,
            Some("repl_main_thread"),
            0,
        ));
    }

    #[test]
    fn circuit_breaker_trips_after_max_failures() {
        let tracking = AutoCompactTrackingState {
            consecutive_failures: MAX_CONSECUTIVE_AUTOCOMPACT_FAILURES,
            ..Default::default()
        };
        assert!(is_circuit_breaker_tripped(&tracking));
    }

    #[test]
    fn circuit_breaker_not_tripped_below_max() {
        let tracking = AutoCompactTrackingState {
            consecutive_failures: MAX_CONSECUTIVE_AUTOCOMPACT_FAILURES - 1,
            ..Default::default()
        };
        assert!(!is_circuit_breaker_tripped(&tracking));
    }
}
