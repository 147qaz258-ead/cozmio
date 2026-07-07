//! Git read-only command definitions (Part 1: diff through reflog).
//!
//! Commands: git diff, git log, git show, git shortlog, git reflog,
//! git stash list, git ls-remote, git status.

use super::super::git_shared_flags::{
    merge_flags, GIT_AUTHOR_FILTER_FLAGS, GIT_COLOR_FLAGS, GIT_COUNT_FLAGS, GIT_DATE_FILTER_FLAGS,
    GIT_LOG_DISPLAY_FLAGS, GIT_PATCH_FLAGS, GIT_REF_SELECTION_FLAGS, GIT_STAT_FLAGS,
};
use super::super::types::{ExternalCommandConfig, FlagArgType};

/// Returns git read-only commands (Part 1: diff through reflog).
pub fn git_read_only_commands_part1() -> Vec<(String, ExternalCommandConfig)> {
    let mut cmds = Vec::new();

    // git diff
    cmds.push((
        "git diff".to_string(),
        ExternalCommandConfig {
            safe_flags: merge_flags(&[
                GIT_STAT_FLAGS,
                GIT_COLOR_FLAGS,
                &[
                    ("--dirstat", FlagArgType::None),
                    ("--summary", FlagArgType::None),
                    ("--patch-with-stat", FlagArgType::None),
                    ("--word-diff", FlagArgType::None),
                    ("--word-diff-regex", FlagArgType::String),
                    ("--color-words", FlagArgType::None),
                    ("--no-renames", FlagArgType::None),
                    ("--no-ext-diff", FlagArgType::None),
                    ("--check", FlagArgType::None),
                    ("--ws-error-highlight", FlagArgType::String),
                    ("--full-index", FlagArgType::None),
                    ("--binary", FlagArgType::None),
                    ("--abbrev", FlagArgType::Number),
                    ("--break-rewrites", FlagArgType::None),
                    ("--find-renames", FlagArgType::None),
                    ("--find-copies", FlagArgType::None),
                    ("--find-copies-harder", FlagArgType::None),
                    ("--irreversible-delete", FlagArgType::None),
                    ("--diff-algorithm", FlagArgType::String),
                    ("--histogram", FlagArgType::None),
                    ("--patience", FlagArgType::None),
                    ("--minimal", FlagArgType::None),
                    ("--ignore-space-at-eol", FlagArgType::None),
                    ("--ignore-space-change", FlagArgType::None),
                    ("--ignore-all-space", FlagArgType::None),
                    ("--ignore-blank-lines", FlagArgType::None),
                    ("--inter-hunk-context", FlagArgType::Number),
                    ("--function-context", FlagArgType::None),
                    ("--exit-code", FlagArgType::None),
                    ("--quiet", FlagArgType::None),
                    ("--cached", FlagArgType::None),
                    ("--staged", FlagArgType::None),
                    ("--pickaxe-regex", FlagArgType::None),
                    ("--pickaxe-all", FlagArgType::None),
                    ("--no-index", FlagArgType::None),
                    ("--relative", FlagArgType::String),
                    ("--diff-filter", FlagArgType::String),
                    ("-u", FlagArgType::None),
                    ("-M", FlagArgType::None),
                    ("-C", FlagArgType::None),
                    ("-B", FlagArgType::None),
                    ("-D", FlagArgType::None),
                    ("-l", FlagArgType::None),
                    ("-S", FlagArgType::String),
                    ("-G", FlagArgType::String),
                    ("-O", FlagArgType::String),
                    ("-R", FlagArgType::None),
                ],
            ]),
            ..Default::default()
        },
    ));

    // git log
    cmds.push((
        "git log".to_string(),
        ExternalCommandConfig {
            safe_flags: merge_flags(&[
                GIT_LOG_DISPLAY_FLAGS,
                GIT_REF_SELECTION_FLAGS,
                GIT_DATE_FILTER_FLAGS,
                GIT_COUNT_FLAGS,
                GIT_STAT_FLAGS,
                GIT_COLOR_FLAGS,
                GIT_PATCH_FLAGS,
                GIT_AUTHOR_FILTER_FLAGS,
                &[
                    ("--abbrev-commit", FlagArgType::None),
                    ("--full-history", FlagArgType::None),
                    ("--dense", FlagArgType::None),
                    ("--sparse", FlagArgType::None),
                    ("--simplify-merges", FlagArgType::None),
                    ("--ancestry-path", FlagArgType::None),
                    ("--source", FlagArgType::None),
                    ("--first-parent", FlagArgType::None),
                    ("--merges", FlagArgType::None),
                    ("--no-merges", FlagArgType::None),
                    ("--reverse", FlagArgType::None),
                    ("--walk-reflogs", FlagArgType::None),
                    ("--skip", FlagArgType::Number),
                    ("--max-age", FlagArgType::Number),
                    ("--min-age", FlagArgType::Number),
                    ("--no-min-parents", FlagArgType::None),
                    ("--no-max-parents", FlagArgType::None),
                    ("--follow", FlagArgType::None),
                    ("--no-walk", FlagArgType::None),
                    ("--left-right", FlagArgType::None),
                    ("--cherry-mark", FlagArgType::None),
                    ("--cherry-pick", FlagArgType::None),
                    ("--boundary", FlagArgType::None),
                    ("--topo-order", FlagArgType::None),
                    ("--date-order", FlagArgType::None),
                    ("--author-date-order", FlagArgType::None),
                    ("--pretty", FlagArgType::String),
                    ("--format", FlagArgType::String),
                    ("--diff-filter", FlagArgType::String),
                    ("-S", FlagArgType::String),
                    ("-G", FlagArgType::String),
                    ("--pickaxe-regex", FlagArgType::None),
                    ("--pickaxe-all", FlagArgType::None),
                ],
            ]),
            ..Default::default()
        },
    ));

    // git show
    cmds.push((
        "git show".to_string(),
        ExternalCommandConfig {
            safe_flags: merge_flags(&[
                GIT_LOG_DISPLAY_FLAGS,
                GIT_STAT_FLAGS,
                GIT_COLOR_FLAGS,
                GIT_PATCH_FLAGS,
                &[
                    ("--abbrev-commit", FlagArgType::None),
                    ("--word-diff", FlagArgType::None),
                    ("--word-diff-regex", FlagArgType::String),
                    ("--color-words", FlagArgType::None),
                    ("--pretty", FlagArgType::String),
                    ("--format", FlagArgType::String),
                    ("--first-parent", FlagArgType::None),
                    ("--raw", FlagArgType::None),
                    ("--diff-filter", FlagArgType::String),
                    ("-m", FlagArgType::None),
                    ("--quiet", FlagArgType::None),
                ],
            ]),
            ..Default::default()
        },
    ));

    // git shortlog
    cmds.push((
        "git shortlog".to_string(),
        ExternalCommandConfig {
            safe_flags: merge_flags(&[
                GIT_REF_SELECTION_FLAGS,
                GIT_DATE_FILTER_FLAGS,
                &[
                    ("-s", FlagArgType::None),
                    ("--summary", FlagArgType::None),
                    ("-n", FlagArgType::None),
                    ("--numbered", FlagArgType::None),
                    ("-e", FlagArgType::None),
                    ("--email", FlagArgType::None),
                    ("-c", FlagArgType::None),
                    ("--committer", FlagArgType::None),
                    ("--group", FlagArgType::String),
                    ("--format", FlagArgType::String),
                    ("--no-merges", FlagArgType::None),
                    ("--author", FlagArgType::String),
                ],
            ]),
            ..Default::default()
        },
    ));

    // git reflog
    cmds.push((
        "git reflog".to_string(),
        ExternalCommandConfig {
            safe_flags: merge_flags(&[
                GIT_LOG_DISPLAY_FLAGS,
                GIT_REF_SELECTION_FLAGS,
                GIT_DATE_FILTER_FLAGS,
                GIT_COUNT_FLAGS,
                GIT_AUTHOR_FILTER_FLAGS,
            ]),
            additional_command_is_dangerous: Some(git_reflog_is_dangerous),
            ..Default::default()
        },
    ));

    // git stash list
    cmds.push((
        "git stash list".to_string(),
        ExternalCommandConfig {
            safe_flags: merge_flags(&[
                GIT_LOG_DISPLAY_FLAGS,
                GIT_REF_SELECTION_FLAGS,
                GIT_COUNT_FLAGS,
            ]),
            ..Default::default()
        },
    ));

    // git ls-remote
    cmds.push((
        "git ls-remote".to_string(),
        ExternalCommandConfig {
            safe_flags: merge_flags(&[&[
                ("--branches", FlagArgType::None),
                ("-b", FlagArgType::None),
                ("--tags", FlagArgType::None),
                ("-t", FlagArgType::None),
                ("--heads", FlagArgType::None),
                ("-h", FlagArgType::None),
                ("--refs", FlagArgType::None),
                ("--quiet", FlagArgType::None),
                ("-q", FlagArgType::None),
                ("--exit-code", FlagArgType::None),
                ("--get-url", FlagArgType::None),
                ("--symref", FlagArgType::None),
                ("--sort", FlagArgType::String),
            ]]),
            ..Default::default()
        },
    ));

    // git status
    cmds.push((
        "git status".to_string(),
        ExternalCommandConfig {
            safe_flags: merge_flags(&[&[
                ("--short", FlagArgType::None),
                ("-s", FlagArgType::None),
                ("--branch", FlagArgType::None),
                ("-b", FlagArgType::None),
                ("--porcelain", FlagArgType::None),
                ("--long", FlagArgType::None),
                ("--verbose", FlagArgType::None),
                ("-v", FlagArgType::None),
                ("--untracked-files", FlagArgType::String),
                ("-u", FlagArgType::String),
                ("--ignored", FlagArgType::None),
                ("--ignore-submodules", FlagArgType::String),
                ("--column", FlagArgType::None),
                ("--no-column", FlagArgType::None),
                ("--ahead-behind", FlagArgType::None),
                ("--no-ahead-behind", FlagArgType::None),
                ("--renames", FlagArgType::None),
                ("--no-renames", FlagArgType::None),
                ("--find-renames", FlagArgType::String),
                ("-M", FlagArgType::String),
            ]]),
            ..Default::default()
        },
    ));

    cmds
}

/// Callback: git reflog — block `expire`, `delete`, `exists` subcommands.
fn git_reflog_is_dangerous(_raw_command: &str, args: &[&str]) -> bool {
    let dangerous = ["expire", "delete", "exists"];
    for token in args {
        if token.is_empty() || token.starts_with('-') {
            continue;
        }
        if dangerous.contains(&token) {
            return true;
        }
        return false;
    }
    false
}
