//! Pipe command rearrangement.
//!
//! Rearranges a command with pipes to place stdin redirect after the
//! first command, fixing an issue where eval treats the entire piped
//! command as a single unit.

use crate::bash_security::shell_quote;

/// Rearranges a command with pipes to place stdin redirect after the first command.
///
/// This fixes an issue where eval treats the entire piped command as a single
/// unit, causing the stdin redirect to apply to eval itself rather than the
/// first command.
pub fn rearrange_pipe_command(command: &str) -> String {
    // Skip if command has backticks - shell-quote doesn't handle them well
    if command.contains('`') {
        return quote_with_eval_stdin_redirect(command);
    }

    // Skip if command has command substitution
    if command.contains("$(") {
        return quote_with_eval_stdin_redirect(command);
    }

    // Skip if command references shell variables
    if command.contains('$') && command.chars().any(|c| c.is_ascii_alphabetic()) {
        return quote_with_eval_stdin_redirect(command);
    }

    // Skip if command contains bash control structures
    if contains_control_structure(command) {
        return quote_with_eval_stdin_redirect(command);
    }

    // Join continuation lines
    let joined = join_continuation_lines(command);

    // Skip if joined has newlines (command separators)
    if joined.contains('\n') {
        return quote_with_eval_stdin_redirect(command);
    }

    // Check for shell-quote single-quote bug
    if shell_quote::has_shell_quote_single_quote_bug(&joined) {
        return quote_with_eval_stdin_redirect(command);
    }

    // Parse and check for malformed tokens
    let parse_result = shell_quote::try_parse_shell_command(&joined);
    match parse_result {
        shell_quote::ShellParseResult::Success(tokens) => {
            if shell_quote::has_malformed_tokens(&joined, &tokens) {
                return quote_with_eval_stdin_redirect(command);
            }

            let first_pipe = find_first_pipe_operator(&tokens);
            if first_pipe <= 0 {
                return quote_with_eval_stdin_redirect(command);
            }

            // Rebuild: first_command < /dev/null | rest_of_pipeline
            let parts = build_command_parts(&tokens, 0, first_pipe);
            let rest = build_command_parts(&tokens, first_pipe, tokens.len());

            let mut all_parts = parts;
            all_parts.push("< /dev/null".to_string());
            all_parts.extend(rest);

            single_quote_for_eval(&all_parts.join(" "))
        }
        shell_quote::ShellParseResult::Failure(_) => quote_with_eval_stdin_redirect(command),
    }
}

fn find_first_pipe_operator(tokens: &[shell_quote::ParseEntry]) -> usize {
    for (i, entry) in tokens.iter().enumerate() {
        if matches!(entry, shell_quote::ParseEntry::Operator { op } if op == "|") {
            return i;
        }
    }
    0
}

fn build_command_parts(
    tokens: &[shell_quote::ParseEntry],
    start: usize,
    end: usize,
) -> Vec<String> {
    let mut parts: Vec<String> = Vec::new();
    let mut seen_non_env_var = false;

    for i in start..end {
        let entry = &tokens[i];

        match entry {
            shell_quote::ParseEntry::String(s) => {
                let is_env_var = !seen_non_env_var && is_environment_variable_assignment(s);
                if is_env_var {
                    if let Some(eq_idx) = s.find('=') {
                        let name = &s[..eq_idx];
                        let value = &s[eq_idx + 1..];
                        let quoted_value = shell_quote::shell_quote(&[value]);
                        parts.push(format!("{}={}", name, quoted_value));
                    }
                } else {
                    seen_non_env_var = true;
                    parts.push(shell_quote::shell_quote(&[s.as_str()]));
                }
            }
            shell_quote::ParseEntry::Operator { op } => {
                parts.push(op.clone());
                if is_command_separator(op) {
                    seen_non_env_var = false;
                }
            }
            shell_quote::ParseEntry::Glob { pattern } => {
                parts.push(pattern.clone());
            }
            shell_quote::ParseEntry::Comment { .. } => {
                // Skip comments
            }
        }
    }

    parts
}

fn is_environment_variable_assignment(s: &str) -> bool {
    match regex::Regex::new(r"^[A-Za-z_][A-Za-z0-9_]*=") {
        Ok(re) => re.is_match(s),
        Err(_) => {
            s.contains('=')
                && s.chars()
                    .next()
                    .map_or(false, |c| c.is_ascii_alphabetic() || c == '_')
        }
    }
}

fn is_command_separator(op: &str) -> bool {
    matches!(op, "&&" | "||" | ";")
}

fn contains_control_structure(command: &str) -> bool {
    match regex::Regex::new(r"\b(for|while|until|if|case|select)\s") {
        Ok(re) => re.is_match(command),
        Err(_) => {
            command.contains("for ")
                || command.contains("while ")
                || command.contains("if ")
                || command.contains("case ")
        }
    }
}

fn join_continuation_lines(command: &str) -> String {
    let re = match regex::Regex::new(r"\\+\n") {
        Ok(r) => r,
        Err(_) => return command.to_string(),
    };
    re.replace_all(command, |caps: &regex::Captures<'_>| {
        let m = caps.get(0).map_or("", |m| m.as_str());
        let backslash_count = m.len() - 1; // -1 for newline
        if backslash_count % 2 == 1 {
            "\\".repeat(backslash_count - 1)
        } else {
            m.to_string()
        }
    })
    .to_string()
}

fn quote_with_eval_stdin_redirect(command: &str) -> String {
    format!("{} < /dev/null", single_quote_for_eval(command))
}

fn single_quote_for_eval(s: &str) -> String {
    format!("'{}'", s.replace('\'', "'\"'\"'"))
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn test_simple_pipe() {
        let result = rearrange_pipe_command("echo hello | grep world");
        assert!(result.contains("/dev/null"));
    }

    #[test]
    fn test_no_pipe() {
        let result = rearrange_pipe_command("echo hello");
        assert!(result.contains("/dev/null")); // falls back to eval stdin redirect
    }
}
