//! Permission result types and helpers.
//!
//! Re-exports the core permission decision/result types from `permission_types`
//! and provides the `get_rule_behavior_description` helper.
//!
//! Mirrors the original `PermissionResult.ts` which re-exported from
//! `src/types/permissions.ts` for backwards compatibility.

// Re-export all permission decision/result types from the canonical source.
pub use super::permission_types::{
    PermissionAllowDecision, PermissionAskDecision, PermissionDecision, PermissionDecisionReason,
    PermissionDenyDecision, PermissionMetadata, PermissionResult,
};

// ---------------------------------------------------------------------------
// Helper
// ---------------------------------------------------------------------------

/// Return a human-readable prose description for a rule behavior.
///
/// Maps `allow` -> "allowed", `deny` -> "denied", anything else (ask) ->
/// "asked for confirmation for".
pub fn get_rule_behavior_description(
    behavior: &super::permission_types::PermissionBehavior,
) -> &'static str {
    match behavior {
        super::permission_types::PermissionBehavior::Allow => "allowed",
        super::permission_types::PermissionBehavior::Deny => "denied",
        super::permission_types::PermissionBehavior::Ask => "asked for confirmation for",
    }
}

// ---------------------------------------------------------------------------
// PermissionResult facade (re-exported by mod.rs)
// ---------------------------------------------------------------------------

/// Facade struct re-exported as `PermissionResult` from the permissions module.
///
/// This provides a namespace matching the original TypeScript module shape
/// so that `pub use permission_result::PermissionResult` in `mod.rs` compiles.
/// The actual `PermissionResult` enum lives in `permission_types`.
pub struct PermissionResultFacade;

impl PermissionResultFacade {
    /// Return a human-readable prose description for a rule behavior.
    pub fn get_rule_behavior_description(
        behavior: &super::permission_types::PermissionBehavior,
    ) -> &'static str {
        get_rule_behavior_description(behavior)
    }
}
