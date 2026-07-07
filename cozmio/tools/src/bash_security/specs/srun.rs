//! Command spec for `srun` — SLURM wrapper command.

use crate::bash_security::types::{Argument, CommandOption, CommandSpec};

/// Returns the command specification for `srun`.
pub fn spec() -> CommandSpec {
    CommandSpec {
        name: "srun".to_string(),
        description: Some("Run a command on SLURM cluster nodes".to_string()),
        subcommands: None,
        args: Some(vec![Argument {
            name: Some("command".to_string()),
            description: Some("Command to run on the cluster".to_string()),
            is_dangerous: None,
            is_variadic: None,
            is_optional: None,
            is_command: Some(true),
            is_module: None,
            is_script: None,
        }]),
        options: Some(vec![
            CommandOption {
                name: vec!["-n".to_string(), "--ntasks".to_string()],
                description: Some("Number of tasks".to_string()),
                args: Some(vec![Argument {
                    name: Some("count".to_string()),
                    description: Some("Number of tasks to run".to_string()),
                    is_dangerous: None,
                    is_variadic: None,
                    is_optional: None,
                    is_command: None,
                    is_module: None,
                    is_script: None,
                }]),
                is_required: None,
            },
            CommandOption {
                name: vec!["-N".to_string(), "--nodes".to_string()],
                description: Some("Number of nodes".to_string()),
                args: Some(vec![Argument {
                    name: Some("count".to_string()),
                    description: Some("Number of nodes to allocate".to_string()),
                    is_dangerous: None,
                    is_variadic: None,
                    is_optional: None,
                    is_command: None,
                    is_module: None,
                    is_script: None,
                }]),
                is_required: None,
            },
        ]),
    }
}
