//! Command spec for `alias`.

use crate::bash_security::types::{Argument, CommandSpec};

/// Returns the command specification for `alias`.
pub fn spec() -> CommandSpec {
    CommandSpec {
        name: "alias".to_string(),
        description: Some("Create or list command aliases".to_string()),
        subcommands: None,
        args: Some(vec![Argument {
            name: Some("definition".to_string()),
            description: Some("Alias definition in the form name=value".to_string()),
            is_dangerous: None,
            is_variadic: Some(true),
            is_optional: Some(true),
            is_command: None,
            is_module: None,
            is_script: None,
        }]),
        options: None,
    }
}
