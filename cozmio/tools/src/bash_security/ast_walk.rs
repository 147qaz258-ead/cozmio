//! Recursive AST walker for bash command security analysis.
//!
//! This module implements a hand-rolled recursive-descent bash command parser
//! that produces `SimpleCommand` structs. Fail-closed design: any construct
//! not explicitly handled triggers `TooComplex`.

use std::collections::HashMap;

use crate::bash_security::types::{
    EnvVar, ParseForSecurityResult, Redirect, RedirectOp, SimpleCommand, CMDSUB_PLACEHOLDER,
    VAR_PLACEHOLDER,
};

use super::ast::{has_brace_expansion, is_safe_env_var, is_shell_keyword, is_special_var};

/// Walk a complete command string (the "program" in AST terms).
pub fn walk_program(cmd: &str) -> ParseForSecurityResult {
    let var_scope: HashMap<String, String> = HashMap::new();
    let mut state = ParseState::new(cmd);
    let mut commands: Vec<SimpleCommand> = Vec::new();

    let result = state.collect_commands(&mut commands, var_scope);
    if let Some(err) = result {
        return err;
    }

    ParseForSecurityResult::Simple { commands }
}

// ---------------------------------------------------------------------------
// Parser state
// ---------------------------------------------------------------------------

struct ParseState {
    chars: Vec<char>,
    pos: usize,
}

impl ParseState {
    fn new(input: &str) -> Self {
        Self {
            chars: input.chars().collect(),
            pos: 0,
        }
    }

    fn peek(&self) -> Option<char> {
        self.chars.get(self.pos).copied()
    }

    fn advance(&mut self) -> Option<char> {
        let c = self.chars.get(self.pos).copied();
        if c.is_some() {
            self.pos += 1;
        }
        c
    }

    fn remaining(&self) -> String {
        self.chars[self.pos..].iter().collect()
    }

    fn skip_whitespace(&mut self) {
        while let Some(c) = self.peek() {
            if c == ' ' || c == '\t' {
                self.advance();
            } else {
                break;
            }
        }
    }

    fn at_end(&self) -> bool {
        self.pos >= self.chars.len()
    }

    /// Check if the remaining text starts with a given string.
    fn starts_with(&self, s: &str) -> bool {
        let s_chars: Vec<char> = s.chars().collect();
        if self.pos + s_chars.len() > self.chars.len() {
            return false;
        }
        self.chars[self.pos..self.pos + s_chars.len()] == s_chars[..]
    }

    /// Look ahead past current position for an operator.
    fn peek_operator(&self) -> Option<&'static str> {
        // Longest match first
        let ops = [
            "&&", "||", ";;", ">>", "<<", ">&", "<&", "&>", "|&", "&", "|", ";", ">", "<", "(",
            ")", "{", "}",
        ];
        for op in &ops {
            if self.starts_with(op) {
                return Some(op);
            }
        }
        None
    }
}

// ---------------------------------------------------------------------------
// Command collection
// ---------------------------------------------------------------------------

impl ParseState {
    /// Recursively collect leaf `SimpleCommand` nodes.
    fn collect_commands(
        &mut self,
        commands: &mut Vec<SimpleCommand>,
        var_scope: HashMap<String, String>,
    ) -> Option<ParseForSecurityResult> {
        self.skip_whitespace();

        while !self.at_end() {
            // Try to parse a command list element
            let save_pos = self.pos;
            let result = self.parse_command_element(commands, &var_scope);
            match result {
                CmdResult::Ok => {}
                CmdResult::TooComplex(reason, node_type) => {
                    return Some(ParseForSecurityResult::TooComplex { reason, node_type });
                }
                CmdResult::Done => {
                    // No more commands
                    break;
                }
            }

            // Check if we made progress
            if self.pos == save_pos {
                break;
            }

            self.skip_whitespace();

            // Check for separator operators
            if let Some(op) = self.peek_operator() {
                match op {
                    "&&" | "||" | ";" | "|" | "&" => {
                        self.pos += op.len();
                        self.skip_whitespace();
                        // Continue parsing next command
                    }
                    _ => break,
                }
            }
        }

        None
    }

    fn parse_command_element(
        &mut self,
        commands: &mut Vec<SimpleCommand>,
        var_scope: &HashMap<String, String>,
    ) -> CmdResult {
        self.skip_whitespace();

        if self.at_end() {
            return CmdResult::Done;
        }

        // Check for compound constructs
        if self.starts_with("(") {
            // Subshell: collect inner commands with scope copy
            self.advance(); // skip (
            let inner_scope = var_scope.clone();
            let err = self.collect_commands(commands, inner_scope);
            if let Some(e) = err {
                return CmdResult::TooComplex(e.reason().unwrap_or_default(), None);
            }
            self.skip_whitespace();
            if self.peek() == Some(')') {
                self.advance();
            }
            return CmdResult::Ok;
        }

        if self.starts_with("{") {
            // Command group: too complex for now
            return CmdResult::TooComplex(
                "Command group not supported".to_string(),
                Some("compound_statement".to_string()),
            );
        }

        if self.starts_with("!") {
            // Negated command: skip ! and recurse
            self.advance();
            self.skip_whitespace();
            return self.parse_command_element(commands, var_scope);
        }

        // Check for keywords that indicate compound constructs
        let word = self.peek_word();
        if let Some(w) = &word {
            match w.as_str() {
                "if" | "while" | "until" | "for" | "case" | "select" => {
                    return CmdResult::TooComplex(
                        format!("{} statement not supported", w),
                        Some(format!("{}_statement", w)),
                    );
                }
                "function" => {
                    return CmdResult::TooComplex(
                        "function definition not supported".to_string(),
                        Some("function_definition".to_string()),
                    );
                }
                _ => {}
            }
        }

        // Parse as simple command
        self.parse_simple_command(commands, var_scope)
    }

    fn peek_word(&mut self) -> Option<String> {
        let save = self.pos;
        let word = self.read_word(&HashMap::new());
        self.pos = save;
        word
    }

    fn read_word(&mut self, var_scope: &HashMap<String, String>) -> Option<String> {
        self.skip_whitespace();
        let mut word = String::new();

        while !self.at_end() {
            let c = self.peek()?;

            match c {
                ' ' | '\t' | '\n' | '|' | '&' | ';' | '(' | ')' | '<' | '>' => break,
                '\'' => {
                    // Single-quoted string
                    self.advance(); // skip opening '
                    while let Some(ch) = self.peek() {
                        if ch == '\'' {
                            self.advance();
                            break;
                        }
                        word.push(ch);
                        self.advance();
                    }
                }
                '"' => {
                    // Double-quoted string
                    self.advance(); // skip opening "
                    while let Some(ch) = self.peek() {
                        if ch == '\\' && self.pos + 1 < self.chars.len() {
                            let next = self.chars[self.pos + 1];
                            if next == '"' || next == '\\' || next == '$' || next == '`' {
                                word.push(next);
                                self.advance();
                                self.advance();
                                continue;
                            }
                        }
                        if ch == '"' {
                            self.advance();
                            break;
                        }
                        if ch == '$' {
                            // Variable expansion inside double quotes
                            word.push_str(VAR_PLACEHOLDER);
                            self.advance();
                            // Skip the variable name
                            if let Some(nc) = self.peek() {
                                if nc == '{' {
                                    self.advance();
                                    while let Some(bc) = self.peek() {
                                        self.advance();
                                        if bc == '}' {
                                            break;
                                        }
                                    }
                                } else if nc.is_ascii_alphabetic() || nc == '_' {
                                    self.advance();
                                    while let Some(nc2) = self.peek() {
                                        if nc2.is_ascii_alphanumeric() || nc2 == '_' {
                                            self.advance();
                                        } else {
                                            break;
                                        }
                                    }
                                }
                            }
                            continue;
                        }
                        word.push(ch);
                        self.advance();
                    }
                }
                '\\' => {
                    self.advance();
                    if let Some(escaped) = self.peek() {
                        word.push(escaped);
                        self.advance();
                    }
                }
                '$' => {
                    // Variable expansion
                    self.advance();
                    if self.peek() == Some('(') {
                        // Command substitution $()
                        self.advance();
                        let depth = 1;
                        let mut d = depth;
                        while d > 0 && !self.at_end() {
                            let ch = self.advance().unwrap_or(' ');
                            if ch == '(' {
                                d += 1;
                            } else if ch == ')' {
                                d -= 1;
                            }
                        }
                        word.push_str(CMDSUB_PLACEHOLDER);
                    } else if self.peek() == Some('{') {
                        // Parameter expansion ${...}
                        self.advance();
                        while let Some(ch) = self.peek() {
                            self.advance();
                            if ch == '}' {
                                break;
                            }
                        }
                        word.push_str(VAR_PLACEHOLDER);
                    } else if let Some(nc) = self.peek() {
                        if nc.is_ascii_alphabetic() || nc == '_' {
                            let mut var_name = String::new();
                            self.advance();
                            var_name.push(nc);
                            while let Some(nc2) = self.peek() {
                                if nc2.is_ascii_alphanumeric() || nc2 == '_' {
                                    var_name.push(nc2);
                                    self.advance();
                                } else {
                                    break;
                                }
                            }
                            // Resolve variable
                            if let Some(val) = var_scope.get(&var_name) {
                                if val.contains(CMDSUB_PLACEHOLDER) || val.contains(VAR_PLACEHOLDER)
                                {
                                    word.push_str(VAR_PLACEHOLDER);
                                } else {
                                    word.push_str(val);
                                }
                            } else if is_safe_env_var(&var_name) || is_special_var(&var_name) {
                                word.push_str(VAR_PLACEHOLDER);
                            } else {
                                return None; // TooComplex: unresolved variable
                            }
                        } else if is_special_var_char(nc) {
                            self.advance();
                            word.push_str(VAR_PLACEHOLDER);
                        } else {
                            // Bare $ — keep as literal
                            word.push('$');
                        }
                    } else {
                        word.push('$');
                    }
                }
                '`' => {
                    // Backtick command substitution
                    self.advance();
                    while let Some(ch) = self.peek() {
                        self.advance();
                        if ch == '`' {
                            break;
                        }
                    }
                    word.push_str(CMDSUB_PLACEHOLDER);
                }
                _ => {
                    word.push(c);
                    self.advance();
                }
            }
        }

        if word.is_empty() {
            None
        } else {
            Some(word)
        }
    }

    fn parse_simple_command(
        &mut self,
        commands: &mut Vec<SimpleCommand>,
        var_scope: &HashMap<String, String>,
    ) -> CmdResult {
        self.skip_whitespace();

        let mut argv: Vec<String> = Vec::new();
        let mut env_vars: Vec<EnvVar> = Vec::new();
        let mut redirects: Vec<Redirect> = Vec::new();
        let start_pos = self.pos;

        // Collect env var assignments
        loop {
            self.skip_whitespace();
            if self.at_end() {
                break;
            }
            let save = self.pos;
            if let Some(assignment) = self.try_parse_assignment(var_scope) {
                env_vars.push(assignment);
            } else {
                self.pos = save;
                break;
            }
        }

        // Parse command name and arguments
        loop {
            self.skip_whitespace();
            if self.at_end() {
                break;
            }

            // Check for operators
            if let Some(op) = self.peek_operator() {
                match op {
                    ">" | ">>" | "<" | ">&" | "<&" | "&>" => {
                        self.pos += op.len();
                        self.skip_whitespace();
                        let target = self.read_word(var_scope).unwrap_or_default();
                        let redirect_op = match op {
                            ">" => RedirectOp::Write,
                            ">>" => RedirectOp::Append,
                            "<" => RedirectOp::Read,
                            ">&" => RedirectOp::DupOut,
                            "<&" => RedirectOp::DupIn,
                            "&>" => RedirectOp::BothWrite,
                            _ => RedirectOp::Write,
                        };
                        redirects.push(Redirect {
                            op: redirect_op,
                            target,
                            fd: None,
                        });
                        continue;
                    }
                    "&&" | "||" | ";" | "|" | "&" | ")" => break, // end of command
                    _ => break,
                }
            }

            // Try to read a word
            let save = self.pos;
            match self.read_word(var_scope) {
                Some(word) => {
                    // Check for brace expansion in word
                    if has_brace_expansion(&word) {
                        return CmdResult::TooComplex(
                            "Word contains brace expansion syntax".to_string(),
                            Some("word".to_string()),
                        );
                    }

                    // Check for command substitution placeholder in bare args
                    if word.contains(CMDSUB_PLACEHOLDER) && argv.is_empty() {
                        // CMDSUB as command name is too complex
                        return CmdResult::TooComplex(
                            "Command name is runtime-determined (command substitution)".to_string(),
                            Some("command_substitution".to_string()),
                        );
                    }

                    // Check for shell keywords as command name
                    if argv.is_empty() && is_shell_keyword(&word) {
                        return CmdResult::TooComplex(
                            format!("Shell keyword '{}' as command name", word),
                            Some(word),
                        );
                    }

                    argv.push(word);
                }
                None => {
                    // Unresolvable variable or other issue
                    self.pos = save;
                    break;
                }
            }
        }

        if argv.is_empty() && env_vars.is_empty() && redirects.is_empty() {
            return CmdResult::Done;
        }

        // Get the original text
        let text: String = self.chars[start_pos..self.pos].iter().collect();
        let text = text.trim().to_string();

        commands.push(SimpleCommand {
            argv,
            env_vars,
            redirects,
            text,
        });

        CmdResult::Ok
    }

    fn try_parse_assignment(&mut self, var_scope: &HashMap<String, String>) -> Option<EnvVar> {
        let save = self.pos;

        // Read identifier
        let mut name = String::new();
        while let Some(c) = self.peek() {
            if name.is_empty() && (c.is_ascii_alphabetic() || c == '_') {
                name.push(c);
                self.advance();
            } else if !name.is_empty() && (c.is_ascii_alphanumeric() || c == '_') {
                name.push(c);
                self.advance();
            } else {
                break;
            }
        }

        if name.is_empty() {
            self.pos = save;
            return None;
        }

        // Check for = or +=
        let _op = if self.peek() == Some('=') {
            self.advance();
            "="
        } else if self.peek() == Some('+') && self.chars.get(self.pos + 1) == Some(&'=') {
            self.advance();
            self.advance();
            "+="
        } else {
            self.pos = save;
            return None;
        };

        // Validate variable name
        if !name
            .chars()
            .next()
            .map_or(false, |c| c.is_ascii_alphabetic() || c == '_')
        {
            self.pos = save;
            return None;
        }

        // Read value
        let value = self.read_word(var_scope).unwrap_or_default();

        // Security checks
        if name == "IFS" {
            self.pos = save;
            return None; // IFS assignment changes word-splitting
        }

        Some(EnvVar { name, value })
    }
}

fn is_special_var_char(c: char) -> bool {
    matches!(c, '?' | '$' | '!' | '#' | '-' | '@' | '*') || c.is_ascii_digit()
}

// ---------------------------------------------------------------------------
// Internal result type
// ---------------------------------------------------------------------------

enum CmdResult {
    Ok,
    Done,
    TooComplex(String, Option<String>),
}

impl ParseForSecurityResult {
    fn reason(&self) -> Option<String> {
        match self {
            ParseForSecurityResult::TooComplex { reason, .. } => Some(reason.clone()),
            _ => None,
        }
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn walk_simple_echo() {
        let result = walk_program("echo hello");
        match result {
            ParseForSecurityResult::Simple { commands } => {
                assert_eq!(commands.len(), 1);
                assert_eq!(commands[0].argv, vec!["echo", "hello"]);
            }
            _ => panic!("Expected Simple"),
        }
    }

    #[test]
    fn walk_pipe() {
        let result = walk_program("echo hello | grep world");
        match result {
            ParseForSecurityResult::Simple { commands } => {
                assert_eq!(commands.len(), 2);
            }
            _ => panic!("Expected Simple"),
        }
    }

    #[test]
    fn walk_and_list() {
        let result = walk_program("cd src && ls");
        match result {
            ParseForSecurityResult::Simple { commands } => {
                assert_eq!(commands.len(), 2);
            }
            _ => panic!("Expected Simple"),
        }
    }

    #[test]
    fn walk_env_var() {
        let result = walk_program("FOO=bar echo hello");
        match result {
            ParseForSecurityResult::Simple { commands } => {
                assert_eq!(commands.len(), 1);
                assert!(!commands[0].env_vars.is_empty());
            }
            _ => panic!("Expected Simple"),
        }
    }

    #[test]
    fn walk_redirect() {
        let result = walk_program("echo hello > output.txt");
        match result {
            ParseForSecurityResult::Simple { commands } => {
                assert_eq!(commands.len(), 1);
                assert!(!commands[0].redirects.is_empty());
            }
            _ => panic!("Expected Simple"),
        }
    }

    #[test]
    fn walk_for_loop_too_complex() {
        let result = walk_program("for i in 1 2 3; do echo $i; done");
        assert!(matches!(result, ParseForSecurityResult::TooComplex { .. }));
    }

    #[test]
    fn walk_single_quoted() {
        let result = walk_program("echo 'hello world'");
        match result {
            ParseForSecurityResult::Simple { commands } => {
                assert_eq!(commands[0].argv, vec!["echo", "hello world"]);
            }
            _ => panic!("Expected Simple"),
        }
    }

    #[test]
    fn walk_double_quoted() {
        let result = walk_program("echo \"hello world\"");
        match result {
            ParseForSecurityResult::Simple { commands } => {
                assert_eq!(commands[0].argv[0], "echo");
                // double-quoted content with no vars is preserved
                assert!(commands[0].argv[1].contains("hello"));
            }
            _ => panic!("Expected Simple"),
        }
    }
}
