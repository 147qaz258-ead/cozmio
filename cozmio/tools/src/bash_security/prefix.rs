//! Command prefix extraction.
//!
//! Determines the command prefix for bash permission matching.
//! A prefix like "git push" allows the user to approve all `git push`
//! commands without approving `git push --force` specifically.

use crate::bash_security::commands;

/// Get the command prefix for permission matching.
///
/// Returns the shortest unambiguous prefix that identifies the command.
/// Examples:
/// - "git status" → "git status"
/// - "git commit -m msg" → "git commit"
/// - "echo hello" → "echo"
/// - "npm run lint" → "npm run lint" (wrapper with subcommand)
pub fn get_command_prefix(command: &str) -> Option<String> {
    let trimmed = command.trim();

    // Help commands are safe to allow as-is
    if is_help_command(trimmed) {
        return Some(trimmed.to_string());
    }

    // Split into subcommands by operators
    let subcommands = commands::split_command_deprecated(trimmed);
    if subcommands.is_empty() {
        return None;
    }

    // Get prefix for the first subcommand
    get_single_command_prefix(&subcommands[0])
}

/// Check if a command is a help command (e.g., "foo --help").
fn is_help_command(command: &str) -> bool {
    if !command.ends_with("--help") {
        return false;
    }
    if command.contains('"') || command.contains('\'') {
        return false;
    }

    let parts: Vec<&str> = command.split_whitespace().collect();
    if parts.is_empty() {
        return false;
    }

    for part in &parts {
        if part.starts_with('-') {
            if *part != "--help" {
                return false;
            }
        } else if !part.chars().all(|c| c.is_ascii_alphanumeric()) {
            return false;
        }
    }

    parts.contains(&"--help")
}

/// Get the prefix for a single command (no compound operators).
fn get_single_command_prefix(command: &str) -> Option<String> {
    let parts: Vec<&str> = command.split_whitespace().collect();
    if parts.is_empty() {
        return None;
    }

    // Collect env var prefixes
    let mut env_prefix: Vec<&str> = Vec::new();
    let mut idx = 0;
    while idx < parts.len() {
        let part = parts[idx];
        if is_env_var_assignment(part) {
            env_prefix.push(part);
            idx += 1;
        } else {
            break;
        }
    }

    if idx >= parts.len() {
        return None;
    }

    // The command name
    let cmd_name = parts[idx];
    idx += 1;

    // Known wrapper commands that take a subcommand as the next arg
    let wrapper_commands = ["timeout", "nohup", "time", "nice", "env", "sudo", "stdbuf"];

    if wrapper_commands.contains(&cmd_name) {
        // Skip wrapper args until we find the real command
        // For timeout: skip duration arg
        if cmd_name == "timeout" && idx < parts.len() {
            // Skip flags
            while idx < parts.len() && parts[idx].starts_with('-') {
                idx += 1;
                // Some flags take values
                if idx < parts.len() && !parts[idx].starts_with('-') {
                    idx += 1;
                }
            }
            // Skip duration
            if idx < parts.len() {
                idx += 1;
            }
        } else if cmd_name == "nice" {
            if idx < parts.len() && parts[idx].starts_with('-') {
                idx += 1; // skip -n
                if idx < parts.len() {
                    idx += 1; // skip value
                }
            }
        } else if cmd_name == "env" {
            // Skip VAR=val and flags
            while idx < parts.len() {
                if is_env_var_assignment(parts[idx]) {
                    idx += 1;
                } else if parts[idx].starts_with('-') && parts[idx] != "-S" {
                    idx += 1;
                } else {
                    break;
                }
            }
        } else {
            // nohup, time, sudo - just skip to next arg
        }

        if idx < parts.len() {
            let inner = parts[idx..].join(" ");
            if let Some(inner_prefix) = get_single_command_prefix(&inner) {
                let prefix = if env_prefix.is_empty() {
                    format!("{} {}", cmd_name, inner_prefix)
                } else {
                    format!("{} {} {}", env_prefix.join(" "), cmd_name, inner_prefix)
                };
                return Some(prefix);
            }
        }
    }

    // Known subcommand patterns
    let subcommand_commands = ["git", "docker", "kubectl", "npm", "yarn", "cargo", "go"];

    if subcommand_commands.contains(&cmd_name) && idx < parts.len() {
        let subcmd = parts[idx];
        // Only include subcommand if it doesn't start with -
        if !subcmd.starts_with('-') {
            let prefix = if env_prefix.is_empty() {
                format!("{} {}", cmd_name, subcmd)
            } else {
                format!("{} {} {}", env_prefix.join(" "), cmd_name, subcmd)
            };
            return Some(prefix);
        }
    }

    // Default: just the command name
    if env_prefix.is_empty() {
        Some(cmd_name.to_string())
    } else {
        Some(format!("{} {}", env_prefix.join(" "), cmd_name))
    }
}

fn is_env_var_assignment(s: &str) -> bool {
    let eq_pos = match s.find('=') {
        Some(p) => p,
        None => return false,
    };
    if eq_pos == 0 {
        return false;
    }
    let name = &s[..eq_pos];
    name.chars()
        .next()
        .map_or(false, |c| c.is_ascii_alphabetic() || c == '_')
        && name.chars().all(|c| c.is_ascii_alphanumeric() || c == '_')
}

/// Get prefixes for a compound command (with && / || / ;).
///
/// For compound commands, computes per-subcommand prefixes.
pub fn get_compound_command_prefixes(command: &str) -> Vec<String> {
    let subcommands = commands::split_command_deprecated(command);
    if subcommands.len() <= 1 {
        return get_command_prefix(command).into_iter().collect();
    }

    let mut prefixes: Vec<String> = Vec::new();
    for subcmd in &subcommands {
        if let Some(prefix) = get_command_prefix(subcmd) {
            prefixes.push(prefix);
        }
    }

    // Group by root command and collapse via LCP
    let mut groups: std::collections::HashMap<String, Vec<String>> =
        std::collections::HashMap::new();
    for prefix in &prefixes {
        let root = prefix.split(' ').next().unwrap_or(prefix).to_string();
        groups.entry(root).or_default().push(prefix.clone());
    }

    groups.values().map(|g| longest_common_prefix(g)).collect()
}

fn longest_common_prefix(strings: &[String]) -> String {
    if strings.is_empty() {
        return String::new();
    }
    if strings.len() == 1 {
        return strings[0].clone();
    }

    let first_words: Vec<&str> = strings[0].split(' ').collect();
    let mut common = first_words.len();

    for s in &strings[1..] {
        let other_words: Vec<&str> = s.split(' ').collect();
        let mut shared = 0;
        while shared < common
            && shared < other_words.len()
            && first_words[shared] == other_words[shared]
        {
            shared += 1;
        }
        common = shared;
    }

    first_words[..std::cmp::max(1, common)].join(" ")
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn test_simple_command_prefix() {
        assert_eq!(get_command_prefix("echo hello"), Some("echo".to_string()));
    }

    #[test]
    fn test_git_subcommand() {
        assert_eq!(
            get_command_prefix("git status"),
            Some("git status".to_string())
        );
    }

    #[test]
    fn test_git_commit() {
        assert_eq!(
            get_command_prefix("git commit -m msg"),
            Some("git commit".to_string())
        );
    }

    #[test]
    fn test_help_command() {
        assert_eq!(
            get_command_prefix("python --help"),
            Some("python --help".to_string())
        );
    }

    #[test]
    fn test_env_var_prefix() {
        let result = get_command_prefix("FOO=bar ls -la");
        assert!(result.is_some());
        assert!(result.as_ref().unwrap().contains("ls"));
    }
}
