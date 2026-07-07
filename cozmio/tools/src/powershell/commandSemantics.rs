//! Command-specific exit-code semantics for external executables invoked from PowerShell.
//!
//! PowerShell-native cmdlets signal failure via terminating errors, not exit codes.
//! External executables (grep, rg, findstr, robocopy) use non-zero codes to
//! convey information rather than failure.

/// Result of interpreting a command's exit code.
#[derive(Debug, Clone)]
pub struct CommandResult {
    pub is_error: bool,
    pub message: Option<String>,
}

/// Interpret command result based on semantic rules.
///
/// Extracts the base command from the last pipeline segment and applies
/// the appropriate exit-code semantic.
pub fn interpret_command_result(command: &str, exit_code: i32, _stdout: &str, _stderr: &str) -> CommandResult {
    let base_cmd = heuristically_extract_base_command(command);

    match base_cmd.as_str() {
        // grep / ripgrep / findstr: 0 = match, 1 = no match, 2+ = error
        "grep" | "rg" | "findstr" => {
            if exit_code >= 2 {
                CommandResult { is_error: true, message: None }
            } else if exit_code == 1 {
                CommandResult { is_error: false, message: Some("No matches found".to_string()) }
            } else {
                CommandResult { is_error: false, message: None }
            }
        }
        // robocopy: 0-7 = success bitfield, 8+ = error
        "robocopy" => {
            if exit_code >= 8 {
                CommandResult { is_error: true, message: None }
            } else if exit_code == 0 {
                CommandResult { is_error: false, message: Some("No files copied (already in sync)".to_string()) }
            } else if exit_code >= 1 && exit_code < 8 {
                if exit_code & 1 != 0 {
                    CommandResult { is_error: false, message: Some("Files copied successfully".to_string()) }
                } else {
                    CommandResult { is_error: false, message: Some("Robocopy completed (no errors)".to_string()) }
                }
            } else {
                CommandResult { is_error: false, message: None }
            }
        }
        // Default: treat only 0 as success
        _ => {
            if exit_code != 0 {
                CommandResult { is_error: true, message: Some(format!("Command failed with exit code {}", exit_code)) }
            } else {
                CommandResult { is_error: false, message: None }
            }
        }
    }
}

/// Extract the base command name from a single pipeline segment.
fn extract_base_command(segment: &str) -> String {
    let trimmed = segment.trim();
    // Strip PowerShell call operators: & "cmd", . "cmd"
    let stripped = if trimmed.starts_with('&') || trimmed.starts_with('.') {
        trimmed[1..].trim_start()
    } else {
        trimmed
    };
    let first_token = stripped.split_whitespace().next().unwrap_or("");
    // Strip surrounding quotes
    let unquoted = first_token.trim_matches('"').trim_matches('\'');
    // Strip path: C:\bin\grep.exe → grep.exe
    let basename = unquoted.rsplit(|c: char| c == '\\' || c == '/').next().unwrap_or(unquoted);
    // Strip .exe suffix
    basename.to_lowercase().trim_end_matches(".exe").to_string()
}

/// Extract the primary command from a PowerShell command line.
/// Takes the LAST pipeline segment since that determines the exit code.
fn heuristically_extract_base_command(command: &str) -> String {
    let segments: Vec<&str> = command.split(|c: char| c == ';' || c == '|')
        .filter(|s| !s.trim().is_empty())
        .collect();
    let last = segments.last().unwrap_or(&command);
    extract_base_command(last)
}
