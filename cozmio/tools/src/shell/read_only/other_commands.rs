//! Docker, ripgrep, and pyright read-only command definitions.
//!
//! Additional read-only command configurations for tools that work
//! identically across shell types.

use super::git_shared_flags::merge_flags;
use super::types::{ExternalCommandConfig, FlagArgType};

/// Docker read-only commands.
pub fn docker_read_only_commands() -> Vec<(String, ExternalCommandConfig)> {
    vec![
        (
            "docker logs".to_string(),
            ExternalCommandConfig {
                safe_flags: merge_flags(&[&[
                    ("--follow", FlagArgType::None),
                    ("-f", FlagArgType::None),
                    ("--tail", FlagArgType::String),
                    ("-n", FlagArgType::String),
                    ("--timestamps", FlagArgType::None),
                    ("-t", FlagArgType::None),
                    ("--since", FlagArgType::String),
                    ("--until", FlagArgType::String),
                    ("--details", FlagArgType::None),
                ]]),
                ..Default::default()
            },
        ),
        (
            "docker inspect".to_string(),
            ExternalCommandConfig {
                safe_flags: merge_flags(&[&[
                    ("--format", FlagArgType::String),
                    ("-f", FlagArgType::String),
                    ("--type", FlagArgType::String),
                    ("--size", FlagArgType::None),
                    ("-s", FlagArgType::None),
                ]]),
                ..Default::default()
            },
        ),
    ]
}

/// Ripgrep (rg) read-only commands.
pub fn ripgrep_read_only_commands() -> Vec<(String, ExternalCommandConfig)> {
    vec![(
        "rg".to_string(),
        ExternalCommandConfig {
            safe_flags: merge_flags(&[&[
                // Pattern flags
                ("-e", FlagArgType::String),
                ("--regexp", FlagArgType::String),
                ("-f", FlagArgType::String),
                // Common search options
                ("-i", FlagArgType::None),
                ("--ignore-case", FlagArgType::None),
                ("-S", FlagArgType::None),
                ("--smart-case", FlagArgType::None),
                ("-F", FlagArgType::None),
                ("--fixed-strings", FlagArgType::None),
                ("-w", FlagArgType::None),
                ("--word-regexp", FlagArgType::None),
                ("-v", FlagArgType::None),
                ("--invert-match", FlagArgType::None),
                // Output options
                ("-c", FlagArgType::None),
                ("--count", FlagArgType::None),
                ("-l", FlagArgType::None),
                ("--files-with-matches", FlagArgType::None),
                ("--files-without-match", FlagArgType::None),
                ("-n", FlagArgType::None),
                ("--line-number", FlagArgType::None),
                ("-o", FlagArgType::None),
                ("--only-matching", FlagArgType::None),
                ("-A", FlagArgType::Number),
                ("--after-context", FlagArgType::Number),
                ("-B", FlagArgType::Number),
                ("--before-context", FlagArgType::Number),
                ("-C", FlagArgType::Number),
                ("--context", FlagArgType::Number),
                ("-H", FlagArgType::None),
                ("-h", FlagArgType::None),
                ("--heading", FlagArgType::None),
                ("--no-heading", FlagArgType::None),
                ("-q", FlagArgType::None),
                ("--quiet", FlagArgType::None),
                ("--column", FlagArgType::None),
                // File filtering
                ("-g", FlagArgType::String),
                ("--glob", FlagArgType::String),
                ("-t", FlagArgType::String),
                ("--type", FlagArgType::String),
                ("-T", FlagArgType::String),
                ("--type-not", FlagArgType::String),
                ("--type-list", FlagArgType::None),
                ("--hidden", FlagArgType::None),
                ("--no-ignore", FlagArgType::None),
                ("-u", FlagArgType::None),
                // Common options
                ("-m", FlagArgType::Number),
                ("--max-count", FlagArgType::Number),
                ("-d", FlagArgType::Number),
                ("--max-depth", FlagArgType::Number),
                ("-a", FlagArgType::None),
                ("--text", FlagArgType::None),
                ("-z", FlagArgType::None),
                ("-L", FlagArgType::None),
                ("--follow", FlagArgType::None),
                // Display options
                ("--color", FlagArgType::String),
                ("--json", FlagArgType::None),
                ("--stats", FlagArgType::None),
                // Help and version
                ("--help", FlagArgType::None),
                ("--version", FlagArgType::None),
                ("--debug", FlagArgType::None),
            ]]),
            ..Default::default()
        },
    )]
}

/// Pyright read-only commands.
pub fn pyright_read_only_commands() -> Vec<(String, ExternalCommandConfig)> {
    vec![(
        "pyright".to_string(),
        ExternalCommandConfig {
            respects_double_dash: false, // pyright treats -- as a file path
            safe_flags: merge_flags(&[&[
                ("--outputjson", FlagArgType::None),
                ("--project", FlagArgType::String),
                ("-p", FlagArgType::String),
                ("--pythonversion", FlagArgType::String),
                ("--pythonplatform", FlagArgType::String),
                ("--typeshedpath", FlagArgType::String),
                ("--venvpath", FlagArgType::String),
                ("--level", FlagArgType::String),
                ("--stats", FlagArgType::None),
                ("--verbose", FlagArgType::None),
                ("--version", FlagArgType::None),
                ("--dependencies", FlagArgType::None),
                ("--warnings", FlagArgType::None),
            ]]),
            additional_command_is_dangerous: Some(pyright_is_dangerous),
            ..Default::default()
        },
    )]
}

/// Callback: pyright — block --watch / -w flags.
fn pyright_is_dangerous(_raw_command: &str, args: &[&str]) -> bool {
    args.iter().any(|t| *t == "--watch" || *t == "-w")
}

/// Cross-platform external tools that work the same in bash and PowerShell on Windows.
pub const EXTERNAL_READONLY_COMMANDS: &[&str] = &["docker ps", "docker images"];

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn docker_commands_non_empty() {
        assert!(!docker_read_only_commands().is_empty());
    }

    #[test]
    fn ripgrep_commands_non_empty() {
        assert!(!ripgrep_read_only_commands().is_empty());
    }

    #[test]
    fn pyright_blocks_watch() {
        let is_dangerous = pyright_is_dangerous("pyright", &["--watch"]);
        assert!(is_dangerous);
    }

    #[test]
    fn pyright_allows_normal() {
        let is_dangerous = pyright_is_dangerous("pyright", &["--outputjson"]);
        assert!(!is_dangerous);
    }
}
