//! Command spec for `timeout` — wrapper command.

use crate::bash_security::types::{Argument, CommandSpec};

/// Returns the command specification for `timeout`.
pub fn spec() -> CommandSpec {
    CommandSpec {
        name: "timeout".to_string(),
        description: Some("Run a command with a time limit".to_string()),
        subcommands: None,
        args: Some(vec![
            Argument {
                name: Some("duration".to_string()),
                description: Some(
                    "Duration to wait before timing out (e.g., 10, 5s, 2m)".to_string(),
                ),
                is_dangerous: None,
                is_variadic: None,
                is_optional: Some(false),
                is_command: None,
                is_module: None,
                is_script: None,
            },
            Argument {
                name: Some("command".to_string()),
                description: Some("Command to run".to_string()),
                is_dangerous: None,
                is_variadic: None,
                is_optional: None,
                is_command: Some(true),
                is_module: None,
                is_script: None,
            },
        ]),
        options: None,
    }
}
