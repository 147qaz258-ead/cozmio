//! External task trace — normalizes and validates event kinds
//! for external task / subagent transcript ingestion.
//!
//! Derived from the archived `executor_adapter.rs`. Only the
//! mechanical event-kind allowlist and normalization logic is kept.
//! No dispatch, no semantic routing, no task summary interpretation.

use serde::{Deserialize, Serialize};

/// Allowed event kinds for external task traces.
///
/// These are the only event kinds that can be written to an external
/// task transcript. Each kind describes a verifiable, mechanical fact
/// about what happened — not a semantic interpretation.
const ALLOWED_EVENT_KINDS: &[&str] = &[
    "assistant_message",
    "tool_call",
    "tool_result",
    "stdout",
    "stderr",
    "file_changed",
    "permission_requested",
    "error",
];

/// Forbidden semantic terms that must never appear in event kinds.
const FORBIDDEN_TERMS: &[&str] = &[
    "is_oscillating",
    "just_arrived",
    "last_switch_direction",
    "stuck",
    "task_stage",
    "user_intent",
    "importance",
    "urgency",
    "semantic",
];

/// A normalized external task event.
#[derive(Debug, Clone, Serialize, Deserialize, PartialEq, Eq)]
pub struct ExternalTaskEvent {
    pub event_kind: String,
    pub trace_id: Option<String>,
    pub session_id: Option<String>,
    pub source: String,
    pub timestamp: i64,
    pub content: Option<String>,
    pub transcript_ref: Option<String>,
}

/// Validate that an event kind is in the allowlist and does not
/// contain forbidden semantic terms.
pub fn validate_event_kind(event_kind: &str) -> Result<(), String> {
    let normalized = event_kind.trim();

    if !ALLOWED_EVENT_KINDS.contains(&normalized) {
        return Err(format!(
            "unsupported external task event kind: '{}'. Allowed: {:?}",
            normalized, ALLOWED_EVENT_KINDS
        ));
    }

    let lower = normalized.to_ascii_lowercase();
    for term in FORBIDDEN_TERMS {
        if lower.contains(term) {
            return Err(format!(
                "semantic term '{}' found in event kind '{}' — forbidden",
                term, normalized
            ));
        }
    }

    Ok(())
}

/// Normalize an event into a validated `ExternalTaskEvent`.
///
/// Returns `Err` if the event kind is not in the allowlist or
/// contains forbidden semantic terms.
pub fn normalize_event(
    event_kind: &str,
    trace_id: Option<&str>,
    session_id: Option<&str>,
    source: &str,
    content: Option<&str>,
    transcript_ref: Option<&str>,
) -> Result<ExternalTaskEvent, String> {
    validate_event_kind(event_kind)?;

    Ok(ExternalTaskEvent {
        event_kind: event_kind.trim().to_string(),
        trace_id: trace_id.map(str::to_string),
        session_id: session_id.map(str::to_string),
        source: source.to_string(),
        timestamp: chrono::Utc::now().timestamp(),
        content: content.map(str::to_string),
        transcript_ref: transcript_ref.map(str::to_string),
    })
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn validate_allowed_kinds() {
        for kind in ALLOWED_EVENT_KINDS {
            assert!(
                validate_event_kind(kind).is_ok(),
                "expected '{}' to be allowed",
                kind
            );
        }
    }

    #[test]
    fn validate_rejects_unknown_kind() {
        assert!(validate_event_kind("task_summary").is_err());
        assert!(validate_event_kind("decision").is_err());
        assert!(validate_event_kind("proposal").is_err());
    }

    #[test]
    fn validate_rejects_forbidden_semantic_terms() {
        // Even if somehow in the allowlist, forbidden terms should be caught
        assert!(validate_event_kind("stuck").is_err());
        assert!(validate_event_kind("task_stage").is_err());
        assert!(validate_event_kind("is_oscillating").is_err());
    }

    #[test]
    fn normalize_valid_event() {
        let event = normalize_event(
            "tool_call",
            Some("trace-123"),
            Some("sess-456"),
            "subagent_research",
            Some("grep_memory query=test"),
            Some("agents/sub/trace.jsonl"),
        );
        assert!(event.is_ok());
        let event = event.unwrap();
        assert_eq!(event.event_kind, "tool_call");
        assert_eq!(event.trace_id.as_deref(), Some("trace-123"));
        assert_eq!(event.source, "subagent_research");
        assert!(event.timestamp > 0);
    }

    #[test]
    fn normalize_rejects_invalid_kind() {
        let event = normalize_event(
            "semantic_analysis",
            None,
            None,
            "test",
            None,
            None,
        );
        assert!(event.is_err());
    }

    #[test]
    fn normalize_trims_whitespace() {
        let event = normalize_event(
            "  tool_result  ",
            None,
            None,
            "test",
            None,
            None,
        );
        assert!(event.is_ok());
        assert_eq!(event.unwrap().event_kind, "tool_result");
    }
}
