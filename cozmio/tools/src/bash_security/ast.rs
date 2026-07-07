//! AST-based bash command security parser — pre-checks and entry point.
//!
//! Implements [`parse_for_security`] which extracts `SimpleCommand` structs from
//! bash command strings. Fail-closed design: any construct not explicitly
//! allowlisted causes the command to be classified as too-complex, routing it
//! through the permission prompt flow.
//!
//! This module handles pre-checks (control chars, unicode whitespace, zsh
//! syntax, brace obfuscation) and delegates the recursive walk to
//! [`ast_walk::walk_program`].

use once_cell::sync::Lazy;
use regex::Regex;

use crate::bash_security::ast_walk;
use crate::bash_security::types::{ParseForSecurityResult, MAX_COMMAND_LENGTH};

// ---------------------------------------------------------------------------
// Pre-check regexes (compiled once)
// ---------------------------------------------------------------------------

/// Control characters that bash silently drops but confuse static analysis.
/// Includes 0x00-0x08, 0x0B-0x1F, 0x7F. CR (0x0D) is included: tree-sitter
/// treats CR as a word separator but bash's default IFS does not include CR.
static CONTROL_CHAR_RE: Lazy<Regex> =
    Lazy::new(|| Regex::new(r"[\x00-\x08\x0B-\x1F\x7F]").expect("control char regex"));

/// Unicode whitespace beyond ASCII: NBSP, zero-width spaces, line/paragraph
/// separators, BOM. Render invisibly in terminals but bash treats as literal
/// word characters — static analysis can't see them.
static UNICODE_WHITESPACE_RE: Lazy<Regex> =
    Lazy::new(|| Regex::new(r"[   -​    　﻿]").expect("unicode whitespace regex"));

/// Backslash immediately before whitespace. bash treats `\ ` as a literal
/// space inside the current word, but our parser returns the raw text with
/// the backslash present. Also matches `\<nonws>\n` (line continuation).
static BACKSLASH_WHITESPACE_RE: Lazy<Regex> =
    Lazy::new(|| Regex::new(r"\\[ \t]|[^ \t\n\\]\\\n").expect("backslash whitespace regex"));

/// Zsh dynamic named directory expansion: `~[name]`. Invokes the
/// zsh_directory_name hook which can run arbitrary code.
static ZSH_TILDE_BRACKET_RE: Lazy<Regex> =
    Lazy::new(|| Regex::new(r"~\[").expect("zsh tilde bracket regex"));

/// Zsh EQUALS expansion: word-initial `=cmd` expands to the absolute path of
/// `cmd` (equivalent to `$(which cmd)`). Only matches word-initial `=`
/// followed by a command-name char.
static ZSH_EQUALS_EXPANSION_RE: Lazy<Regex> =
    Lazy::new(|| Regex::new(r"(?:^|[\s;&|])=[a-zA-Z_]").expect("zsh equals expansion regex"));

/// Brace character combined with quote characters. Constructions like
/// `{a'}',b}` use quoted braces inside brace expansion context to obfuscate
/// the expansion from regex-based detection.
static BRACE_WITH_QUOTE_RE: Lazy<Regex> =
    Lazy::new(|| Regex::new(r#"\{[^}]*['"]"#).expect("brace with quote regex"));

// ---------------------------------------------------------------------------
// Safe env vars and shell keywords (shared with ast_walk)
// ---------------------------------------------------------------------------

/// Known-safe environment variables whose values are controlled by the
/// shell/OS. Safe to reference inside double-quoted strings.
const SAFE_ENV_VARS: &[&str] = &[
    "HOME",
    "PWD",
    "OLDPWD",
    "USER",
    "LOGNAME",
    "SHELL",
    "PATH",
    "HOSTNAME",
    "UID",
    "EUID",
    "PPID",
    "RANDOM",
    "SECONDS",
    "LINENO",
    "TMPDIR",
    "BASH_VERSION",
    "BASHPID",
    "SHLVL",
    "HISTFILE",
    "IFS",
];

/// Special shell variables ($?, $$, $!, $#, $0, $-).
const SPECIAL_VAR_NAMES: &[&str] = &["?", "$", "!", "#", "0", "-"];

/// Shell reserved keywords that can never be legitimate command names.
const SHELL_KEYWORDS: &[&str] = &[
    "if", "then", "else", "elif", "fi", "while", "until", "for", "do", "done", "case", "esac",
    "select", "in", "function", "time", "coproc",
];

/// Check if a variable name is a known-safe environment variable.
pub fn is_safe_env_var(name: &str) -> bool {
    SAFE_ENV_VARS.contains(&name)
}

/// Check if a variable name is a special shell variable ($?, $$, etc.).
pub fn is_special_var(name: &str) -> bool {
    SPECIAL_VAR_NAMES.contains(&name)
}

/// Check if a word is a shell reserved keyword.
pub fn is_shell_keyword(word: &str) -> bool {
    SHELL_KEYWORDS.contains(&word)
}

/// Check if a word contains brace expansion syntax (`{a,b}` or `{a..b}`).
pub fn has_brace_expansion(word: &str) -> bool {
    if !word.contains('{') || !word.contains('}') {
        return false;
    }
    static BRACE_EXPANSION_RE: Lazy<Regex> =
        Lazy::new(|| Regex::new(r"\{[^{}\s]*(,|\.\.)[^{}\s]*\}").expect("brace expansion regex"));
    BRACE_EXPANSION_RE.is_match(word)
}

// ---------------------------------------------------------------------------
// Brace masking for quoted contexts
// ---------------------------------------------------------------------------

/// Mask `{` characters that appear inside single- or double-quoted contexts.
/// Brace expansion is impossible inside quotes, so masking `{` in either is
/// safe. Uses a single-pass bash-aware quote-state scanner.
fn mask_braces_in_quoted_contexts(cmd: &str) -> String {
    // Fast path: no `{` → nothing to mask.
    if !cmd.contains('{') {
        return cmd.to_string();
    }

    let mut out = String::with_capacity(cmd.len());
    let mut in_single = false;
    let mut in_double = false;
    let chars: Vec<char> = cmd.chars().collect();
    let mut i = 0;

    while i < chars.len() {
        let c = chars[i];
        if in_single {
            if c == '\'' {
                in_single = false;
            }
            out.push(if c == '{' { ' ' } else { c });
            i += 1;
        } else if in_double {
            // Inside double quotes, backslash escapes double-quote and backslash.
            if c == '\\' && i + 1 < chars.len() && (chars[i + 1] == '"' || chars[i + 1] == '\\') {
                out.push(c);
                out.push(chars[i + 1]);
                i += 2;
            } else {
                if c == '"' {
                    in_double = false;
                }
                out.push(if c == '{' { ' ' } else { c });
                i += 1;
            }
        } else {
            // Unquoted: `\` escapes any next char.
            if c == '\\' && i + 1 < chars.len() {
                out.push(c);
                out.push(chars[i + 1]);
                i += 2;
            } else {
                if c == '\'' {
                    in_single = true;
                } else if c == '"' {
                    in_double = true;
                }
                out.push(c);
                i += 1;
            }
        }
    }
    out
}

// ---------------------------------------------------------------------------
// Public entry point
// ---------------------------------------------------------------------------

/// Parse a bash command string and extract a flat list of simple commands.
///
/// Returns `TooComplex` if the command uses any shell feature we can't
/// statically analyze. Returns `ParseUnavailable` only if the parser itself
/// cannot run (not applicable for our hand-rolled parser, but kept for API
/// compatibility).
pub fn parse_for_security(cmd: &str) -> ParseForSecurityResult {
    // Empty string → no commands.
    if cmd.is_empty() {
        return ParseForSecurityResult::Simple {
            commands: Vec::new(),
        };
    }

    // Length gate: reject absurdly long commands.
    if cmd.len() > MAX_COMMAND_LENGTH {
        return ParseForSecurityResult::TooComplex {
            reason: format!(
                "Command exceeds maximum length ({} > {})",
                cmd.len(),
                MAX_COMMAND_LENGTH
            ),
            node_type: None,
        };
    }

    // Pre-checks: characters that cause parser/bash differentials.
    if CONTROL_CHAR_RE.is_match(cmd) {
        return ParseForSecurityResult::TooComplex {
            reason: "Contains control characters".to_string(),
            node_type: None,
        };
    }
    if UNICODE_WHITESPACE_RE.is_match(cmd) {
        return ParseForSecurityResult::TooComplex {
            reason: "Contains Unicode whitespace".to_string(),
            node_type: None,
        };
    }
    if BACKSLASH_WHITESPACE_RE.is_match(cmd) {
        return ParseForSecurityResult::TooComplex {
            reason: "Contains backslash-escaped whitespace".to_string(),
            node_type: None,
        };
    }
    if ZSH_TILDE_BRACKET_RE.is_match(cmd) {
        return ParseForSecurityResult::TooComplex {
            reason: "Contains zsh ~[ dynamic directory syntax".to_string(),
            node_type: None,
        };
    }
    if ZSH_EQUALS_EXPANSION_RE.is_match(cmd) {
        return ParseForSecurityResult::TooComplex {
            reason: "Contains zsh =cmd equals expansion".to_string(),
            node_type: None,
        };
    }
    let masked = mask_braces_in_quoted_contexts(cmd);
    if BRACE_WITH_QUOTE_RE.is_match(&masked) {
        return ParseForSecurityResult::TooComplex {
            reason: "Contains brace with quote character (expansion obfuscation)".to_string(),
            node_type: None,
        };
    }

    let trimmed = cmd.trim();
    if trimmed.is_empty() {
        return ParseForSecurityResult::Simple {
            commands: Vec::new(),
        };
    }

    // Delegate to the recursive walker.
    ast_walk::walk_program(trimmed)
}

// ---------------------------------------------------------------------------
// Tests
// ---------------------------------------------------------------------------

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn empty_command_is_simple() {
        let result = parse_for_security("");
        assert!(matches!(result, ParseForSecurityResult::Simple { .. }));
    }

    #[test]
    fn whitespace_only_is_simple() {
        let result = parse_for_security("   ");
        assert!(
            matches!(result, ParseForSecurityResult::Simple { commands } if commands.is_empty())
        );
    }

    #[test]
    fn control_char_is_too_complex() {
        let result = parse_for_security("echo\x00hello");
        assert!(matches!(result, ParseForSecurityResult::TooComplex { .. }));
    }

    #[test]
    fn unicode_whitespace_is_too_complex() {
        let result = parse_for_security("echo\u{00A0}hello");
        assert!(matches!(result, ParseForSecurityResult::TooComplex { .. }));
    }

    #[test]
    fn backslash_space_is_too_complex() {
        let result = parse_for_security("cat\\ test");
        assert!(matches!(result, ParseForSecurityResult::TooComplex { .. }));
    }

    #[test]
    fn zsh_tilde_bracket_is_too_complex() {
        let result = parse_for_security("echo ~[name]");
        assert!(matches!(result, ParseForSecurityResult::TooComplex { .. }));
    }

    #[test]
    fn zsh_equals_expansion_is_too_complex() {
        let result = parse_for_security("=curl example.com");
        assert!(matches!(result, ParseForSecurityResult::TooComplex { .. }));
    }

    #[test]
    fn brace_with_quote_is_too_complex() {
        let result = parse_for_security("{a'}',b}");
        assert!(matches!(result, ParseForSecurityResult::TooComplex { .. }));
    }

    #[test]
    fn brace_in_quoted_context_does_not_trigger() {
        // `curl -d '{"k":"v"}'` — brace inside single quotes is not expansion.
        let result = parse_for_security("curl -d '{\"k\":\"v\"}'");
        // Should not trigger the brace-with-quote pre-check (masked).
        // Whether it parses as simple depends on the walker.
        assert!(!matches!(
            result,
            ParseForSecurityResult::TooComplex { reason, .. }
            if reason.contains("brace with quote")
        ));
    }

    #[test]
    fn max_length_rejected() {
        let long_cmd = "echo ".repeat(3000);
        let result = parse_for_security(&long_cmd);
        assert!(matches!(result, ParseForSecurityResult::TooComplex { .. }));
    }

    #[test]
    fn simple_command_parses() {
        let result = parse_for_security("echo hello world");
        match result {
            ParseForSecurityResult::Simple { commands } => {
                assert_eq!(commands.len(), 1);
                assert_eq!(commands[0].argv, vec!["echo", "hello", "world"]);
            }
            _ => panic!("Expected Simple, got {:?}", result),
        }
    }
}
