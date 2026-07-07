//! CLI system prompt prefix strings.
//!
//! Adapted from Claude Code's system.ts. Defines the prefix strings
//! used at the top of the system prompt, and logic for selecting which
//! prefix applies based on runtime context.
//!
//! Skipped from the original TS:
//! - `getAttributionHeader()` — Bun-specific HTTP header logic, not applicable.
//! - `isAttributionHeaderEnabled()` — GrowthBook feature flag, not applicable.

/// Default prefix for interactive sessions.
pub const DEFAULT_PREFIX: &str = "You are Cozmio, an autonomous agent platform.";

/// Prefix for Agent SDK sessions using the Cozmio preset.
pub const AGENT_SDK_COZMIO_PRESET_PREFIX: &str =
    "You are Cozmio, an autonomous agent platform, running within the Cozmio Agent SDK.";

/// Prefix for generic Agent SDK sessions.
pub const AGENT_SDK_PREFIX: &str = "You are a Cozmio agent, built on the Cozmio Agent SDK.";

/// All possible CLI system prompt prefix values.
///
/// Used by `split_sys_prompt_prefix` to identify prefix blocks by content
/// rather than position.
pub static CLI_SYSPROMPT_PREFIXES: &[&str] = &[
    DEFAULT_PREFIX,
    AGENT_SDK_COZMIO_PRESET_PREFIX,
    AGENT_SDK_PREFIX,
];

/// Returns the appropriate CLI system prompt prefix based on context.
///
/// - Interactive sessions get `DEFAULT_PREFIX`.
/// - Non-interactive sessions with an appended system prompt get
///   `AGENT_SDK_COZMIO_PRESET_PREFIX`.
/// - Non-interactive sessions without an appended system prompt get
///   `AGENT_SDK_PREFIX`.
pub fn get_cli_sysprompt_prefix(
    is_non_interactive: bool,
    has_append_system_prompt: bool,
) -> &'static str {
    if is_non_interactive {
        if has_append_system_prompt {
            AGENT_SDK_COZMIO_PRESET_PREFIX
        } else {
            AGENT_SDK_PREFIX
        }
    } else {
        DEFAULT_PREFIX
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn interactive_gets_default() {
        assert_eq!(get_cli_sysprompt_prefix(false, false), DEFAULT_PREFIX);
    }

    #[test]
    fn interactive_with_append_still_default() {
        assert_eq!(get_cli_sysprompt_prefix(false, true), DEFAULT_PREFIX);
    }

    #[test]
    fn non_interactive_with_append_gets_preset() {
        assert_eq!(
            get_cli_sysprompt_prefix(true, true),
            AGENT_SDK_COZMIO_PRESET_PREFIX
        );
    }

    #[test]
    fn non_interactive_without_append_gets_sdk() {
        assert_eq!(get_cli_sysprompt_prefix(true, false), AGENT_SDK_PREFIX);
    }

    #[test]
    fn all_prefixes_are_distinct() {
        use std::collections::HashSet;
        let set: HashSet<&str> = CLI_SYSPROMPT_PREFIXES.iter().copied().collect();
        assert_eq!(set.len(), CLI_SYSPROMPT_PREFIXES.len());
    }
}
