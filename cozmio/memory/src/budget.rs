//! Token budget constants and estimation for the memory runtime.
//!
//! All size limits in the World Digestion Pipeline use estimated tokens
//! (chars / 3.5) rather than raw byte counts. This module provides the
//! single source of truth for thresholds, targets, and hard reject limits.
//!
//! Anchor: `docs/superpowers/plans/2026-06-01-stage1-11-world-digestion-pipeline-plan.md` RP-1

/// Chars per token divisor for estimation.
pub const TOKEN_CHARS_DIVISOR: f32 = 3.5;

// --- Packet buffer ---
/// When a packet buffer reaches this many estimated tokens, trigger digestion.
pub const PACKET_TRIGGER_TOKENS: u32 = 3_000;
/// Hard reject: single packet input above this is rejected.
pub const PACKET_HARD_REJECT_TOKENS: u32 = 3_600;

// --- Gold chunk ---
/// Target size for a model-written chunk after compression.
pub const GOLD_CHUNK_TARGET_TOKENS: u32 = 1_200;
/// Hard reject: chunk output above this is rejected (not truncated).
pub const GOLD_CHUNK_HARD_REJECT_TOKENS: u32 = 1_500;

// --- Branch ---
/// When a branch file reaches this many estimated tokens, trigger rewrite.
pub const BRANCH_TRIGGER_TOKENS: u32 = 3_000;
/// Target size for a model-rewritten branch.
pub const BRANCH_TARGET_TOKENS: u32 = 1_800;
/// Hard reject: branch output above this is rejected.
pub const BRANCH_HARD_REJECT_TOKENS: u32 = 2_200;

// --- Spine ---
/// When spine.md reaches this many estimated tokens, trigger refresh.
pub const SPINE_TRIGGER_TOKENS: u32 = 1_500;
/// Target size for a model-rewritten spine.
pub const SPINE_TARGET_TOKENS: u32 = 1_200;
/// Hard reject: spine output above this is rejected.
pub const SPINE_HARD_REJECT_TOKENS: u32 = 1_500;

// --- Model input ---
/// Hard reject: model input packet above this is too large.
pub const MODEL_INPUT_HARD_REJECT_TOKENS: u32 = 2_500;

/// Estimate token count for a text string.
/// Uses `ceil(chars / 3.5)` as the estimator.
pub fn estimate_tokens(text: &str) -> u32 {
    (text.len() as f32 / TOKEN_CHARS_DIVISOR).ceil() as u32
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn estimate_tokens_basic() {
        // 7 chars / 3.5 = 2 tokens
        assert_eq!(estimate_tokens("abcdefg"), 2);
    }

    #[test]
    fn estimate_tokens_empty() {
        assert_eq!(estimate_tokens(""), 0);
    }

    #[test]
    fn estimate_tokens_rounds_up() {
        // 4 chars / 3.5 ≈ 1.14 -> ceil = 2
        assert_eq!(estimate_tokens("abcd"), 2);
    }

    #[test]
    fn estimate_tokens_long_text() {
        let text = "a".repeat(10_500);
        // 10500 / 3.5 = 3000
        assert_eq!(estimate_tokens(&text), 3000);
    }

    #[test]
    fn packet_trigger_is_3000() {
        assert_eq!(PACKET_TRIGGER_TOKENS, 3_000);
    }

    #[test]
    fn branch_trigger_is_3000() {
        assert_eq!(BRANCH_TRIGGER_TOKENS, 3_000);
    }

    #[test]
    fn spine_trigger_is_1500() {
        assert_eq!(SPINE_TRIGGER_TOKENS, 1_500);
    }

    #[test]
    fn hard_rejects_are_above_targets() {
        assert!(PACKET_HARD_REJECT_TOKENS > PACKET_TRIGGER_TOKENS);
        assert!(GOLD_CHUNK_HARD_REJECT_TOKENS > GOLD_CHUNK_TARGET_TOKENS);
        assert!(BRANCH_HARD_REJECT_TOKENS > BRANCH_TARGET_TOKENS);
        assert!(SPINE_HARD_REJECT_TOKENS > SPINE_TRIGGER_TOKENS);
    }
}
