//! Command spec for `time` — wrapper command.

use crate::bash_security::types::{Argument, CommandSpec};

/// Returns the command specification for `time`.
pub fn spec() -> CommandSpec {
    CommandSpec {
        name: "time".to_string(),
        description: Some("Time a command".to_string()),
        subcommands: None,
        args: Some(vec![Argument {
            name: Some("command".to_string()),
            description: Some("Command to time".to_string()),
            is_dangerous: None,
            is_variadic: None,
            is_optional: None,
            is_command: Some(true),
            is_module: None,
            is_script: None,
        }]),
        options: None,
    }
}
