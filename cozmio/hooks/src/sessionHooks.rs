//! Session-scoped hook management.
//!
//! Session hooks are temporary, in-memory hooks that are cleared when the
//! session ends. They support command, prompt, agent, and HTTP hooks, plus
//! function hooks (in-memory callbacks).

use std::collections::HashMap;
use std::sync::Arc;

use crate::hook_events::HOOK_EVENTS;
use crate::hooks_config_snapshot::HookCommand;
use crate::hooks_settings::is_hook_equal;

// ---------------------------------------------------------------------------
// Types
// ---------------------------------------------------------------------------

/// Callback for when a hook succeeds.
pub type OnHookSuccess = Arc<dyn Fn(&HookCommand, &AggregatedHookResult) + Send + Sync>;

/// Result aggregated from hook execution (simplified).
#[derive(Debug, Clone, Default)]
pub struct AggregatedHookResult {
    pub succeeded: bool,
    pub output: Option<String>,
}

/// Function hook callback -- returns true if check passes, false to block.
pub type FunctionHookCallback = Arc<
    dyn Fn() -> std::pin::Pin<Box<dyn std::future::Future<Output = bool> + Send>> + Send + Sync,
>;

/// Function hook (session-scoped only, cannot be persisted).
#[derive(Clone)]
pub struct FunctionHook {
    pub id: Option<String>,
    pub timeout_ms: u64,
    pub callback: FunctionHookCallback,
    pub error_message: String,
    pub status_message: Option<String>,
}

impl std::fmt::Debug for FunctionHook {
    fn fmt(&self, f: &mut std::fmt::Formatter<'_>) -> std::fmt::Result {
        f.debug_struct("FunctionHook")
            .field("id", &self.id)
            .field("timeout_ms", &self.timeout_ms)
            .finish()
    }
}

/// A hook entry with an optional success callback.
#[derive(Clone)]
pub struct HookEntry {
    pub hook: HookKind,
    pub on_hook_success: Option<OnHookSuccess>,
}

impl std::fmt::Debug for HookEntry {
    fn fmt(&self, f: &mut std::fmt::Formatter<'_>) -> std::fmt::Result {
        f.debug_struct("HookEntry")
            .field("hook", &self.hook)
            .finish()
    }
}

/// The kind of hook stored in a session.
#[derive(Clone)]
pub enum HookKind {
    Command(HookCommand),
    Function(FunctionHook),
}

impl std::fmt::Debug for HookKind {
    fn fmt(&self, f: &mut std::fmt::Formatter<'_>) -> std::fmt::Result {
        match self {
            HookKind::Command(cmd) => write!(f, "Command({:?})", cmd),
            HookKind::Function(fh) => write!(f, "Function(id={:?})", fh.id),
        }
    }
}

/// A matcher within a session event, grouping hooks.
#[derive(Debug, Clone)]
pub struct SessionHookMatcher {
    pub matcher: String,
    pub skill_root: Option<String>,
    pub hooks: Vec<HookEntry>,
}

/// Per-session hook store.
#[derive(Debug, Clone, Default)]
pub struct SessionStore {
    pub hooks: HashMap<String, Vec<SessionHookMatcher>>,
}

/// Global session hooks state, keyed by session ID.
pub type SessionHooksState = HashMap<String, SessionStore>;

/// A derived hook matcher with only persistable hooks (excludes function hooks).
#[derive(Debug, Clone)]
pub struct SessionDerivedHookMatcher {
    pub matcher: String,
    pub skill_root: Option<String>,
    pub hooks: Vec<HookCommand>,
}

/// A function hook matcher (hooks that cannot be persisted).
#[derive(Debug, Clone)]
pub struct FunctionHookMatcher {
    pub matcher: String,
    pub hooks: Vec<FunctionHook>,
}

/// Options for function hook creation.
#[derive(Debug, Default)]
pub struct FunctionHookOptions {
    pub timeout_ms: Option<u64>,
    pub id: Option<String>,
}

// ---------------------------------------------------------------------------
// Session hook mutation
// ---------------------------------------------------------------------------

/// Add a command/prompt/agent/http hook to the session.
pub fn add_session_hook(
    session_hooks: &mut SessionHooksState,
    session_id: &str,
    event: &str,
    matcher: &str,
    hook: HookCommand,
    on_hook_success: Option<OnHookSuccess>,
    skill_root: Option<&str>,
) {
    add_hook_to_session(
        session_hooks,
        session_id,
        event,
        matcher,
        HookKind::Command(hook),
        on_hook_success,
        skill_root,
    );
    tracing::debug!(
        "Added session hook for event {} in session {}",
        event,
        session_id
    );
}

/// Add a function hook to the session. Returns the hook ID.
pub fn add_function_hook(
    session_hooks: &mut SessionHooksState,
    session_id: &str,
    event: &str,
    matcher: &str,
    callback: FunctionHookCallback,
    error_message: String,
    options: Option<FunctionHookOptions>,
) -> String {
    let opts = options.unwrap_or_default();
    let id = opts.id.unwrap_or_else(|| {
        format!(
            "function-hook-{}-{}",
            chrono::Utc::now().timestamp_millis(),
            rand::random::<u32>()
        )
    });
    let hook = FunctionHook {
        id: Some(id.clone()),
        timeout_ms: opts.timeout_ms.unwrap_or(5000),
        callback,
        error_message,
        status_message: None,
    };
    add_hook_to_session(
        session_hooks,
        session_id,
        event,
        matcher,
        HookKind::Function(hook),
        None,
        None,
    );
    tracing::debug!(
        "Added function hook {} for event {} in session {}",
        id,
        event,
        session_id
    );
    id
}

/// Remove a function hook by ID.
pub fn remove_function_hook(
    session_hooks: &mut SessionHooksState,
    session_id: &str,
    event: &str,
    hook_id: &str,
) {
    let store = match session_hooks.get_mut(session_id) {
        Some(s) => s,
        None => return,
    };
    if let Some(event_matchers) = store.hooks.get_mut(event) {
        event_matchers.retain_mut(|m| {
            m.hooks.retain(|h| match &h.hook {
                HookKind::Function(fh) => fh.id.as_deref() != Some(hook_id),
                HookKind::Command(_) => true,
            });
            !m.hooks.is_empty()
        });
        if store.hooks.get(event).map_or(true, |v| v.is_empty()) {
            store.hooks.remove(event);
        }
    }
    tracing::debug!(
        "Removed function hook {} for event {} in session {}",
        hook_id,
        event,
        session_id
    );
}

/// Remove a specific command hook from the session.
pub fn remove_session_hook(
    session_hooks: &mut SessionHooksState,
    session_id: &str,
    event: &str,
    hook: &HookCommand,
) {
    let store = match session_hooks.get_mut(session_id) {
        Some(s) => s,
        None => return,
    };
    if let Some(event_matchers) = store.hooks.get_mut(event) {
        event_matchers.retain_mut(|m| {
            m.hooks.retain(|h| match &h.hook {
                HookKind::Command(cmd) => !is_hook_equal(cmd, hook),
                HookKind::Function(_) => true,
            });
            !m.hooks.is_empty()
        });
        if store.hooks.get(event).map_or(true, |v| v.is_empty()) {
            store.hooks.remove(event);
        }
    }
    tracing::debug!(
        "Removed session hook for event {} in session {}",
        event,
        session_id
    );
}

/// Clear all session hooks for a specific session.
pub fn clear_session_hooks(session_hooks: &mut SessionHooksState, session_id: &str) {
    session_hooks.remove(session_id);
    tracing::debug!("Cleared all session hooks for session {}", session_id);
}

// ---------------------------------------------------------------------------
// Session hook queries
// ---------------------------------------------------------------------------

/// Get all session hooks for a specific event (excluding function hooks).
pub fn get_session_hooks(
    session_hooks: &SessionHooksState,
    session_id: &str,
    event: Option<&str>,
) -> HashMap<String, Vec<SessionDerivedHookMatcher>> {
    let store = match session_hooks.get(session_id) {
        Some(s) => s,
        None => return HashMap::new(),
    };
    let mut result = HashMap::new();
    let event_keys: Vec<String> = if let Some(e) = event {
        vec![e.to_owned()]
    } else {
        HOOK_EVENTS
            .iter()
            .filter(|e| store.hooks.contains_key(**e))
            .map(|e| e.to_string())
            .collect()
    };
    for evt in &event_keys {
        if let Some(session_matchers) = store.hooks.get(evt) {
            let derived: Vec<SessionDerivedHookMatcher> = session_matchers
                .iter()
                .map(|sm| SessionDerivedHookMatcher {
                    matcher: sm.matcher.clone(),
                    skill_root: sm.skill_root.clone(),
                    hooks: sm
                        .hooks
                        .iter()
                        .filter_map(|h| match &h.hook {
                            HookKind::Command(cmd) => Some(cmd.clone()),
                            HookKind::Function(_) => None,
                        })
                        .collect(),
                })
                .collect();
            if !derived.is_empty() {
                result.insert(evt.clone(), derived);
            }
        }
    }
    result
}

/// Get all session function hooks for a specific event.
pub fn get_session_function_hooks(
    session_hooks: &SessionHooksState,
    session_id: &str,
    event: Option<&str>,
) -> HashMap<String, Vec<FunctionHookMatcher>> {
    let store = match session_hooks.get(session_id) {
        Some(s) => s,
        None => return HashMap::new(),
    };
    let mut result = HashMap::new();
    let event_keys: Vec<String> = if let Some(e) = event {
        vec![e.to_owned()]
    } else {
        HOOK_EVENTS
            .iter()
            .filter(|e| store.hooks.contains_key(**e))
            .map(|e| e.to_string())
            .collect()
    };
    for evt in &event_keys {
        if let Some(session_matchers) = store.hooks.get(evt) {
            let func_matchers: Vec<FunctionHookMatcher> = session_matchers
                .iter()
                .map(|sm| FunctionHookMatcher {
                    matcher: sm.matcher.clone(),
                    hooks: sm
                        .hooks
                        .iter()
                        .filter_map(|h| match &h.hook {
                            HookKind::Function(fh) => Some(fh.clone()),
                            HookKind::Command(_) => None,
                        })
                        .collect(),
                })
                .filter(|m| !m.hooks.is_empty())
                .collect();
            if !func_matchers.is_empty() {
                result.insert(evt.clone(), func_matchers);
            }
        }
    }
    result
}

/// Get the full hook entry (including callbacks) for a specific session hook.
pub fn get_session_hook_callback(
    session_hooks: &SessionHooksState,
    session_id: &str,
    event: &str,
    matcher: &str,
    hook: &HookCommand,
) -> Option<HookEntry> {
    let store = session_hooks.get(session_id)?;
    let event_matchers = store.hooks.get(event)?;
    for matcher_entry in event_matchers {
        if matcher_entry.matcher == matcher || matcher.is_empty() {
            for entry in &matcher_entry.hooks {
                if let HookKind::Command(cmd) = &entry.hook {
                    if is_hook_equal(cmd, hook) {
                        return Some(entry.clone());
                    }
                }
            }
        }
    }
    None
}

// ---------------------------------------------------------------------------
// Internal helpers
// ---------------------------------------------------------------------------

fn add_hook_to_session(
    session_hooks: &mut SessionHooksState,
    session_id: &str,
    event: &str,
    matcher: &str,
    hook: HookKind,
    on_hook_success: Option<OnHookSuccess>,
    skill_root: Option<&str>,
) {
    let store = session_hooks.entry(session_id.to_owned()).or_default();
    let event_matchers = store.hooks.entry(event.to_owned()).or_default();
    let existing_idx = event_matchers
        .iter()
        .position(|m| m.matcher == matcher && m.skill_root.as_deref() == skill_root);
    let entry = HookEntry {
        hook,
        on_hook_success,
    };
    if let Some(idx) = existing_idx {
        event_matchers[idx].hooks.push(entry);
    } else {
        event_matchers.push(SessionHookMatcher {
            matcher: matcher.to_owned(),
            skill_root: skill_root.map(|s| s.to_owned()),
            hooks: vec![entry],
        });
    }
}

// ---------------------------------------------------------------------------
// Tests
// ---------------------------------------------------------------------------

#[cfg(test)]
mod tests {
    use super::*;

    fn cmd(s: &str) -> HookCommand {
        HookCommand::Command {
            command: s.into(),
            shell: None,
            condition: None,
        }
    }

    #[test]
    fn add_and_retrieve_session_hook() {
        let mut state = SessionHooksState::new();
        add_session_hook(
            &mut state,
            "s1",
            "PreToolUse",
            "Bash",
            cmd("echo"),
            None,
            None,
        );
        let hooks = get_session_hooks(&state, "s1", Some("PreToolUse"));
        assert!(hooks.contains_key("PreToolUse"));
        assert_eq!(hooks["PreToolUse"][0].hooks.len(), 1);
    }

    #[test]
    fn remove_session_hook() {
        let mut state = SessionHooksState::new();
        let c = cmd("echo");
        add_session_hook(&mut state, "s1", "PreToolUse", "", c.clone(), None, None);
        super::remove_session_hook(&mut state, "s1", "PreToolUse", &c);
        let hooks = get_session_hooks(&state, "s1", Some("PreToolUse"));
        assert!(!hooks.contains_key("PreToolUse"));
    }

    #[test]
    fn clear_session_hooks() {
        let mut state = SessionHooksState::new();
        add_session_hook(&mut state, "s1", "Stop", "", cmd("echo"), None, None);
        super::clear_session_hooks(&mut state, "s1");
        assert!(state.is_empty());
    }

    #[test]
    fn function_hook_add_and_remove() {
        let mut state = SessionHooksState::new();
        let cb: FunctionHookCallback = Arc::new(|| Box::pin(async { true }));
        let id = add_function_hook(&mut state, "s1", "Stop", "", cb, "err".into(), None);
        assert!(get_session_function_hooks(&state, "s1", Some("Stop")).contains_key("Stop"));
        remove_function_hook(&mut state, "s1", "Stop", &id);
        assert!(!get_session_function_hooks(&state, "s1", Some("Stop")).contains_key("Stop"));
    }
}
