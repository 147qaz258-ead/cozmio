//! Bash command specifications.
//!
//! Each submodule defines a [`CommandSpec`] for a specific shell command.
//! Use [`all_specs`] to collect every spec into a single vector.

pub mod alias;
pub mod nohup;
pub mod pyright;
pub mod sleep;
pub mod srun;
pub mod time;
pub mod timeout;

use crate::bash_security::types::CommandSpec;

/// Returns all command specs in the registry.
///
/// The order matches the original TypeScript index: pyright, timeout, sleep,
/// alias, nohup, time, srun.
pub fn all_specs() -> Vec<CommandSpec> {
    vec![
        pyright::spec(),
        timeout::spec(),
        sleep::spec(),
        alias::spec(),
        nohup::spec(),
        time::spec(),
        srun::spec(),
    ]
}
