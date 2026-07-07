//! Zod-equivalent schemas for permission updates.
//!
//! In the TypeScript codebase this file defined lazy Zod schemas for runtime
//! validation. In Rust, serde handles validation at the deserialization
//! boundary. This module re-exports the canonical types from
//! `permission_update_types` and `permission_types` and provides a
//! `validate_permission_update` function that mirrors the Zod safe-parse
//! pattern.
//!
//! Intentionally kept minimal with no complex dependencies so it can be safely
//! imported by hook types without creating circular dependencies.

// Re-export the canonical types for backwards compatibility.
pub use super::permission_update_types::ExternalPermissionMode;
pub use super::permission_update_types::PermissionBehavior;
pub use super::permission_update_types::PermissionRuleValue;
pub use super::permission_update_types::PermissionUpdate;
pub use super::permission_update_types::PermissionUpdateDestination;

// ---------------------------------------------------------------------------
// Validation helper (mirrors Zod safeParse)
// ---------------------------------------------------------------------------

/// Validate a JSON value as a `PermissionUpdate`.
///
/// Returns `Ok(PermissionUpdate)` if the value matches one of the
/// discriminated-union variants, or `Err` with a descriptive message
/// if validation fails. This is the Rust equivalent of
/// `permissionUpdateSchema.safeParse(input)`.
pub fn validate_permission_update(value: &serde_json::Value) -> Result<PermissionUpdate, String> {
    serde_json::from_value::<PermissionUpdate>(value.clone())
        .map_err(|e| format!("invalid PermissionUpdate: {}", e))
}

/// Validate a JSON value as a `PermissionUpdateDestination`.
pub fn validate_permission_update_destination(
    value: &serde_json::Value,
) -> Result<PermissionUpdateDestination, String> {
    serde_json::from_value::<PermissionUpdateDestination>(value.clone())
        .map_err(|e| format!("invalid PermissionUpdateDestination: {}", e))
}

// ---------------------------------------------------------------------------
// PermissionUpdateSchema facade (re-exported by mod.rs)
// ---------------------------------------------------------------------------

/// Facade struct re-exported as `PermissionUpdateSchema` from the permissions
/// module. Provides a namespace matching the original TypeScript module shape.
pub struct PermissionUpdateSchema;

impl PermissionUpdateSchema {
    /// Validate a JSON value as a `PermissionUpdate`.
    pub fn validate(value: &serde_json::Value) -> Result<PermissionUpdate, String> {
        validate_permission_update(value)
    }

    /// Validate a JSON value as a `PermissionUpdateDestination`.
    pub fn validate_destination(
        value: &serde_json::Value,
    ) -> Result<PermissionUpdateDestination, String> {
        validate_permission_update_destination(value)
    }
}
