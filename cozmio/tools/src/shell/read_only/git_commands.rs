//! Git read-only command definitions — aggregator.
//!
//! Re-exports from `git_commands_1` and `git_commands_2`, and provides
//! the combined `git_read_only_commands()` function.

use super::types::ExternalCommandConfig;

#[path = "git_commands_1.rs"]
mod git_commands_1;
#[path = "git_commands_2.rs"]
mod git_commands_2;

pub use git_commands_1::git_read_only_commands_part1;
pub use git_commands_2::git_read_only_commands_part2;

/// Returns the complete map of git read-only command configurations.
pub fn git_read_only_commands() -> Vec<(String, ExternalCommandConfig)> {
    let mut cmds = git_read_only_commands_part1();
    cmds.extend(git_read_only_commands_part2());
    cmds
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn git_commands_are_non_empty() {
        let cmds = git_read_only_commands();
        assert!(!cmds.is_empty());
        let names: Vec<&str> = cmds.iter().map(|(n, _)| n.as_str()).collect();
        assert!(names.contains(&"git diff"));
        assert!(names.contains(&"git log"));
        assert!(names.contains(&"git status"));
        assert!(names.contains(&"git branch"));
        assert!(names.contains(&"git tag"));
    }
}
