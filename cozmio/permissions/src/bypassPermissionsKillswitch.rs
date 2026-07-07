//! Bypass-permissions killswitch.
//!
//! Checks whether the `bypassPermissions` mode should be disabled based on
//! organization policy (Statsig gate or settings). Also provides the
//! auto-mode gate check that runs once per session.

use std::sync::{
    atomic::{AtomicBool, Ordering},
    Arc,
};

use serde::{Deserialize, Serialize};

use crate::PermissionMode;

// ---------------------------------------------------------------------------
// Permission update destination (re-declared for self-containment;
// canonical definition lives in PermissionUpdate.rs)
// ---------------------------------------------------------------------------

/// Where a permission update should be saved to.
#[derive(Debug, Clone, PartialEq, Eq, Hash, Serialize, Deserialize)]
#[serde(rename_all = "camelCase")]
pub enum PermissionUpdateDestination {
    UserSettings,
    ProjectSettings,
    LocalSettings,
    Session,
    CliArg,
}

/// External permission mode (subset of PermissionMode visible to SDK/settings).
#[derive(Debug, Clone, Copy, PartialEq, Eq, Hash, Serialize, Deserialize)]
#[serde(rename_all = "camelCase")]
pub enum ExternalPermissionMode {
    Default,
    Plan,
    AcceptEdits,
    BypassPermissions,
    DontAsk,
}

// ---------------------------------------------------------------------------
// Minimal permission context for killswitch operations
// ---------------------------------------------------------------------------

/// Rules organized by source, keyed by destination string.
pub type RulesBySource = std::collections::HashMap<String, Vec<String>>;

/// Additional working directory entry.
#[derive(Debug, Clone, Serialize, Deserialize)]
#[serde(rename_all = "camelCase")]
pub struct AdditionalWorkingDirectory {
    pub path: String,
    pub source: PermissionUpdateDestination,
}

/// Minimal permission context for killswitch operations.
#[derive(Debug, Clone, Default)]
pub struct ToolPermissionContext {
    pub mode: PermissionMode,
    pub always_allow_rules: RulesBySource,
    pub always_deny_rules: RulesBySource,
    pub always_ask_rules: RulesBySource,
    pub additional_working_directories:
        std::collections::HashMap<String, AdditionalWorkingDirectory>,
    pub is_bypass_permissions_mode_available: bool,
    pub is_auto_mode_available: bool,
    pub pre_plan_mode: Option<PermissionMode>,
    pub stripped_dangerous_rules: Option<RulesBySource>,
}

// ---------------------------------------------------------------------------
// Run-once guards (session-scoped)
// ---------------------------------------------------------------------------

/// Whether the bypass-permissions check has already run this session.
static BYPASS_PERMISSIONS_CHECK_RAN: AtomicBool = AtomicBool::new(false);

/// Whether the auto-mode gate check has already run this session.
static AUTO_MODE_CHECK_RAN: AtomicBool = AtomicBool::new(false);

// ---------------------------------------------------------------------------
// Bypass-permissions check
// ---------------------------------------------------------------------------

/// Reset the run-once flag for the bypass-permissions check.
/// Call this after `/login` so the gate check re-runs with the new org.
pub fn reset_bypass_permissions_check() {
    BYPASS_PERMISSIONS_CHECK_RAN.store(false, Ordering::SeqCst);
}

/// Check if bypassPermissions should be disabled and update the context.
///
/// This runs only once per session. Subsequent calls are no-ops unless
/// `reset_bypass_permissions_check()` is called.
///
/// The `should_disable_fn` closure is an async-compatible check that the
/// caller provides (e.g., reading a Statsig gate). This keeps this module
/// free of direct Statsig / GrowthBook dependencies.
///
/// Returns `Some(updated_context)` if the context was modified, `None`
/// otherwise.
pub async fn check_and_disable_bypass_permissions_if_needed(
    ctx: &ToolPermissionContext,
    should_disable_fn: impl FnOnce() -> bool,
) -> Option<ToolPermissionContext> {
    // Only run once per session
    if BYPASS_PERMISSIONS_CHECK_RAN.load(Ordering::SeqCst) {
        return None;
    }
    BYPASS_PERMISSIONS_CHECK_RAN.store(true, Ordering::SeqCst);

    if !ctx.is_bypass_permissions_mode_available {
        return None;
    }

    let should_disable = should_disable_fn();
    if !should_disable {
        return None;
    }

    Some(create_disabled_bypass_permissions_context(ctx))
}

/// Creates an updated context with bypassPermissions disabled.
///
/// If the current mode is `BypassPermissions`, it is downgraded to `Default`.
pub fn create_disabled_bypass_permissions_context(
    ctx: &ToolPermissionContext,
) -> ToolPermissionContext {
    let mut updated = ctx.clone();
    if ctx.mode == PermissionMode::BypassPermissions {
        updated.mode = PermissionMode::Default;
    }
    updated.is_bypass_permissions_mode_available = false;
    updated
}

// ---------------------------------------------------------------------------
// Auto-mode gate check
// ---------------------------------------------------------------------------

/// Reset the run-once flag for the auto-mode gate check.
/// Call this after `/login` so the gate check re-runs with the new org.
pub fn reset_auto_mode_gate_check() {
    AUTO_MODE_CHECK_RAN.store(false, Ordering::SeqCst);
}

/// Result of verifying auto-mode gate access.
pub struct AutoModeGateCheckResult {
    /// Transform function that applies the gate result to a fresh context.
    /// Takes the current context and returns the updated context.
    /// This is a function rather than a pre-computed context so that it can
    /// be applied inside a state-update closure against the CURRENT context
    /// (not a stale snapshot captured before the async gate check).
    pub update_context: Arc<dyn Fn(&ToolPermissionContext) -> ToolPermissionContext + Send + Sync>,
    /// Optional notification to show the user.
    pub notification: Option<String>,
}

impl std::fmt::Debug for AutoModeGateCheckResult {
    fn fmt(&self, f: &mut std::fmt::Formatter<'_>) -> std::fmt::Result {
        f.debug_struct("AutoModeGateCheckResult")
            .field("update_context", &"<closure>")
            .field("notification", &self.notification)
            .finish()
    }
}

impl Clone for AutoModeGateCheckResult {
    fn clone(&self) -> Self {
        Self {
            update_context: Arc::clone(&self.update_context),
            notification: self.notification.clone(),
        }
    }
}

/// Reason auto mode is unavailable.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum AutoModeUnavailableReason {
    /// Disabled by user/organization settings.
    Settings,
    /// Circuit breaker triggered (GrowthBook `enabled === 'disabled'`).
    CircuitBreaker,
    /// Current model does not support auto mode.
    Model,
}

/// Returns a human-readable notification for why auto mode is unavailable.
pub fn get_auto_mode_unavailable_notification(reason: AutoModeUnavailableReason) -> String {
    let base = match reason {
        AutoModeUnavailableReason::Settings => "auto mode disabled by settings",
        AutoModeUnavailableReason::CircuitBreaker => "auto mode is unavailable for your plan",
        AutoModeUnavailableReason::Model => "auto mode unavailable for this model",
    };
    base.to_string()
}

/// Check if auto mode should be disabled and update the context.
///
/// This runs only once per session (unless `reset_auto_mode_gate_check()`
/// is called). Returns `Some((updated_context, notification))` if the
/// context was modified, `None` otherwise.
///
/// The `verify_fn` closure is provided by the caller and contains the
/// actual gate-check logic (GrowthBook reads, model checks, etc.).
/// It returns an optional notification string.
pub async fn check_and_disable_auto_mode_if_needed(
    ctx: &ToolPermissionContext,
    verify_fn: impl FnOnce(&ToolPermissionContext) -> Option<(ToolPermissionContext, Option<String>)>,
) -> Option<(ToolPermissionContext, Option<String>)> {
    if AUTO_MODE_CHECK_RAN.load(Ordering::SeqCst) {
        return None;
    }
    AUTO_MODE_CHECK_RAN.store(true, Ordering::SeqCst);

    verify_fn(ctx)
}

// ---------------------------------------------------------------------------
// Synchronous checks
// ---------------------------------------------------------------------------

/// Checks if bypassPermissions mode is currently disabled by gate or settings.
///
/// The `is_disabled_fn` closure is provided by the caller and contains the
/// actual check logic (cached Statsig reads, settings reads, etc.).
pub fn is_bypass_permissions_mode_disabled(is_disabled_fn: impl Fn() -> bool) -> bool {
    is_disabled_fn()
}

/// Asynchronously checks if bypassPermissions should be disabled based on
/// a remote gate and returns an updated context if needed.
///
/// The `should_disable_fn` closure should perform the actual async gate check.
/// If it returns `true`, bypass permissions are disabled.
pub async fn check_and_disable_bypass_permissions(
    ctx: &ToolPermissionContext,
    should_disable_fn: impl FnOnce() -> bool,
) -> Option<ToolPermissionContext> {
    if !ctx.is_bypass_permissions_mode_available {
        return None;
    }

    let should_disable = should_disable_fn();
    if !should_disable {
        return None;
    }

    // Gate is enabled, need to disable bypassPermissions mode.
    // In the original TypeScript this triggers a graceful shutdown.
    // In this Rust port, we return the updated context and let the
    // caller decide how to handle it (shutdown, notification, etc.).
    Some(create_disabled_bypass_permissions_context(ctx))
}

// ---------------------------------------------------------------------------
// Tests
// ---------------------------------------------------------------------------

#[cfg(test)]
mod tests {
    use super::*;

    fn make_context(mode: PermissionMode, bypass_available: bool) -> ToolPermissionContext {
        let mut ctx = ToolPermissionContext::default();
        ctx.mode = mode;
        ctx.is_bypass_permissions_mode_available = bypass_available;
        ctx
    }

    #[test]
    fn test_create_disabled_context_default_mode() {
        let ctx = make_context(PermissionMode::Default, true);
        let updated = create_disabled_bypass_permissions_context(&ctx);
        assert!(!updated.is_bypass_permissions_mode_available);
        assert_eq!(updated.mode, PermissionMode::Default);
    }

    #[test]
    fn test_create_disabled_context_bypass_mode() {
        let ctx = make_context(PermissionMode::BypassPermissions, true);
        let updated = create_disabled_bypass_permissions_context(&ctx);
        assert!(!updated.is_bypass_permissions_mode_available);
        assert_eq!(updated.mode, PermissionMode::Default);
    }

    #[test]
    fn test_create_disabled_context_already_disabled() {
        let ctx = make_context(PermissionMode::Default, false);
        let updated = create_disabled_bypass_permissions_context(&ctx);
        assert!(!updated.is_bypass_permissions_mode_available);
    }

    #[test]
    fn test_auto_mode_unavailable_notification() {
        assert_eq!(
            get_auto_mode_unavailable_notification(AutoModeUnavailableReason::Settings),
            "auto mode disabled by settings"
        );
        assert_eq!(
            get_auto_mode_unavailable_notification(AutoModeUnavailableReason::CircuitBreaker),
            "auto mode is unavailable for your plan"
        );
        assert_eq!(
            get_auto_mode_unavailable_notification(AutoModeUnavailableReason::Model),
            "auto mode unavailable for this model"
        );
    }

    #[tokio::test]
    async fn test_check_and_disable_bypass_runs_once() {
        // Reset before test
        BYPASS_PERMISSIONS_CHECK_RAN.store(false, Ordering::SeqCst);

        let ctx = make_context(PermissionMode::Default, true);

        // First call should run
        let result = check_and_disable_bypass_permissions_if_needed(&ctx, || true).await;
        assert!(result.is_some());

        // Second call should be a no-op
        let result = check_and_disable_bypass_permissions_if_needed(&ctx, || true).await;
        assert!(result.is_none());

        // Reset and try again
        reset_bypass_permissions_check();
        let result = check_and_disable_bypass_permissions_if_needed(&ctx, || true).await;
        assert!(result.is_some());
    }

    #[tokio::test]
    async fn test_check_no_disable_when_not_available() {
        BYPASS_PERMISSIONS_CHECK_RAN.store(false, Ordering::SeqCst);
        let ctx = make_context(PermissionMode::Default, false);
        let result = check_and_disable_bypass_permissions_if_needed(&ctx, || true).await;
        assert!(result.is_none());
    }

    #[tokio::test]
    async fn test_check_no_disable_when_gate_is_false() {
        BYPASS_PERMISSIONS_CHECK_RAN.store(false, Ordering::SeqCst);
        let ctx = make_context(PermissionMode::Default, true);
        let result = check_and_disable_bypass_permissions_if_needed(&ctx, || false).await;
        assert!(result.is_none());
    }
}
