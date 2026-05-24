//! Evidence reference validator.
//!
//! Hard rule from spec §0 + §4.2: any md file written by Curator must contain
//! at least one `[frame_id:<ULID>]` or `[segment_id:<ULID>]` token. The validator
//! is purely a string-pattern check — it does NOT verify that the referenced
//! frame_id / segment_id actually exists in screen_memory storage. Existence
//! verification is deferred to Phase 2.5 (spec §0 keeps semantic judgement
//! with the model; here we only enforce the syntactic boundary).
//!
//! Format accepted (both ULID and any uppercase alphanumeric token of len ≥ 8):
//!   [frame_id:01HX7Z3K9P6V8N2Q4R5T6Y7U8W]
//!   [segment_id:01HX7Z3K9P6V8N2Q4R5T6Y7U8W]
//!
//! Whitespace around the colon is NOT permitted (keeps the pattern strict and
//! makes it easy for Curator to emit a canonical form).

use std::sync::OnceLock;

use regex::Regex;

static EVIDENCE_REF_RE: OnceLock<Regex> = OnceLock::new();

fn evidence_re() -> &'static Regex {
    EVIDENCE_REF_RE.get_or_init(|| {
        Regex::new(r"\[(?:frame_id|segment_id):[A-Z0-9]{8,}\]")
            .expect("evidence_ref regex compiles")
    })
}

#[derive(Debug, Clone, PartialEq, Eq)]
pub struct EvidenceRefError {
    pub reason: String,
}

impl std::fmt::Display for EvidenceRefError {
    fn fmt(&self, f: &mut std::fmt::Formatter<'_>) -> std::fmt::Result {
        write!(f, "evidence_ref violation: {}", self.reason)
    }
}

impl std::error::Error for EvidenceRefError {}

/// Count the number of `[frame_id:...]` and `[segment_id:...]` tokens in content.
pub fn count_evidence_refs(content: &str) -> usize {
    evidence_re().find_iter(content).count()
}

/// Enforce the hard rule: content must contain ≥1 evidence ref.
/// Returns Err with a clear, agent-readable reason on failure so the Curator
/// can self-correct on the next ReAct turn.
pub fn validate_content_has_evidence(content: &str) -> Result<(), EvidenceRefError> {
    if count_evidence_refs(content) == 0 {
        return Err(EvidenceRefError {
            reason:
                "content must contain at least one [frame_id:<ULID>] or [segment_id:<ULID>] token"
                    .to_string(),
        });
    }
    Ok(())
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn count_zero_on_empty_content() {
        assert_eq!(count_evidence_refs(""), 0);
        assert_eq!(count_evidence_refs("no refs here"), 0);
    }

    #[test]
    fn count_counts_frame_and_segment_refs() {
        let c =
            "see [frame_id:01HX7Z3K9P6V8N2Q4R5T6Y7U8W] and [segment_id:01HX7Z3K9P6V8N2Q4R5T6Y7U8X]";
        assert_eq!(count_evidence_refs(c), 2);
    }

    #[test]
    fn count_counts_multiple_same_kind() {
        let c = "[frame_id:AAAAAAAA] body [frame_id:BBBBBBBB] tail [frame_id:CCCCCCCC]";
        assert_eq!(count_evidence_refs(c), 3);
    }

    #[test]
    fn whitespace_around_colon_does_not_match() {
        // Strict format — prevents agent from emitting [frame_id : xxx]
        assert_eq!(count_evidence_refs("[frame_id: 01HX7Z3K9P6V8N2]"), 0);
        assert_eq!(count_evidence_refs("[frame_id :01HX7Z3K9P6V8N2]"), 0);
    }

    #[test]
    fn short_id_below_8_chars_does_not_match() {
        // Discourages obviously-fake IDs like [frame_id:X]
        assert_eq!(count_evidence_refs("[frame_id:ABC123]"), 0);
    }

    #[test]
    fn lowercase_id_does_not_match() {
        // ULIDs are uppercase; lowercase is a smell.
        assert_eq!(count_evidence_refs("[frame_id:abcdefgh12345678]"), 0);
    }

    #[test]
    fn unknown_kind_does_not_match() {
        // Only frame_id / segment_id are accepted.
        assert_eq!(count_evidence_refs("[fact_id:01HX7Z3K9P6V8N2]"), 0);
        assert_eq!(count_evidence_refs("[file:01HX7Z3K9P6V8N2]"), 0);
    }

    #[test]
    fn validate_ok_when_at_least_one_ref() {
        let c = "decision body [frame_id:01HX7Z3K9P6V8N2Q4R5T6Y7U8W]";
        assert!(validate_content_has_evidence(c).is_ok());
    }

    #[test]
    fn validate_err_on_zero_refs() {
        let err = validate_content_has_evidence("no refs at all").unwrap_err();
        assert!(err.reason.contains("at least one"));
        assert!(err.reason.contains("frame_id") || err.reason.contains("segment_id"));
    }

    #[test]
    fn validate_handles_realistic_curator_md() {
        let md = r#"# 用户决定使用 RK3588 硬件

用户在 2026-05-21 14:21 的会话中明确选择 RK3588 而非 Pi4。

**证据**：
- [frame_id:01HX7Z3K9P6V8N2Q4R5T6Y7U8W] @ 2026-05-21 14:21:35
- [segment_id:01HX7Z3K9P6V8N2Q4R5T6Y7U8X] @ 2026-05-21 14:25:00
"#;
        assert!(validate_content_has_evidence(md).is_ok());
        assert_eq!(count_evidence_refs(md), 2);
    }
}
