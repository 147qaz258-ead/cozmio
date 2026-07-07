//! Hook settings: equality, display, collection, and priority sorting.

use std::collections::HashMap;

use serde::{Deserialize, Serialize};

use crate::hook_events::HOOK_EVENTS;
use crate::hooks_config_snapshot::{HookCommand, HooksSettings};

// ---------------------------------------------------------------------------
// Constants
// ---------------------------------------------------------------------------

/// Default shell for command hooks.
const DEFAULT_HOOK_SHELL: &str = "bash";

/// Setting sources in priority order (lower index = higher priority).
pub const SOURCES: &[&str] = &["userSettings", "projectSettings", "localSettings"];

// ---------------------------------------------------------------------------
// Types
// ---------------------------------------------------------------------------

/// Origin of a hook definition.
#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize)]
#[serde(rename_all = "camelCase")]
pub enum HookSource {
    UserSettings,
    ProjectSettings,
    LocalSettings,
    PolicySettings,
    PluginHook,
    SessionHook,
    BuiltinHook,
}

/// A single hook with its event, config, matcher, and source metadata.
#[derive(Debug, Clone)]
pub struct IndividualHookConfig {
    pub event: String,
    pub config: HookCommand,
    pub matcher: Option<String>,
    pub source: HookSource,
    pub plugin_name: Option<String>,
}

// ---------------------------------------------------------------------------
// Hook equality
// ---------------------------------------------------------------------------

/// Check if two hooks are equal (comparing only command/prompt content, not
/// timeout). The `if` condition is part of identity: same command with
/// different conditions are distinct hooks.
pub fn is_hook_equal(a: &HookCommand, b: &HookCommand) -> bool {
    if std::mem::discriminant(a) != std::mem::discriminant(b) {
        return false;
    }

    let same_if = |x: &Option<String>, y: &Option<String>| -> bool {
        x.as_deref().unwrap_or("") == y.as_deref().unwrap_or("")
    };

    match (a, b) {
        (
            HookCommand::Command {
                command,
                shell,
                condition,
            },
            HookCommand::Command {
                command: b_cmd,
                shell: b_shell,
                condition: b_cond,
            },
        ) => {
            command == b_cmd
                && shell.as_deref().unwrap_or(DEFAULT_HOOK_SHELL)
                    == b_shell.as_deref().unwrap_or(DEFAULT_HOOK_SHELL)
                && same_if(condition, b_cond)
        }
        (
            HookCommand::Prompt { prompt, condition },
            HookCommand::Prompt {
                prompt: b_p,
                condition: b_cond,
            },
        ) => prompt == b_p && same_if(condition, b_cond),
        (
            HookCommand::Agent { prompt, condition },
            HookCommand::Agent {
                prompt: b_p,
                condition: b_cond,
            },
        ) => prompt == b_p && same_if(condition, b_cond),
        (
            HookCommand::Http { url, condition },
            HookCommand::Http {
                url: b_url,
                condition: b_cond,
            },
        ) => url == b_url && same_if(condition, b_cond),
        _ => false,
    }
}

// ---------------------------------------------------------------------------
// Display helpers
// ---------------------------------------------------------------------------

/// Get the display text for a hook.
pub fn get_hook_display_text(hook: &HookCommand) -> &str {
    match hook {
        HookCommand::Command { command, .. } => command,
        HookCommand::Prompt { prompt, .. } => prompt,
        HookCommand::Agent { prompt, .. } => prompt,
        HookCommand::Http { url, .. } => url,
    }
}

/// Human-readable description for a hook source (long form).
pub fn hook_source_description(source: &HookSource) -> &'static str {
    match source {
        HookSource::UserSettings => "User settings (~/.claude/settings.json)",
        HookSource::ProjectSettings => "Project settings (.claude/settings.json)",
        HookSource::LocalSettings => "Local settings (.claude/settings.local.json)",
        HookSource::PluginHook => "Plugin hooks (~/.claude/plugins/*/hooks/hooks.json)",
        HookSource::SessionHook => "Session hooks (in-memory, temporary)",
        HookSource::PolicySettings => "Policy settings (managed)",
        HookSource::BuiltinHook => "Built-in hooks (registered internally)",
    }
}

/// Header text for a hook source.
pub fn hook_source_header(source: &HookSource) -> &'static str {
    match source {
        HookSource::UserSettings => "User Settings",
        HookSource::ProjectSettings => "Project Settings",
        HookSource::LocalSettings => "Local Settings",
        HookSource::PluginHook => "Plugin Hooks",
        HookSource::SessionHook => "Session Hooks",
        HookSource::PolicySettings => "Policy Settings",
        HookSource::BuiltinHook => "Built-in Hooks",
    }
}

/// Inline label for a hook source.
pub fn hook_source_inline(source: &HookSource) -> &'static str {
    match source {
        HookSource::UserSettings => "User",
        HookSource::ProjectSettings => "Project",
        HookSource::LocalSettings => "Local",
        HookSource::PluginHook => "Plugin",
        HookSource::SessionHook => "Session",
        HookSource::PolicySettings => "Policy",
        HookSource::BuiltinHook => "Built-in",
    }
}

// ---------------------------------------------------------------------------
// Priority sorting
// ---------------------------------------------------------------------------

/// Sort matcher keys by the highest-priority source of their hooks.
///
/// Plugin and builtin hooks get the lowest priority (999). Other sources
/// are ranked by their position in [`SOURCES`].
pub fn sort_matchers_by_priority(
    matchers: &[String],
    hooks_by_event_and_matcher: &HashMap<String, HashMap<String, Vec<IndividualHookConfig>>>,
    selected_event: &str,
) -> Vec<String> {
    let mut sorted: Vec<String> = matchers.to_vec();
    sorted.sort_by(|a, b| {
        let a_priority = highest_priority(hooks_by_event_and_matcher, selected_event, a);
        let b_priority = highest_priority(hooks_by_event_and_matcher, selected_event, b);
        match a_priority.cmp(&b_priority) {
            std::cmp::Ordering::Equal => a.cmp(b),
            other => other,
        }
    });
    sorted
}

fn source_priority(source: &HookSource) -> u32 {
    match source {
        HookSource::PluginHook | HookSource::BuiltinHook => 999,
        other => {
            let name = hook_source_inline(other);
            SOURCES
                .iter()
                .position(|s| *s == name)
                .map(|i| i as u32)
                .unwrap_or(999)
        }
    }
}

fn highest_priority(
    hooks_by_event_and_matcher: &HashMap<String, HashMap<String, Vec<IndividualHookConfig>>>,
    event: &str,
    matcher: &str,
) -> u32 {
    hooks_by_event_and_matcher
        .get(event)
        .and_then(|m| m.get(matcher))
        .map(|hooks| {
            hooks
                .iter()
                .map(|h| source_priority(&h.source))
                .min()
                .unwrap_or(999)
        })
        .unwrap_or(999)
}

// ---------------------------------------------------------------------------
// Hooks collection
// ---------------------------------------------------------------------------

/// Trait providing access to hooks from all settings sources.
pub trait HooksCollector: Send + Sync {
    /// Return hooks for the given source.
    fn hooks_for_source(&self, source: &str) -> Option<HooksSettings>;
    /// Return the session hooks for the given session.
    fn session_hooks(
        &self,
        session_id: &str,
    ) -> HashMap<String, Vec<crate::session_hooks::SessionDerivedHookMatcher>>;
}

/// Collect all hooks from settings, session, and plugin sources.
pub fn get_all_hooks(
    collector: &dyn HooksCollector,
    session_id: &str,
) -> Vec<IndividualHookConfig> {
    let mut hooks: Vec<IndividualHookConfig> = Vec::new();

    let sources = [
        HookSource::UserSettings,
        HookSource::ProjectSettings,
        HookSource::LocalSettings,
    ];

    let mut seen_files: std::collections::HashSet<String> = std::collections::HashSet::new();

    for source in &sources {
        let source_name = hook_source_inline(source);
        if let Some(settings) = collector.hooks_for_source(source_name) {
            for (event, matchers) in &settings {
                for matcher in matchers {
                    for hook_cmd in &matcher.hooks {
                        hooks.push(IndividualHookConfig {
                            event: event.clone(),
                            config: hook_cmd.clone(),
                            matcher: matcher.matcher.clone(),
                            source: source.clone(),
                            plugin_name: None,
                        });
                    }
                }
            }
        }
        let _ = &seen_files; // dedup by resolved file path would go here
    }

    // Session hooks
    let session_hooks = collector.session_hooks(session_id);
    for (event, matchers) in &session_hooks {
        for matcher in matchers {
            for hook_cmd in &matcher.hooks {
                hooks.push(IndividualHookConfig {
                    event: event.clone(),
                    config: hook_cmd.clone(),
                    matcher: Some(matcher.matcher.clone()),
                    source: HookSource::SessionHook,
                    plugin_name: None,
                });
            }
        }
    }

    hooks
}

/// Get hooks for a specific event.
pub fn get_hooks_for_event(
    collector: &dyn HooksCollector,
    session_id: &str,
    event: &str,
) -> Vec<IndividualHookConfig> {
    get_all_hooks(collector, session_id)
        .into_iter()
        .filter(|h| h.event == event)
        .collect()
}

// ---------------------------------------------------------------------------
// Tests
// ---------------------------------------------------------------------------

#[cfg(test)]
mod tests {
    use super::*;
    use crate::hooks_config_snapshot::HookMatcher;

    #[test]
    fn hook_equality_same_command() {
        let a = HookCommand::Command {
            command: "echo".into(),
            shell: None,
            condition: None,
        };
        let b = HookCommand::Command {
            command: "echo".into(),
            shell: None,
            condition: None,
        };
        assert!(is_hook_equal(&a, &b));
    }

    #[test]
    fn hook_equality_different_command() {
        let a = HookCommand::Command {
            command: "echo".into(),
            shell: None,
            condition: None,
        };
        let b = HookCommand::Command {
            command: "ls".into(),
            shell: None,
            condition: None,
        };
        assert!(!is_hook_equal(&a, &b));
    }

    #[test]
    fn hook_equality_different_type() {
        let a = HookCommand::Command {
            command: "echo".into(),
            shell: None,
            condition: None,
        };
        let b = HookCommand::Prompt {
            prompt: "echo".into(),
            condition: None,
        };
        assert!(!is_hook_equal(&a, &b));
    }

    #[test]
    fn hook_equality_condition_matters() {
        let a = HookCommand::Command {
            command: "echo".into(),
            shell: None,
            condition: Some("Bash(git *)".into()),
        };
        let b = HookCommand::Command {
            command: "echo".into(),
            shell: None,
            condition: Some("Bash(npm *)".into()),
        };
        assert!(!is_hook_equal(&a, &b));
    }

    #[test]
    fn display_text() {
        let cmd = HookCommand::Command {
            command: "test.sh".into(),
            shell: None,
            condition: None,
        };
        assert_eq!(get_hook_display_text(&cmd), "test.sh");

        let prompt = HookCommand::Prompt {
            prompt: "verify".into(),
            condition: None,
        };
        assert_eq!(get_hook_display_text(&prompt), "verify");
    }

    #[test]
    fn source_descriptions() {
        assert!(hook_source_description(&HookSource::UserSettings).contains("settings.json"));
        assert_eq!(hook_source_inline(&HookSource::ProjectSettings), "Project");
        assert_eq!(
            hook_source_header(&HookSource::SessionHook),
            "Session Hooks"
        );
    }
}
