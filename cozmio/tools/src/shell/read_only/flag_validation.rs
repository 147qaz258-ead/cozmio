//! Flag validation logic for read-only command safety checks.
//!
//! Validates the flags/arguments portion of a tokenized command against
//! a configuration of safe flags. This is the flag-walking loop extracted
//! from the original BashTool's `isCommandSafeViaFlagParsing`.

use once_cell::sync::Lazy;
use regex::Regex;

use super::types::{ExternalCommandConfig, FlagArgType};

/// Regex pattern to match valid flag names.
static FLAG_PATTERN: Lazy<Regex> = Lazy::new(|| Regex::new(r"^-[a-zA-Z0-9_-]").unwrap());

/// Shell executables that must never be accepted as bare prefixes.
/// Allowing e.g. "bash:*" would let any command through, defeating
/// the permission system.
pub const DANGEROUS_SHELL_PREFIXES: &[&str] = &[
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
];

/// Validates flag arguments based on their expected type.
pub fn validate_flag_argument(value: &str, arg_type: FlagArgType) -> bool {
    match arg_type {
        FlagArgType::None => false, // Should not have been called for 'none' type
        FlagArgType::Number => value.bytes().all(|b| b.is_ascii_digit()),
        FlagArgType::String => true, // Any string including empty is valid
        FlagArgType::Char => value.len() == 1,
        FlagArgType::CurlyBraces => value == "{}",
        FlagArgType::Eof => value == "EOF",
    }
}

/// Options for flag validation.
pub struct ValidateFlagsOptions<'a> {
    /// For command-specific handling (git numeric shorthand, grep/rg attached numeric).
    pub command_name: Option<&'a str>,
    /// For additionalCommandIsDangerousCallback.
    pub raw_command: Option<&'a str>,
    /// If provided, enables xargs-style target command detection.
    pub xargs_target_commands: Option<Vec<&'a str>>,
}

impl<'a> Default for ValidateFlagsOptions<'a> {
    fn default() -> Self {
        Self {
            command_name: None,
            raw_command: None,
            xargs_target_commands: None,
        }
    }
}

/// Validates the flags/arguments portion of a tokenized command against a config.
///
/// Walks through tokens starting at `start_index`, checking each flag against
/// the config's `safe_flags` map and validating arguments based on their type.
///
/// Returns `true` if all flags are valid, `false` otherwise.
pub fn validate_flags(
    tokens: &[&str],
    start_index: usize,
    config: &ExternalCommandConfig,
    options: &ValidateFlagsOptions<'_>,
) -> bool {
    let mut i = start_index;
    let safe_flags_map: std::collections::HashMap<&str, FlagArgType> = config
        .safe_flags
        .iter()
        .map(|(k, v)| (k.as_str(), *v))
        .collect();

    while i < tokens.len() {
        let token = tokens[i];
        if token.is_empty() {
            i += 1;
            continue;
        }

        // Special handling for xargs
        if let Some(ref xargs_targets) = options.xargs_target_commands {
            if options.command_name == Some("xargs") && (!token.starts_with('-') || token == "--") {
                if token == "--" && i + 1 < tokens.len() {
                    i += 1;
                    // Re-check with next token
                    if i < tokens.len() && xargs_targets.contains(&tokens[i]) {
                        break;
                    }
                    return false;
                }
                if xargs_targets.contains(&token) {
                    break;
                }
                return false;
            }
        }

        if token == "--" {
            if config.respects_double_dash {
                i += 1;
                break; // Everything after -- is arguments
            }
            // Tool doesn't respect --: treat as positional arg
            i += 1;
            continue;
        }

        if token.starts_with('-') && token.len() > 1 && FLAG_PATTERN.is_match(token) {
            let has_equals = token.contains('=');
            let (flag, inline_value) = if has_equals {
                let eq_idx = token.find('=').unwrap_or(token.len());
                (&token[..eq_idx], token[eq_idx + 1..].to_string())
            } else {
                (token, String::new())
            };

            if flag.is_empty() {
                return false;
            }

            let flag_arg_type = safe_flags_map.get(flag).copied();

            if let Some(arg_type) = flag_arg_type {
                // Validate flag arguments
                if arg_type == FlagArgType::None {
                    if has_equals {
                        return false; // Flag should not have a value
                    }
                    i += 1;
                } else {
                    let arg_value: String = if has_equals {
                        i += 1;
                        inline_value
                    } else {
                        // Check if next token is the argument
                        if i + 1 >= tokens.len()
                            || (tokens[i + 1].starts_with('-')
                                && tokens[i + 1].len() > 1
                                && FLAG_PATTERN.is_match(tokens[i + 1]))
                        {
                            return false; // Missing required argument
                        }
                        let val = tokens[i + 1].to_string();
                        i += 2;
                        val
                    };

                    // Defense-in-depth: For string arguments, reject values starting with '-'
                    if arg_type == FlagArgType::String && arg_value.starts_with('-') {
                        // Special case: git's --sort flag allows - prefix
                        if flag == "--sort"
                            && options.command_name == Some("git")
                            && arg_value.len() > 1
                            && arg_value.as_bytes()[1].is_ascii_alphabetic()
                        {
                            // Reverse sort — allow it
                        } else {
                            return false;
                        }
                    }

                    if !validate_flag_argument(&arg_value, arg_type) {
                        return false;
                    }
                }
            } else {
                // Unknown flag — check special cases
                // git commands support -<number> as shorthand for -n
                if options.command_name == Some("git") {
                    if let Ok(num) = flag.parse::<i32>() {
                        if num < 0 {
                            i += 1;
                            continue;
                        }
                    }
                }

                // Handle flags with attached numeric arguments (grep, rg)
                if (options.command_name == Some("grep") || options.command_name == Some("rg"))
                    && flag.starts_with('-')
                    && !flag.starts_with("--")
                    && flag.len() > 2
                {
                    let potential_flag = &flag[..2];
                    let potential_value = &flag[2..];

                    if let Some(&farg_type) = safe_flags_map.get(potential_flag) {
                        if potential_value.bytes().all(|b| b.is_ascii_digit()) {
                            if farg_type == FlagArgType::Number || farg_type == FlagArgType::String
                            {
                                if validate_flag_argument(potential_value, farg_type) {
                                    i += 1;
                                    continue;
                                } else {
                                    return false;
                                }
                            }
                        }
                    }
                }

                // Handle combined single-letter flags like -nr
                if flag.starts_with('-') && !flag.starts_with("--") && flag.len() > 2 {
                    let mut all_none = true;
                    for (j, ch) in flag.char_indices() {
                        if j == 0 {
                            continue; // skip the leading '-'
                        }
                        let single_flag = format!("-{}", ch);
                        match safe_flags_map.get(single_flag.as_str()) {
                            Some(FlagArgType::None) => {}
                            Some(_) => {
                                // Arg-taking flag in a bundle — cannot safely validate
                                all_none = false;
                                break;
                            }
                            None => {
                                all_none = false;
                                break;
                            }
                        }
                    }
                    if all_none {
                        i += 1;
                        continue;
                    }
                }

                return false; // Unknown flag
            }
        } else {
            // Non-flag argument (like revision specs, file paths) — allowed
            i += 1;
        }
    }

    true
}

#[cfg(test)]
mod tests {
    use super::*;

    fn make_config(flags: &[(&str, FlagArgType)]) -> ExternalCommandConfig {
        ExternalCommandConfig {
            safe_flags: flags.iter().map(|(k, v)| (k.to_string(), *v)).collect(),
            ..Default::default()
        }
    }

    #[test]
    fn validate_none_flag() {
        let config = make_config(&[("--color", FlagArgType::None)]);
        let tokens = ["--color"];
        assert!(validate_flags(
            &tokens,
            0,
            &config,
            &ValidateFlagsOptions::default()
        ));
    }

    #[test]
    fn reject_none_flag_with_value() {
        let config = make_config(&[("--color", FlagArgType::None)]);
        let tokens = ["--color=auto"];
        assert!(!validate_flags(
            &tokens,
            0,
            &config,
            &ValidateFlagsOptions::default()
        ));
    }

    #[test]
    fn validate_number_flag() {
        let config = make_config(&[("-n", FlagArgType::Number)]);
        let tokens = ["-n", "10"];
        assert!(validate_flags(
            &tokens,
            0,
            &config,
            &ValidateFlagsOptions::default()
        ));
    }

    #[test]
    fn reject_non_number_for_number_flag() {
        let config = make_config(&[("-n", FlagArgType::Number)]);
        let tokens = ["-n", "abc"];
        assert!(!validate_flags(
            &tokens,
            0,
            &config,
            &ValidateFlagsOptions::default()
        ));
    }

    #[test]
    fn validate_string_flag() {
        let config = make_config(&[("--author", FlagArgType::String)]);
        let tokens = ["--author", "John"];
        assert!(validate_flags(
            &tokens,
            0,
            &config,
            &ValidateFlagsOptions::default()
        ));
    }

    #[test]
    fn reject_unknown_flag() {
        let config = make_config(&[("--color", FlagArgType::None)]);
        let tokens = ["--unknown"];
        assert!(!validate_flags(
            &tokens,
            0,
            &config,
            &ValidateFlagsOptions::default()
        ));
    }

    #[test]
    fn double_dash_breaks_flag_parsing() {
        let config = make_config(&[("--color", FlagArgType::None)]);
        let tokens = ["--color", "--", "--dangerous"];
        assert!(validate_flags(
            &tokens,
            0,
            &config,
            &ValidateFlagsOptions::default()
        ));
    }

    #[test]
    fn no_double_dash_respect() {
        let config = ExternalCommandConfig {
            safe_flags: vec![("--color".to_string(), FlagArgType::None)],
            respects_double_dash: false,
            ..Default::default()
        };
        let tokens = ["--", "--dangerous"];
        // -- is treated as positional, and --dangerous is also treated as positional (allowed)
        assert!(validate_flags(
            &tokens,
            0,
            &config,
            &ValidateFlagsOptions::default()
        ));
    }

    #[test]
    fn flag_argument_types() {
        assert!(!validate_flag_argument("x", FlagArgType::None));
        assert!(validate_flag_argument("42", FlagArgType::Number));
        assert!(!validate_flag_argument("abc", FlagArgType::Number));
        assert!(validate_flag_argument("anything", FlagArgType::String));
        assert!(validate_flag_argument("x", FlagArgType::Char));
        assert!(!validate_flag_argument("xy", FlagArgType::Char));
        assert!(validate_flag_argument("{}", FlagArgType::CurlyBraces));
        assert!(!validate_flag_argument("{x}", FlagArgType::CurlyBraces));
        assert!(validate_flag_argument("EOF", FlagArgType::Eof));
        assert!(!validate_flag_argument("eof", FlagArgType::Eof));
    }
}
