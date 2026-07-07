//! Command spec for `nohup` — wrapper command.

use crate::bash_security::types::{Argument, CommandSpec};

/// Returns the command specification for `nohup`.
pub fn spec() -> CommandSpec {
    CommandSpec {
        name: "nohup".to_string(),
        description: Some("Run a command immune to hangups".to_string()),
        subcommands: None,
        args: Some(vec![Argument {
            name: Some("command".to_string()),
            description: Some("Command to run with nohup".to_string()),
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
