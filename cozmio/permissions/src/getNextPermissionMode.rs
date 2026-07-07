//! Determines the next permission mode when cycling with Shift+Tab.
//!
//! Ported from `getNextPermissionMode.ts`. The core `get_next_permission_mode`
//! function decides which mode follows the current one, while
//! `cycle_permission_mode` also applies any context transitions needed
//! (e.g. stripping dangerous permissions when entering auto mode).

use crate::PermissionMode;

// ---------------------------------------------------------------------------
// Tool permission context
// ---------------------------------------------------------------------------

/// Context carrying the current permission mode and availability flags.
///
/// Mirrors the fields from the original `ToolPermissionContext` that are
/// needed for mode cycling decisions.
#[derive(Debug, Clone)]
pub struct ToolPermissionContext {
    /// Currently active permission mode.
    pub mode: PermissionMode,
    /// Whether auto mode was available at startup (set by `verifyAutoModeGateAccess`).
    pub is_auto_mode_available: bool,
    /// Whether `--dangerously-skip-permissions` was passed.
    pub is_bypass_permissions_mode_available: bool,
    /// `USER_TYPE` env var (e.g. `"ant"`). `None` when unset.
    pub user_type: Option<String>,
}

// ---------------------------------------------------------------------------
// Runtime feature flag
// ---------------------------------------------------------------------------

/// Returns whether the `TRANSCRIPT_CLASSIFIER` feature is enabled at runtime.
///
/// Defaults to `false`. In the original TypeScript this was `feature('TRANSCRIPT_CLASSIFIER')`,
/// a runtime flag read from a bundle config. We keep it as a runtime check so that
/// the flag can be toggled without recompiling.
fn is_transcript_classifier_enabled() -> bool {
    // TODO: connect to a runtime config source (env var, config file, or
    // feature-flag service) once the infrastructure is in place.
    false
}

// ---------------------------------------------------------------------------
// Stubs for permissionSetup functions not yet translated
// ---------------------------------------------------------------------------

/// Returns `true` when the auto-mode gate is open (circuit breaker not
/// active, settings not disabled, model supports it).
///
/// TODO: connect to the `permissionSetup` module when it gets translated.
/// The real implementation checks `AutoModeState::is_auto_mode_circuitbroken()`,
/// settings, and model support.
fn is_auto_mode_gate_enabled() -> bool {
    false
}

/// Returns a human-readable reason why auto mode is unavailable, or an empty
/// string when auto mode *is* available.
///
/// TODO: connect to the `permissionSetup` module when it gets translated.
/// The real implementation returns one of `"settings"`, `"circuit-breaker"`,
/// or `"model"`.
fn get_auto_mode_unavailable_reason() -> String {
    String::new()
}

/// Applies side-effects when transitioning between permission modes
/// (e.g. stripping dangerous permissions on auto-mode entry).
///
/// TODO: connect to the `permissionSetup` module when it gets translated.
/// The real implementation handles plan-mode enter/exit attachments,
/// auto-mode activation/deactivation, and dangerous-permission stripping.
fn transition_permission_mode(
    _from_mode: &PermissionMode,
    _to_mode: &PermissionMode,
    ctx: ToolPermissionContext,
) -> ToolPermissionContext {
    ctx
}

// ---------------------------------------------------------------------------
// Core logic
// ---------------------------------------------------------------------------

/// Checks both the cached `is_auto_mode_available` (set at startup by
/// `verifyAutoModeGateAccess`) and the live `is_auto_mode_gate_enabled()`.
///
/// These can diverge if the circuit breaker or settings change mid-session.
/// The live check prevents `transition_permission_mode` from failing, which
/// would silently crash the shift+tab handler and leave the user stuck at
/// the current mode.
fn can_cycle_to_auto(ctx: &ToolPermissionContext) -> bool {
    if !is_transcript_classifier_enabled() {
        return false;
    }

    let gate_enabled = is_auto_mode_gate_enabled();
    let can = ctx.is_auto_mode_available && gate_enabled;

    if !can {
        tracing::debug!(
            is_auto_mode_available = ctx.is_auto_mode_available,
            is_auto_mode_gate_enabled = gate_enabled,
            reason = %get_auto_mode_unavailable_reason(),
            "[auto-mode] can_cycle_to_auto=false"
        );
    }

    can
}

/// Determines the next permission mode when cycling through modes with
/// Shift+Tab.
///
/// The cycle order depends on `USER_TYPE`:
/// - **Default user**: `Default` -> `AcceptEdits` -> `Plan` -> (`BypassPermissions` | `Auto`) -> `Default`
/// - **Ant user** (`USER_TYPE=ant`): `Default` -> (`BypassPermissions` | `Auto`) -> `Default`
///   (ants skip `AcceptEdits` and `Plan`; auto mode replaces them)
pub fn get_next_permission_mode(
    ctx: &ToolPermissionContext,
    _team_context: Option<&TeamContext>,
) -> PermissionMode {
    match ctx.mode {
        PermissionMode::Default => {
            // Ants skip acceptEdits and plan — auto mode replaces them
            if ctx.user_type.as_deref() == Some("ant") {
                if ctx.is_bypass_permissions_mode_available {
                    return PermissionMode::BypassPermissions;
                }
                if can_cycle_to_auto(ctx) {
                    return PermissionMode::Auto;
                }
                return PermissionMode::Default;
            }
            PermissionMode::AcceptEdits
        }

        PermissionMode::AcceptEdits => PermissionMode::Plan,

        PermissionMode::Plan => {
            if ctx.is_bypass_permissions_mode_available {
                return PermissionMode::BypassPermissions;
            }
            if can_cycle_to_auto(ctx) {
                return PermissionMode::Auto;
            }
            PermissionMode::Default
        }

        PermissionMode::BypassPermissions => {
            if can_cycle_to_auto(ctx) {
                return PermissionMode::Auto;
            }
            PermissionMode::Default
        }

        PermissionMode::DontAsk => {
            // Not exposed in UI cycle yet, but return default if somehow reached
            PermissionMode::Default
        }

        // Covers `Auto` (when TRANSCRIPT_CLASSIFIER is enabled), `Bubble`,
        // and any future modes — always fall back to default.
        _ => PermissionMode::Default,
    }
}

// ---------------------------------------------------------------------------
// Team context
// ---------------------------------------------------------------------------

/// Minimal team context for multi-agent scenarios.
///
/// Currently unused by the cycling logic but kept for API parity with the
/// original TypeScript.
#[derive(Debug, Clone)]
pub struct TeamContext {
    pub lead_agent_id: String,
}

// ---------------------------------------------------------------------------
// Cycle (next mode + context transition)
// ---------------------------------------------------------------------------

/// Result of cycling to the next permission mode.
#[derive(Debug, Clone)]
pub struct CycleResult {
    /// The mode we are transitioning to.
    pub next_mode: PermissionMode,
    /// The (possibly modified) context for the target mode.
    pub context: ToolPermissionContext,
}

/// Computes the next permission mode and prepares the context for it.
///
/// Handles any context cleanup needed for the target mode (e.g. stripping
/// dangerous permissions when entering auto mode).
pub fn cycle_permission_mode(
    ctx: ToolPermissionContext,
    team_context: Option<&TeamContext>,
) -> CycleResult {
    let next_mode = get_next_permission_mode(&ctx, team_context);
    let context = transition_permission_mode(&ctx.mode.clone(), &next_mode, ctx);
    CycleResult { next_mode, context }
}
