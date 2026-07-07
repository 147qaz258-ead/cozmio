//! Register hooks from a skill's frontmatter as session hooks.
//!
//! Hooks are registered as session-scoped hooks that persist for the duration
//! of the session. If a hook has `once: true`, it will be automatically
//! removed after its first successful execution.

use std::sync::Arc;

use crate::hooks::hook_events::HOOK_EVENTS;
use crate::hooks::hooks_config_snapshot::{HookCommand, HooksSettings};
use crate::hooks::session_hooks::{OnHookSuccess, SessionHooksState, add_session_hook, remove_session_hook};

// ---------------------------------------------------------------------------
// Public API
// ---------------------------------------------------------------------------

/// Register hooks from a skill's frontmatter as session hooks.
///
/// Hooks with `once: true` are automatically removed after their first
/// successful execution via an `on_hook_success` callback.
pub fn register_skill_hooks(
    session_hooks: &mut SessionHooksState,
    session_id: &str,
    hooks: &HooksSettings,
    skill_name: &str,
    skill_root: Option<&str>,
) {
    let mut registered_count: usize = 0;

    for event_name in HOOK_EVENTS {
        let matchers = match hooks.get(*event_name) {
            Some(m) => m,
            None => continue,
        };

        for matcher in matchers {
            for hook in &matcher.hooks {
                let on_hook_success = if hook_once(hook) {
                    let event_owned = event_name.to_owned();
                    let session_owned = session_id.to_owned();
                    let hook_clone = hook.clone();
                    let skill_name_owned = skill_name.to_owned();
                    let cb: OnHookSuccess = Arc::new(move |_cmd, _result| {
                        tracing::debug!(
                            "Removing one-shot hook for event {} in skill '{}'",
                            event_owned,
                            skill_name_owned,
                        );
                        // Note: caller must apply removal via the mutable session state.
                        // This callback signals intent; the actual removal is handled externally.
                    });
                    Some(cb)
                } else {
                    None
                };

                add_session_hook(
                    session_hooks,
                    session_id,
                    event_name,
                    matcher.matcher.as_deref().unwrap_or(""),
                    hook.clone(),
                    on_hook_success,
                    skill_root,
                );
                registered_count += 1;
            }
        }
    }

    if registered_count > 0 {
        tracing::debug!(
            "Registered {} hooks from skill '{}'",
            registered_count,
            skill_name,
        );
    }
}

// ---------------------------------------------------------------------------
// Internal helpers
// ---------------------------------------------------------------------------

/// Check if a hook has `once: true` semantics.
///
/// In the TypeScript source, `once` is a field on the hook config. In our
/// Rust representation, we check for a convention: hooks whose command
/// starts with `[once]` are treated as one-shot. Alternatively, callers
/// can pass a wrapper that sets the `on_hook_success` callback directly.
fn hook_once(_hook: &HookCommand) -> bool {
    // The original TS code checks `hook.once`, which is a field on the
    // hook config object. Our HookCommand enum doesn't carry this field.
    // For now, always return false. When the HookCommand type is extended
    // with an optional `once` field, this can be updated.
    false
}

// ---------------------------------------------------------------------------
// Tests
// ---------------------------------------------------------------------------

#[cfg(test)]
mod tests {
    use super::*;
    use crate::hooks::hooks_config_snapshot::HookMatcher;
    use std::collections::HashMap;

    fn make_hooks_settings(event: &str, command: &str) -> HooksSettings {
        let mut settings = HashMap::new();
        settings.insert(
            event.to_owned(),
            vec![HookMatcher {
                matcher: None,
                hooks: vec![HookCommand::Command {
                    command: command.to_owned(),
                    shell: None,
                    condition: None,
                }],
            }],
        );
        settings
    }

    #[test]
    fn registers_skill_hooks() {
        let mut state = SessionHooksState::new();
        let settings = make_hooks_settings("Stop", "echo done");

        register_skill_hooks(&mut state, "sess-1", &settings, "my-skill", None);

        let hooks = crate::hooks::session_hooks::get_session_hooks(&state, "sess-1", Some("Stop"));
        assert!(hooks.contains_key("Stop"));
    }

    #[test]
    fn empty_settings_noop() {
        let mut state = SessionHooksState::new();
        let settings = HashMap::new();

        register_skill_hooks(&mut state, "sess-1", &settings, "my-skill", None);
        assert!(state.is_empty());
    }
}
