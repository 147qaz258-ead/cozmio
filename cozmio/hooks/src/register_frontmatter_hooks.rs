//! Register hooks from frontmatter (agent or skill) into session-scoped hooks.
//!
//! These hooks will be active for the duration of the session/agent and cleaned
//! up when the session/agent ends.

use crate::hooks::hook_events::HOOK_EVENTS;
use crate::hooks::hooks_config_snapshot::HooksSettings;
use crate::hooks::session_hooks::{SessionHooksState, add_session_hook};

// ---------------------------------------------------------------------------
// Public API
// ---------------------------------------------------------------------------

/// Register hooks from frontmatter (agent or skill) into session-scoped hooks.
///
/// For agents, `Stop` hooks are converted to `SubagentStop` since subagents
/// trigger `SubagentStop`, not `Stop`.
pub fn register_frontmatter_hooks(
    session_hooks: &mut SessionHooksState,
    session_id: &str,
    hooks: &HooksSettings,
    source_name: &str,
    is_agent: bool,
) {
    if hooks.is_empty() {
        return;
    }

    let mut hook_count: usize = 0;

    for event in HOOK_EVENTS {
        let matchers = match hooks.get(*event) {
            Some(m) if !m.is_empty() => m,
            _ => continue,
        };

        // For agents, convert Stop hooks to SubagentStop.
        let target_event: &str = if is_agent && *event == "Stop" {
            tracing::debug!(
                "Converting Stop hook to SubagentStop for {} (subagents trigger SubagentStop)",
                source_name,
            );
            "SubagentStop"
        } else {
            event
        };

        for matcher_config in matchers {
            let matcher = matcher_config.matcher.as_deref().unwrap_or("");
            let hooks_array = &matcher_config.hooks;

            if hooks_array.is_empty() {
                continue;
            }

            for hook in hooks_array {
                add_session_hook(
                    session_hooks,
                    session_id,
                    target_event,
                    matcher,
                    hook.clone(),
                    None,
                    None,
                );
                hook_count += 1;
            }
        }
    }

    if hook_count > 0 {
        tracing::debug!(
            "Registered {} frontmatter hook(s) from {} for session {}",
            hook_count,
            source_name,
            session_id,
        );
    }
}

// ---------------------------------------------------------------------------
// Tests
// ---------------------------------------------------------------------------

#[cfg(test)]
mod tests {
    use super::*;
    use crate::hooks::hooks_config_snapshot::{HookCommand, HookMatcher};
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
    fn registers_hooks_into_session() {
        let mut state = SessionHooksState::new();
        let settings = make_hooks_settings("Stop", "echo done");

        register_frontmatter_hooks(&mut state, "sess-1", &settings, "test", false);

        let hooks = crate::hooks::session_hooks::get_session_hooks(&state, "sess-1", Some("Stop"));
        assert!(hooks.contains_key("Stop"));
    }

    #[test]
    fn converts_stop_to_subagent_stop_for_agents() {
        let mut state = SessionHooksState::new();
        let settings = make_hooks_settings("Stop", "echo done");

        register_frontmatter_hooks(&mut state, "agent-1", &settings, "my-agent", true);

        let stop_hooks = crate::hooks::session_hooks::get_session_hooks(&state, "agent-1", Some("Stop"));
        assert!(!stop_hooks.contains_key("Stop"));

        let subagent_hooks = crate::hooks::session_hooks::get_session_hooks(&state, "agent-1", Some("SubagentStop"));
        assert!(subagent_hooks.contains_key("SubagentStop"));
    }

    #[test]
    fn empty_settings_noop() {
        let mut state = SessionHooksState::new();
        let settings = HashMap::new();

        register_frontmatter_hooks(&mut state, "sess-1", &settings, "test", false);

        assert!(state.is_empty());
    }
}
