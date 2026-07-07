//! Hook event system for broadcasting hook execution events.
//!
//! This module provides a generic event system that is separate from the
//! main message stream. Handlers can register to receive events and decide
//! what to do with them (e.g., convert to SDK messages, log, etc.).

use std::sync::atomic::{AtomicBool, Ordering};
use std::sync::{Arc, Mutex, RwLock};

use once_cell::sync::Lazy;
use serde::{Deserialize, Serialize};

// ---------------------------------------------------------------------------
// Constants
// ---------------------------------------------------------------------------

/// Hook events that are always emitted regardless of the `include_hook_events`
/// option. These are low-noise lifecycle events that were in the original
/// allowlist and are backwards-compatible.
const ALWAYS_EMITTED_HOOK_EVENTS: &[&str] = &["SessionStart", "Setup"];

/// All recognised hook event names (mirrors `HOOK_EVENTS` from coreTypes).
pub const HOOK_EVENTS: &[&str] = &[
    "PreToolUse",
    "PostToolUse",
    "PostToolUseFailure",
    "PermissionDenied",
    "Notification",
    "UserPromptSubmit",
    "SessionStart",
    "Stop",
    "StopFailure",
    "SubagentStart",
    "SubagentStop",
    "PreCompact",
    "PostCompact",
    "SessionEnd",
    "PermissionRequest",
    "Setup",
    "TeammateIdle",
    "TaskCreated",
    "TaskCompleted",
    "Elicitation",
    "ElicitationResult",
    "ConfigChange",
    "InstructionsLoaded",
    "WorktreeCreate",
    "WorktreeRemove",
    "CwdChanged",
    "FileChanged",
];

const MAX_PENDING_EVENTS: usize = 100;

// ---------------------------------------------------------------------------
// Event types
// ---------------------------------------------------------------------------

/// Outcome of a hook execution.
#[derive(Debug, Clone, Copy, PartialEq, Eq, Serialize, Deserialize)]
#[serde(rename_all = "lowercase")]
pub enum HookOutcome {
    Success,
    Error,
    Cancelled,
}

/// Event emitted when a hook starts executing.
#[derive(Debug, Clone, Serialize, Deserialize)]
#[serde(tag = "type", rename = "started")]
pub struct HookStartedEvent {
    pub hook_id: String,
    pub hook_name: String,
    pub hook_event: String,
}

/// Event emitted with incremental hook output.
#[derive(Debug, Clone, Serialize, Deserialize)]
#[serde(tag = "type", rename = "progress")]
pub struct HookProgressEvent {
    pub hook_id: String,
    pub hook_name: String,
    pub hook_event: String,
    pub stdout: String,
    pub stderr: String,
    pub output: String,
}

/// Event emitted when a hook finishes (success, error, or cancelled).
#[derive(Debug, Clone, Serialize, Deserialize)]
#[serde(tag = "type", rename = "response")]
pub struct HookResponseEvent {
    pub hook_id: String,
    pub hook_name: String,
    pub hook_event: String,
    pub output: String,
    pub stdout: String,
    pub stderr: String,
    pub exit_code: Option<i32>,
    pub outcome: HookOutcome,
}

/// The union of all hook execution event types.
#[derive(Debug, Clone, Serialize, Deserialize)]
#[serde(tag = "type")]
pub enum HookExecutionEvent {
    #[serde(rename = "started")]
    Started(HookStartedEvent),
    #[serde(rename = "progress")]
    Progress(HookProgressEvent),
    #[serde(rename = "response")]
    Response(HookResponseEvent),
}

// ---------------------------------------------------------------------------
// Handler trait
// ---------------------------------------------------------------------------

/// Trait for receiving hook execution events.
///
/// Implementors decide what to do with events (e.g., forward to SDK, log).
pub trait HookEventHandler: Send + Sync + 'static {
    fn handle(&self, event: HookExecutionEvent);
}

// Allow a plain closure to act as a handler.
impl<F> HookEventHandler for F
where
    F: Fn(HookExecutionEvent) + Send + Sync + 'static,
{
    fn handle(&self, event: HookExecutionEvent) {
        self(event)
    }
}

// ---------------------------------------------------------------------------
// Global state
// ---------------------------------------------------------------------------

static ALL_HOOK_EVENTS_ENABLED: AtomicBool = AtomicBool::new(false);

static PENDING_EVENTS: Lazy<Mutex<Vec<HookExecutionEvent>>> = Lazy::new(|| Mutex::new(Vec::new()));

static EVENT_HANDLER: Lazy<RwLock<Option<Arc<dyn HookEventHandler>>>> =
    Lazy::new(|| RwLock::new(None));

// ---------------------------------------------------------------------------
// Internal helpers
// ---------------------------------------------------------------------------

fn should_emit(hook_event: &str) -> bool {
    if ALWAYS_EMITTED_HOOK_EVENTS.contains(&hook_event) {
        return true;
    }
    ALL_HOOK_EVENTS_ENABLED.load(Ordering::Relaxed) && HOOK_EVENTS.contains(&hook_event)
}

fn emit(event: HookExecutionEvent) {
    // Try to deliver directly to a registered handler.
    {
        let handler_guard = EVENT_HANDLER
            .read()
            .expect("hook event handler lock poisoned");
        if let Some(ref handler) = *handler_guard {
            handler.handle(event);
            return;
        }
    }

    // No handler registered — buffer the event.
    let mut pending = PENDING_EVENTS.lock().expect("pending events lock poisoned");
    pending.push(event);
    if pending.len() > MAX_PENDING_EVENTS {
        pending.remove(0);
    }
}

// ---------------------------------------------------------------------------
// Public API
// ---------------------------------------------------------------------------

/// Register (or clear by passing `None`) the global hook event handler.
///
/// If there are pending events buffered, they are delivered to the new
/// handler immediately.
pub fn register_hook_event_handler(handler: Option<Arc<dyn HookEventHandler>>) {
    // Drain pending events while holding the write lock on the handler.
    let events: Vec<HookExecutionEvent> = {
        let mut pending = PENDING_EVENTS.lock().expect("pending events lock poisoned");
        std::mem::take(&mut *pending)
    };

    {
        let mut handler_guard = EVENT_HANDLER
            .write()
            .expect("hook event handler lock poisoned");
        *handler_guard = handler;
    }

    // Deliver buffered events to the new handler (if any).
    if !events.is_empty() {
        let handler_guard = EVENT_HANDLER
            .read()
            .expect("hook event handler lock poisoned");
        if let Some(ref h) = *handler_guard {
            for event in events {
                h.handle(event);
            }
        }
    }
}

/// Emit a `started` event for the given hook.
pub fn emit_hook_started(hook_id: &str, hook_name: &str, hook_event: &str) {
    if !should_emit(hook_event) {
        return;
    }
    emit(HookExecutionEvent::Started(HookStartedEvent {
        hook_id: hook_id.to_owned(),
        hook_name: hook_name.to_owned(),
        hook_event: hook_event.to_owned(),
    }));
}

/// Emit a `progress` event with incremental hook output.
pub fn emit_hook_progress(
    hook_id: &str,
    hook_name: &str,
    hook_event: &str,
    stdout: &str,
    stderr: &str,
    output: &str,
) {
    if !should_emit(hook_event) {
        return;
    }
    emit(HookExecutionEvent::Progress(HookProgressEvent {
        hook_id: hook_id.to_owned(),
        hook_name: hook_name.to_owned(),
        hook_event: hook_event.to_owned(),
        stdout: stdout.to_owned(),
        stderr: stderr.to_owned(),
        output: output.to_owned(),
    }));
}

/// Parameters for [`start_hook_progress_interval`].
pub struct ProgressIntervalParams<F>
where
    F: Fn()
            -> std::pin::Pin<Box<dyn std::future::Future<Output = (String, String, String)> + Send>>
        + Send
        + Sync
        + 'static,
{
    pub hook_id: String,
    pub hook_name: String,
    pub hook_event: String,
    pub get_output: F,
    pub interval_ms: u64,
}

/// Start a periodic interval that polls `get_output` and emits a progress
/// event whenever the combined output changes.
///
/// Returns a [`tokio::task::JoinHandle`] that can be aborted to stop the
/// interval. If the hook event should not be emitted, returns `None`.
pub fn start_hook_progress_interval<F>(
    params: ProgressIntervalParams<F>,
) -> Option<tokio::task::JoinHandle<()>>
where
    F: Fn()
            -> std::pin::Pin<Box<dyn std::future::Future<Output = (String, String, String)> + Send>>
        + Send
        + Sync
        + 'static,
{
    if !should_emit(&params.hook_event) {
        return None;
    }

    let hook_id = params.hook_id;
    let hook_name = params.hook_name;
    let hook_event = params.hook_event;
    let get_output = Arc::new(params.get_output);
    let interval = tokio::time::Duration::from_millis(if params.interval_ms == 0 {
        1000
    } else {
        params.interval_ms
    });

    let handle = tokio::spawn(async move {
        let mut last_emitted_output = String::new();
        let mut ticker = tokio::time::interval(interval);
        loop {
            ticker.tick().await;
            let (stdout, stderr, output) = get_output().await;
            if output == last_emitted_output {
                continue;
            }
            last_emitted_output = output.clone();
            emit_hook_progress(&hook_id, &hook_name, &hook_event, &stdout, &stderr, &output);
        }
    });

    Some(handle)
}

/// Emit a `response` event when a hook finishes execution.
///
/// Always logs the output via `tracing::debug` for verbose-mode debugging.
pub fn emit_hook_response(
    hook_id: &str,
    hook_name: &str,
    hook_event: &str,
    output: &str,
    stdout: &str,
    stderr: &str,
    exit_code: Option<i32>,
    outcome: HookOutcome,
) {
    let output_to_log = if !stdout.is_empty() {
        stdout
    } else if !stderr.is_empty() {
        stderr
    } else {
        output
    };

    if !output_to_log.is_empty() {
        tracing::debug!(
            "Hook {} ({}) {:?}:\n{}",
            hook_name,
            hook_event,
            outcome,
            output_to_log,
        );
    }

    if !should_emit(hook_event) {
        return;
    }

    emit(HookExecutionEvent::Response(HookResponseEvent {
        hook_id: hook_id.to_owned(),
        hook_name: hook_name.to_owned(),
        hook_event: hook_event.to_owned(),
        output: output.to_owned(),
        stdout: stdout.to_owned(),
        stderr: stderr.to_owned(),
        exit_code,
        outcome,
    }));
}

/// Enable emission of all hook event types (beyond `SessionStart` and `Setup`).
///
/// Called when the SDK `includeHookEvents` option is set or when running
/// in `CLAUDE_CODE_REMOTE` mode.
pub fn set_all_hook_events_enabled(enabled: bool) {
    ALL_HOOK_EVENTS_ENABLED.store(enabled, Ordering::Relaxed);
}

/// Clear all hook event state (handler, pending events, enabled flag).
///
/// Primarily useful for tests.
pub fn clear_hook_event_state() {
    {
        let mut handler_guard = EVENT_HANDLER
            .write()
            .expect("hook event handler lock poisoned");
        *handler_guard = None;
    }
    {
        let mut pending = PENDING_EVENTS.lock().expect("pending events lock poisoned");
        pending.clear();
    }
    ALL_HOOK_EVENTS_ENABLED.store(false, Ordering::Relaxed);
}

// ---------------------------------------------------------------------------
// Tests
// ---------------------------------------------------------------------------

#[cfg(test)]
mod tests {
    use super::*;
    use std::sync::atomic::AtomicUsize;

    static TEST_HANDLER_CALL_COUNT: AtomicUsize = AtomicUsize::new(0);

    fn reset_test_state() {
        clear_hook_event_state();
        TEST_HANDLER_CALL_COUNT.store(0, Ordering::SeqCst);
    }

    #[test]
    fn should_emit_always_for_session_start() {
        assert!(should_emit("SessionStart"));
        assert!(should_emit("Setup"));
    }

    #[test]
    fn should_not_emit_other_events_when_disabled() {
        assert!(!should_emit("PreToolUse"));
    }

    #[test]
    fn should_emit_other_events_when_enabled() {
        ALL_HOOK_EVENTS_ENABLED.store(true, Ordering::Relaxed);
        assert!(should_emit("PreToolUse"));
        ALL_HOOK_EVENTS_ENABLED.store(false, Ordering::Relaxed);
    }

    #[test]
    fn pending_events_buffered_without_handler() {
        reset_test_state();
        emit_hook_started("id1", "test-hook", "SessionStart");

        let pending = PENDING_EVENTS.lock().expect("lock");
        assert_eq!(pending.len(), 1);
    }

    #[test]
    fn pending_events_delivered_on_handler_registration() {
        reset_test_state();
        emit_hook_started("id1", "test-hook", "SessionStart");

        let count = Arc::new(AtomicUsize::new(0));
        let count_clone = count.clone();
        let handler: Arc<dyn HookEventHandler> = Arc::new(move |_event| {
            count_clone.fetch_add(1, Ordering::SeqCst);
        });

        register_hook_event_handler(Some(handler));
        assert_eq!(count.load(Ordering::SeqCst), 1);
    }

    #[test]
    fn pending_events_capped_at_max() {
        reset_test_state();
        for i in 0..(MAX_PENDING_EVENTS + 10) {
            emit_hook_started(&format!("id{i}"), "hook", "SessionStart");
        }
        let pending = PENDING_EVENTS.lock().expect("lock");
        assert_eq!(pending.len(), MAX_PENDING_EVENTS);
    }
}
