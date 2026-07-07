//! Background service stubs, environment checks, and analytics placeholders
//! for the stop-hook subsystem.
//!
//! Split from `stop_hooks.rs` to keep it under 400 lines. These functions
//! will be replaced with real implementations as their respective services
//! are ported from TypeScript.

use std::sync::Arc;

use super::stop_hooks::ReplHookContext;

// ---------------------------------------------------------------------------
// Background bookkeeping stubs
// ---------------------------------------------------------------------------

/// Execute prompt-suggestion background analysis (fire-and-forget stub).
///
/// In the full implementation this calls the prompt-suggestion service.
/// Currently a no-op placeholder.
pub async fn execute_prompt_suggestion(_context: &ReplHookContext) {
    // TODO: wire to the prompt-suggestion service when ported
}

/// Execute auto-dream background processing (fire-and-forget stub).
///
/// In the full implementation this calls the auto-dream service.
/// Currently a no-op placeholder.
pub async fn execute_auto_dream(
    _context: &ReplHookContext,
    _append_system_message: Option<&Arc<dyn Fn(String) + Send + Sync>>,
) {
    // TODO: wire to the auto-dream service when ported
}

/// Execute memory extraction (fire-and-forget stub).
///
/// In the full implementation this calls the extract-memories service.
/// Currently a no-op placeholder.
pub async fn execute_extract_memories(
    _context: &ReplHookContext,
    _append_system_message: Option<&Arc<dyn Fn(String) + Send + Sync>>,
) {
    // TODO: wire to the extract-memories service when ported
}

/// Classify and write job state (for template-based jobs).
///
/// In the full implementation this calls the job classifier. Currently a
/// no-op placeholder.
pub async fn classify_and_write_state(
    _job_dir: &str,
    _assistant_messages: &[serde_json::Value],
) -> Result<(), String> {
    // TODO: wire to the job classifier when ported
    Ok(())
}

// ---------------------------------------------------------------------------
// Bare-mode and env checks
// ---------------------------------------------------------------------------

/// Check whether the process is running in bare (scripted) mode.
///
/// Bare mode skips background bookkeeping (prompt suggestion, memory
/// extraction, auto-dream). Scripted `-p` calls don't want auto-memory
/// or forked agents contending for resources during shutdown.
pub fn is_bare_mode() -> bool {
    std::env::var("CLAUDE_CODE_SIMPLE")
        .map(|v| !v.is_empty() && v != "0" && v != "false")
        .unwrap_or(false)
}

/// Check whether an env var is defined and set to a falsy value.
pub fn is_env_defined_falsy(var: &str) -> bool {
    match std::env::var(var) {
        Ok(v) if v.is_empty() || v == "0" || v == "false" => true,
        _ => false,
    }
}

/// Check whether memory extraction mode is active.
pub fn is_extract_mode_active() -> bool {
    !is_env_defined_falsy("CLAUDE_CODE_ENABLE_EXTRACT_MEMORIES")
}

/// Check whether coordinator mode is enabled.
pub fn is_coordinator_mode() -> bool {
    std::env::var("CLAUDE_CODE_COORDINATOR_MODE")
        .map(|v| !v.is_empty() && v != "0" && v != "false")
        .unwrap_or(false)
}

// ---------------------------------------------------------------------------
// Cache-safe params (for forked agent support)
// ---------------------------------------------------------------------------

/// Create cache-safe parameters snapshot for the REPL /btw command and
/// SDK control requests. Currently a placeholder.
pub fn create_cache_safe_params(_context: &ReplHookContext) -> serde_json::Value {
    serde_json::json!({})
}

/// Save cache-safe parameters (no-op placeholder until forked-agent is ported).
pub fn save_cache_safe_params(_params: serde_json::Value) {
    // no-op until forked-agent support is ported
}

// ---------------------------------------------------------------------------
// Logging / analytics stubs
// ---------------------------------------------------------------------------

/// Log an analytics event (stub until the analytics service is ported).
pub fn log_event(_event_name: &str, _metadata: &serde_json::Value) {
    // TODO: wire to the analytics service when ported
}
