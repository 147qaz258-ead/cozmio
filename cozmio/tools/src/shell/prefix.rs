//! Command prefix extraction using LLM.
//!
//! This module provides a factory for creating command prefix extractors
//! that can be used by different shell tools. The core logic (LLM query,
//! response validation) is shared, while tool-specific aspects (examples,
//! pre-checks) are configurable.
//!
//! NOTE: The actual LLM query implementation requires the model client
//! infrastructure. This module provides the types and structure; the
//! query function is a TODO stub.

use std::collections::HashMap;
use std::sync::Mutex;

use once_cell::sync::Lazy;

/// Shell executables that must never be accepted as bare prefixes.
pub static DANGEROUS_SHELL_PREFIXES_SET: Lazy<std::collections::HashSet<&'static str>> =
    Lazy::new(|| {
        [
            "sh",
            "bash",
            "zsh",
            "fish",
            "csh",
            "tcsh",
            "ksh",
            "dash",
            "cmd",
            "cmd.exe",
            "powershell",
            "powershell.exe",
            "pwsh",
            "pwsh.exe",
            "bash.exe",
        ]
        .into_iter()
        .collect()
    });

/// Result of command prefix extraction.
#[derive(Debug, Clone)]
pub struct CommandPrefixResult {
    /// The detected command prefix, or None if no prefix could be determined.
    pub command_prefix: Option<String>,
}

/// Result including subcommand prefixes for compound commands.
#[derive(Debug, Clone)]
pub struct CommandSubcommandPrefixResult {
    /// The main command prefix result.
    pub prefix: CommandPrefixResult,
    /// Subcommand prefix results.
    pub subcommand_prefixes: HashMap<String, CommandPrefixResult>,
}

/// Configuration for creating a command prefix extractor.
#[derive(Debug, Clone)]
pub struct PrefixExtractorConfig {
    /// Tool name for logging and warning messages.
    pub tool_name: String,
    /// The policy spec containing examples for the LLM.
    pub policy_spec: String,
    /// Analytics event name for logging.
    pub event_name: String,
    /// Optional pre-check function that can short-circuit the LLM call.
    pub pre_check: Option<fn(&str) -> Option<CommandPrefixResult>>,
}

/// Creates a memoized command prefix extractor function.
///
/// Uses two-layer memoization: the outer memoized function creates the promise
/// and attaches a .catch handler that evicts the cache entry on rejection.
/// This prevents aborted or failed LLM calls from poisoning future lookups.
///
/// Bounded to 200 entries via LRU to prevent unbounded growth in heavy sessions.
///
/// NOTE: The actual LLM query is a TODO stub. Returns None for all commands
/// until the model client infrastructure is available.
pub fn create_command_prefix_extractor(
    _config: PrefixExtractorConfig,
) -> impl Fn(&str) -> Option<CommandPrefixResult> {
    // TODO: Implement LLM-based prefix extraction when model client is available.
    // For now, return a stub that always returns None.
    |_command: &str| None
}

/// Creates a memoized function to get prefixes for compound commands with subcommands.
///
/// NOTE: The actual implementation is a TODO stub.
pub fn create_subcommand_prefix_extractor(
    _get_prefix: impl Fn(&str) -> Option<CommandPrefixResult>,
    _split_command: fn(&str) -> Vec<String>,
) -> impl Fn(&str) -> Option<CommandSubcommandPrefixResult> {
    |_command: &str| None
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn dangerous_prefixes_set_contains_bash() {
        assert!(DANGEROUS_SHELL_PREFIXES_SET.contains("bash"));
        assert!(DANGEROUS_SHELL_PREFIXES_SET.contains("powershell"));
        assert!(DANGEROUS_SHELL_PREFIXES_SET.contains("pwsh.exe"));
    }

    #[test]
    fn stub_extractor_returns_none() {
        let config = PrefixExtractorConfig {
            tool_name: cozmio_core::constants::tools::BASH_TOOL_NAME.to_string(),
            policy_spec: "".to_string(),
            event_name: "test".to_string(),
            pre_check: None,
        };
        let extractor = create_command_prefix_extractor(config);
        assert!(extractor("git status").is_none());
    }
}
