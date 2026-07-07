//! Command spec for `sleep`.

use crate::bash_security::types::{Argument, CommandSpec};

/// Returns the command specification for `sleep`.
pub fn spec() -> CommandSpec {
    CommandSpec {
        name: "sleep".to_string(),
        description: Some("Delay for a specified amount of time".to_string()),
        subcommands: None,
        args: Some(vec![Argument {
            name: Some("duration".to_string()),
            description: Some(
                "Duration to sleep (seconds or with suffix like 5s, 2m, 1h)".to_string(),
            ),
            is_dangerous: None,
            is_variadic: None,
            is_optional: Some(false),
            is_command: None,
            is_module: None,
            is_script: None,
        }]),
        options: None,
    }
}
