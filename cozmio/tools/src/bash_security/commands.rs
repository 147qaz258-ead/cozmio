//! Legacy command splitting (shell-quote fallback).
//!
//! This module provides command splitting and output redirection extraction
//! using a simplified shell tokenizer. It serves as the fallback path when
//! the AST-based parser is unavailable.

use crate::bash_security::shell_quote;

/// Redirection operator type.
#[derive(Debug, Clone, PartialEq, Eq)]
pub enum RedirectionOp {
    Write,
    Append,
}

/// An output redirection.
#[derive(Debug, Clone)]
pub struct Redirection {
    pub target: String,
    pub operator: RedirectionOp,
}

/// Result of extracting output redirections.
#[derive(Debug, Clone)]
pub struct RedirectionExtractionResult {
    pub command_without_redirections: String,
    pub redirections: Vec<Redirection>,
    pub has_dangerous_redirection: bool,
}

/// Supported control operators for command list separation.
const COMMAND_LIST_SEPARATORS: &[&str] = &["&&", "||", ";", ";;", "|"];

/// All supported control operators (includes redirect operators).
const ALL_SUPPORTED_CONTROL_OPERATORS: &[&str] = &["&&", "||", ";", ";;", "|", ">&", ">", ">>"];

/// Split a command string into parts with operators preserved.
///
/// Uses the shell tokenizer to split a command into strings and operators,
/// handling quotes, escapes, and heredocs.
pub fn split_command_with_operators(command: &str) -> Vec<String> {
    if command.is_empty() {
        return Vec::new();
    }

    // Join continuation lines first
    let joined = join_continuation_lines(command);

    // Try to parse with our shell tokenizer
    match shell_quote::try_parse_shell_command(&joined) {
        shell_quote::ShellParseResult::Success(tokens) => {
            let parts: Vec<String> = tokens
                .iter()
                .map(|entry| match entry {
                    shell_quote::ParseEntry::String(s) => s.clone(),
                    shell_quote::ParseEntry::Operator { op } => op.clone(),
                    shell_quote::ParseEntry::Glob { pattern } => pattern.clone(),
                    shell_quote::ParseEntry::Comment { text } => format!("#{}", text),
                })
                .collect();
            parts
        }
        shell_quote::ShellParseResult::Failure(_) => {
            // Fallback: treat entire command as one string
            vec![joined]
        }
    }
}

/// Legacy command splitting (deprecated, for fallback only).
///
/// Splits a command into individual commands based on shell operators,
/// then strips redirections.
pub fn split_command_deprecated(command: &str) -> Vec<String> {
    let parts = split_command_with_operators(command);

    let mut result: Vec<Option<String>> = parts.into_iter().map(Some).collect();

    // Handle redirections
    let allowed_fds: &[&str] = &["0", "1", "2"];
    for i in 0..result.len() {
        if result[i].is_none() {
            continue;
        }
        let part = match &result[i] {
            Some(p) => p.clone(),
            None => continue,
        };

        if part == ">&" || part == ">" || part == ">>" {
            let next_part = result.get(i + 1).and_then(|p| p.as_deref());

            if let Some(next) = next_part {
                // FD redirect: 2>&1
                if part == ">&" && allowed_fds.contains(&next) {
                    result[i] = None;
                    result[i + 1] = None;
                }
                // Simple file redirect
                else if (part == ">" || part == ">>") && is_static_redirect_target(next) {
                    // Strip FD prefix from previous part
                    if i > 0 {
                        if let Some(prev) = &result[i - 1] {
                            let trimmed = prev.trim();
                            if trimmed.len() >= 3
                                && allowed_fds.contains(
                                    &trimmed.chars().last().unwrap_or(' ').to_string().as_str(),
                                )
                                && trimmed.chars().nth_back(1) == Some(' ')
                            {
                                result[i - 1] = Some(trimmed[..trimmed.len() - 2].to_string());
                            }
                        }
                    }
                    result[i] = None;
                    result[i + 1] = None;
                }
            }
        }
    }

    let string_parts: Vec<String> = result
        .into_iter()
        .filter_map(|p| p)
        .filter(|s| !s.is_empty())
        .collect();

    filter_control_operators(&string_parts)
}

/// Filter out control operators from a list of command parts.
pub fn filter_control_operators(parts: &[String]) -> Vec<String> {
    parts
        .iter()
        .filter(|part| !ALL_SUPPORTED_CONTROL_OPERATORS.contains(&part.as_str()))
        .cloned()
        .collect()
}

/// Extract output redirections from a command.
pub fn extract_output_redirections(cmd: &str) -> RedirectionExtractionResult {
    if !cmd.contains('>') {
        return RedirectionExtractionResult {
            command_without_redirections: cmd.to_string(),
            redirections: Vec::new(),
            has_dangerous_redirection: false,
        };
    }

    let joined = join_continuation_lines(cmd);

    match shell_quote::try_parse_shell_command(&joined) {
        shell_quote::ShellParseResult::Success(tokens) => {
            let mut redirections: Vec<Redirection> = Vec::new();
            let mut has_dangerous = false;
            let mut kept: Vec<String> = Vec::new();

            for i in 0..tokens.len() {
                let entry = &tokens[i];
                let next = tokens.get(i + 1);

                match entry {
                    shell_quote::ParseEntry::Operator { op } if op == ">" || op == ">>" => {
                        if let Some(shell_quote::ParseEntry::String(target)) = next {
                            if is_static_redirect_target(target) {
                                redirections.push(Redirection {
                                    target: target.clone(),
                                    operator: if op == ">>" {
                                        RedirectionOp::Append
                                    } else {
                                        RedirectionOp::Write
                                    },
                                });
                                // Skip the target in the next iteration
                            } else if has_dangerous_expansion(target) {
                                has_dangerous = true;
                                kept.push(op.clone());
                            } else {
                                kept.push(op.clone());
                            }
                        } else {
                            kept.push(op.clone());
                        }
                    }
                    shell_quote::ParseEntry::String(s) => {
                        kept.push(s.clone());
                    }
                    shell_quote::ParseEntry::Operator { op } => {
                        kept.push(op.clone());
                    }
                    shell_quote::ParseEntry::Glob { pattern } => {
                        kept.push(pattern.clone());
                    }
                    shell_quote::ParseEntry::Comment { text } => {
                        kept.push(format!("#{}", text));
                    }
                }
            }

            RedirectionExtractionResult {
                command_without_redirections: kept.join(" "),
                redirections,
                has_dangerous_redirection: has_dangerous,
            }
        }
        shell_quote::ShellParseResult::Failure(_) => RedirectionExtractionResult {
            command_without_redirections: cmd.to_string(),
            redirections: Vec::new(),
            has_dangerous_redirection: true,
        },
    }
}

/// Check if a redirect target is a simple static file path.
fn is_static_redirect_target(target: &str) -> bool {
    if target.is_empty() {
        return false;
    }
    if target.contains(char::is_whitespace) || target.contains('\'') || target.contains('"') {
        return false;
    }
    if target.starts_with('#') || target.starts_with('!') || target.starts_with('=') {
        return false;
    }
    !target.contains('$')
        && !target.contains('`')
        && !target.contains('*')
        && !target.contains('?')
        && !target.contains('[')
        && !target.contains('{')
        && !target.contains('~')
        && !target.contains('(')
        && !target.contains('<')
        && !target.starts_with('&')
}

/// Check if a target has dangerous shell expansion.
fn has_dangerous_expansion(target: &str) -> bool {
    target.contains('$')
        || target.contains('`')
        || target.contains('*')
        || target.contains('?')
        || target.contains('[')
        || target.contains('{')
        || target.starts_with('!')
        || target.starts_with('=')
        || target.starts_with('~')
}

fn join_continuation_lines(command: &str) -> String {
    let mut result = String::new();
    let chars: Vec<char> = command.chars().collect();
    let mut i = 0;

    while i < chars.len() {
        if chars[i] == '\\' && i + 1 < chars.len() && chars[i + 1] == '\n' {
            // Count preceding backslashes
            let mut bs_count = 1;
            let mut j = i;
            while j > 0 && chars[j - 1] == '\\' {
                bs_count += 1;
                j -= 1;
            }
            // Adjust: we already counted the one at position i
            // Odd count = continuation, even = literal
            let actual_bs = {
                let mut count = 0;
                let mut k = i;
                while k > 0 && chars[k - 1] == '\\' {
                    count += 1;
                    k -= 1;
                }
                count
            };
            if actual_bs % 2 == 1 {
                // Continuation: skip the backslash and newline
                // But keep even preceding backslashes
                for _ in 0..(actual_bs - 1) {
                    result.push('\\');
                }
                i += 2; // skip \ and \n
            } else {
                result.push(chars[i]);
                i += 1;
            }
        } else {
            result.push(chars[i]);
            i += 1;
        }
    }

    result
}

/// Check if a command is a help command.
pub fn is_help_command(command: &str) -> bool {
    let trimmed = command.trim();
    if !trimmed.ends_with("--help") {
        return false;
    }
    if trimmed.contains('"') || trimmed.contains('\'') {
        return false;
    }

    let parts: Vec<&str> = trimmed.split_whitespace().collect();
    let mut found_help = false;
    for part in &parts {
        if part.starts_with('-') {
            if *part == "--help" {
                found_help = true;
            } else {
                return false;
            }
        } else if !part.chars().all(|c| c.is_ascii_alphanumeric()) {
            return false;
        }
    }
    found_help
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn test_split_simple() {
        let parts = split_command_with_operators("echo hello world");
        assert!(parts.contains(&"echo".to_string()));
    }

    #[test]
    fn test_split_pipe() {
        let parts = split_command_with_operators("echo hello | grep world");
        assert!(parts.contains(&"|".to_string()));
    }

    #[test]
    fn test_extract_redirections() {
        let result = extract_output_redirections("echo hello > output.txt");
        assert_eq!(result.redirections.len(), 1);
        assert_eq!(result.redirections[0].target, "output.txt");
    }

    #[test]
    fn test_is_help_command() {
        assert!(is_help_command("python --help"));
        assert!(!is_help_command("python --version"));
    }
}
