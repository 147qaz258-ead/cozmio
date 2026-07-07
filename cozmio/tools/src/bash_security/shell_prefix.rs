//! Shell prefix formatting for command execution.
//!
//! Handles the case where a shell executable path (possibly with
//! arguments like `-c`) must be prepended to a command string.

use super::shell_quote::shell_quote_single;

/// Format a shell prefix + command for execution.
///
/// The prefix may contain an executable path and arguments (e.g.
/// `"/usr/bin/bash -c"`). We split on the last space before a dash to
/// separate the executable from its arguments, then quote both parts.
///
/// Examples:
/// - `("bash", "echo hello")` -> `'bash' 'echo hello'`
/// - `("/usr/bin/bash -c", "echo hello")` -> `'/usr/bin/bash' -c 'echo hello'`
/// - `("C:\Program Files\Git\bin\bash.exe -c", "echo hello")`
///   -> `'C:\Program Files\Git\bin\bash.exe' -c 'echo hello'`
pub fn format_shell_prefix_command(prefix: &str, command: &str) -> String {
    // Split on the last space before a dash to separate executable from
    // arguments (e.g. "bash -c" -> exec="bash", args="-c").
    if let Some(space_idx) = prefix.rfind(" -") {
        let exec_path = &prefix[..space_idx];
        let args = &prefix[space_idx + 1..]; // includes the '-'
        format!(
            "{} {} {}",
            shell_quote_single(exec_path),
            args,
            shell_quote_single(command)
        )
    } else {
        format!(
            "{} {}",
            shell_quote_single(prefix),
            shell_quote_single(command)
        )
    }
}

// ---------------------------------------------------------------------------
// Tests
// ---------------------------------------------------------------------------

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn simple_prefix() {
        let result = format_shell_prefix_command("bash", "echo hello");
        assert_eq!(result, "'bash' 'echo hello'");
    }

    #[test]
    fn prefix_with_args() {
        let result = format_shell_prefix_command("/usr/bin/bash -c", "echo hello");
        assert_eq!(result, "'/usr/bin/bash' -c 'echo hello'");
    }

    #[test]
    fn prefix_with_spaces_in_path() {
        let result =
            format_shell_prefix_command("C:\\Program Files\\Git\\bin\\bash.exe -c", "echo hello");
        assert_eq!(
            result,
            "'C:\\Program Files\\Git\\bin\\bash.exe' -c 'echo hello'"
        );
    }

    #[test]
    fn prefix_with_embedded_single_quote() {
        let result = format_shell_prefix_command("bash", "echo it's done");
        assert_eq!(result, "'bash' 'it'\"'\"'s done'");
    }
}
