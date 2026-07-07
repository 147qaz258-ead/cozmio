//! Tree-sitter AST analysis utilities for bash command security validation.
//!
//! These functions extract security-relevant information from parsed ASTs,
//! providing more accurate analysis than regex/shell-quote parsing.
//! Since Cozmio uses a hand-rolled parser (not tree-sitter WASM), these
//! operate on the parsed SimpleCommand data.

use std::collections::HashSet;

use crate::bash_security::types::{
    CompoundStructure, DangerousPatterns, QuoteContext, TreeSitterAnalysis,
};

/// Extract quote context from a command string.
///
/// Walks the command with bash quote semantics to produce three views:
/// - `with_double_quotes`: single-quoted content removed, double-quoted preserved
/// - `fully_unquoted`: all quoted content removed
/// - `unquoted_keep_quote_chars`: content removed but quote chars kept
pub fn extract_quote_context(command: &str) -> QuoteContext {
    let mut single_spans: Vec<(usize, usize)> = Vec::new();
    let mut double_spans: Vec<(usize, usize)> = Vec::new();

    let mut in_single = false;
    let mut in_double = false;
    let mut single_start: usize = 0;
    let mut double_start: usize = 0;

    let bytes = command.as_bytes();
    let mut i = 0;
    while i < bytes.len() {
        let c = bytes[i];
        if in_single {
            if c == b'\'' {
                single_spans.push((single_start, i + 1));
                in_single = false;
            }
        } else if in_double {
            if c == b'\\' && i + 1 < bytes.len() {
                i += 1; // skip escaped char
            } else if c == b'"' {
                double_spans.push((double_start, i + 1));
                in_double = false;
            }
        } else {
            if c == b'\\' && i + 1 < bytes.len() {
                i += 1; // skip escaped char
            } else if c == b'\'' {
                in_single = true;
                single_start = i;
            } else if c == b'"' {
                in_double = true;
                double_start = i;
            }
        }
        i += 1;
    }

    // Build position sets
    let single_set: HashSet<usize> = single_spans.iter().flat_map(|&(s, e)| s..e).collect();
    let double_set: HashSet<usize> = double_spans.iter().flat_map(|&(s, e)| s..e).collect();
    let double_delim_set: HashSet<usize> =
        double_spans.iter().flat_map(|&(s, e)| [s, e - 1]).collect();

    // withDoubleQuotes: remove single-quoted spans + double-quote delimiters
    let with_double_quotes: String = command
        .char_indices()
        .filter(|(i, _)| !single_set.contains(&i) && !double_delim_set.contains(&i))
        .map(|(_, c)| c)
        .collect();

    // fullyUnquoted: remove all quoted content
    let all_set: HashSet<usize> = single_set
        .iter()
        .chain(double_set.iter())
        .copied()
        .collect();
    let fully_unquoted: String = command
        .char_indices()
        .filter(|(i, _)| !single_set.contains(&i) && !double_delim_set.contains(&i))
        .map(|(_, c)| c)
        .collect();

    // unquotedKeepQuoteChars: remove content but keep delimiters
    let unquoted_keep_quote_chars: String = command
        .char_indices()
        .map(|(i, c)| {
            if all_set.contains(&i) {
                if bytes[i] == b'\'' || bytes[i] == b'"' {
                    c
                } else {
                    '\0' // marker, filtered below
                }
            } else {
                c
            }
        })
        .filter(|c| *c != '\0')
        .collect();

    QuoteContext {
        with_double_quotes,
        fully_unquoted,
        unquoted_keep_quote_chars,
    }
}

/// Extract compound command structure from a command string.
///
/// Detects &&, ||, ;, pipelines, subshells, and command groups.
pub fn extract_compound_structure(command: &str) -> CompoundStructure {
    let mut operators: Vec<String> = Vec::new();
    let mut segments: Vec<String> = Vec::new();
    let mut has_pipeline = false;
    let mut has_subshell = false;
    let mut has_command_group = false;

    // Simple detection: scan for operators outside quotes
    let qc = extract_quote_context(command);
    let scan_text = &qc.fully_unquoted;

    if scan_text.contains("&&") {
        operators.push("&&".to_string());
    }
    if scan_text.contains("||") {
        operators.push("||".to_string());
    }
    if scan_text.contains('|') && !scan_text.contains("||") {
        has_pipeline = true;
        operators.push("|".to_string());
    }
    if scan_text.contains('|') && scan_text.contains("||") {
        has_pipeline = true;
    }

    // Split into segments by operators
    let mut current = String::new();
    let chars: Vec<char> = command.chars().collect();
    let mut in_single = false;
    let mut in_double = false;
    let mut i = 0;
    while i < chars.len() {
        let c = chars[i];
        if in_single {
            if c == '\'' {
                in_single = false;
            }
            current.push(c);
        } else if in_double {
            if c == '\\' && i + 1 < chars.len() {
                current.push(c);
                i += 1;
                if i < chars.len() {
                    current.push(chars[i]);
                }
            } else if c == '"' {
                in_double = false;
                current.push(c);
            } else {
                current.push(c);
            }
        } else {
            if c == '\'' {
                in_single = true;
                current.push(c);
            } else if c == '"' {
                in_double = true;
                current.push(c);
            } else if c == '&' && i + 1 < chars.len() && chars[i + 1] == '&' {
                if !current.trim().is_empty() {
                    segments.push(current.trim().to_string());
                }
                current.clear();
                i += 1; // skip second &
            } else if c == '|' && i + 1 < chars.len() && chars[i + 1] == '|' {
                if !current.trim().is_empty() {
                    segments.push(current.trim().to_string());
                }
                current.clear();
                i += 1;
            } else if c == '|' {
                if !current.trim().is_empty() {
                    segments.push(current.trim().to_string());
                }
                current.clear();
            } else if c == ';' {
                if !current.trim().is_empty() {
                    segments.push(current.trim().to_string());
                }
                current.clear();
            } else if c == '(' {
                has_subshell = true;
                current.push(c);
            } else if c == '{' {
                has_command_group = true;
                current.push(c);
            } else {
                current.push(c);
            }
        }
        i += 1;
    }
    if !current.trim().is_empty() {
        segments.push(current.trim().to_string());
    }

    if segments.is_empty() {
        segments.push(command.to_string());
    }

    CompoundStructure {
        has_compound_operators: !operators.is_empty(),
        has_pipeline,
        has_subshell,
        has_command_group,
        operators,
        segments,
    }
}

/// Check whether the command contains actual operator nodes (;, &&, ||).
///
/// This is key for eliminating the `find -exec \;` false positive:
/// `\;` is just a word argument, not a compound operator.
pub fn has_actual_operator_nodes(command: &str) -> bool {
    let qc = extract_quote_context(command);
    let scan = &qc.fully_unquoted;
    // Look for unquoted operators
    scan.contains("&&") || scan.contains("||") || contains_unquoted_semicolon(scan)
}

fn contains_unquoted_semicolon(text: &str) -> bool {
    // A semicolon that is NOT preceded by backslash
    let bytes = text.as_bytes();
    for i in 0..bytes.len() {
        if bytes[i] == b';' {
            if i == 0 || bytes[i - 1] != b'\\' {
                return true;
            }
        }
    }
    false
}

/// Extract dangerous pattern information from a command string.
pub fn extract_dangerous_patterns(command: &str) -> DangerousPatterns {
    let qc = extract_quote_context(command);
    let unquoted = &qc.with_double_quotes;

    DangerousPatterns {
        has_command_substitution: unquoted.contains("$(") || contains_backtick_unquoted(command),
        has_process_substitution: unquoted.contains("<(") || unquoted.contains(">("),
        has_parameter_expansion: unquoted.contains("${"),
        has_arithmetic_expansion: unquoted.contains("$(("),
        has_heredoc: command.contains("<<"),
        has_unquoted_variable: has_unquoted_dollar_var(unquoted),
    }
}

fn contains_backtick_unquoted(command: &str) -> bool {
    let mut in_single = false;
    let mut in_double = false;
    for c in command.chars() {
        if in_single {
            if c == '\'' {
                in_single = false;
            }
        } else if in_double {
            if c == '"' {
                in_double = false;
            } else if c == '`' {
                return true;
            }
        } else {
            if c == '\'' {
                in_single = true;
            } else if c == '"' {
                in_double = true;
            } else if c == '`' {
                return true;
            }
        }
    }
    false
}

fn has_unquoted_dollar_var(text: &str) -> bool {
    let bytes = text.as_bytes();
    for i in 0..bytes.len() {
        if bytes[i] == b'$' && i + 1 < bytes.len() {
            let next = bytes[i + 1];
            if next.is_ascii_alphabetic() || next == b'_' || next == b'{' || next == b'(' {
                return true;
            }
        }
    }
    false
}

/// Perform complete analysis of a command.
pub fn analyze_command(command: &str) -> TreeSitterAnalysis {
    TreeSitterAnalysis {
        quote_context: extract_quote_context(command),
        compound_structure: extract_compound_structure(command),
        has_actual_operator_nodes: has_actual_operator_nodes(command),
        dangerous_patterns: extract_dangerous_patterns(command),
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn test_quote_context_simple() {
        let qc = extract_quote_context("echo 'hello' \"world\"");
        assert!(qc.fully_unquoted.contains("echo"));
        assert!(!qc.fully_unquoted.contains("hello"));
    }

    #[test]
    fn test_dangerous_patterns_cmdsub() {
        let dp = extract_dangerous_patterns("echo $(date)");
        assert!(dp.has_command_substitution);
    }

    #[test]
    fn test_dangerous_patterns_heredoc() {
        let dp = extract_dangerous_patterns("cat <<EOF");
        assert!(dp.has_heredoc);
    }

    #[test]
    fn test_compound_structure_and() {
        let cs = extract_compound_structure("a && b");
        assert!(cs.has_compound_operators);
    }

    #[test]
    fn test_has_actual_operators() {
        assert!(has_actual_operator_nodes("a && b"));
        assert!(!has_actual_operator_nodes("find -exec \\;"));
    }
}
