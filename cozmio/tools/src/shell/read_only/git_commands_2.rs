//! Git read-only command definitions (Part 2: blame through branch).
//!
//! Commands: git blame, git ls-files, git config --get, git remote,
//! git merge-base, git rev-parse, git rev-list, git describe,
//! git cat-file, git for-each-ref, git grep, git stash show,
//! git worktree list, git tag, git branch.

use super::super::git_shared_flags::{
    merge_flags, GIT_AUTHOR_FILTER_FLAGS, GIT_COLOR_FLAGS, GIT_COUNT_FLAGS, GIT_DATE_FILTER_FLAGS,
    GIT_LOG_DISPLAY_FLAGS, GIT_PATCH_FLAGS, GIT_REF_SELECTION_FLAGS, GIT_STAT_FLAGS,
};
use super::super::types::{ExternalCommandConfig, FlagArgType};

/// Returns git read-only commands (Part 2: blame through branch).
pub fn git_read_only_commands_part2() -> Vec<(String, ExternalCommandConfig)> {
    let mut cmds = Vec::new();

    // git blame
    cmds.push((
        "git blame".to_string(),
        ExternalCommandConfig {
            safe_flags: merge_flags(&[
                GIT_COLOR_FLAGS,
                &[
                    ("-L", FlagArgType::String),
                    ("--porcelain", FlagArgType::None),
                    ("-p", FlagArgType::None),
                    ("--line-porcelain", FlagArgType::None),
                    ("--incremental", FlagArgType::None),
                    ("--root", FlagArgType::None),
                    ("--show-stats", FlagArgType::None),
                    ("--show-name", FlagArgType::None),
                    ("--show-number", FlagArgType::None),
                    ("-n", FlagArgType::None),
                    ("--show-email", FlagArgType::None),
                    ("-e", FlagArgType::None),
                    ("-f", FlagArgType::None),
                    ("--date", FlagArgType::String),
                    ("-w", FlagArgType::None),
                    ("--ignore-rev", FlagArgType::String),
                    ("--ignore-revs-file", FlagArgType::String),
                    ("-M", FlagArgType::None),
                    ("-C", FlagArgType::None),
                    ("--score-debug", FlagArgType::None),
                    ("--abbrev", FlagArgType::Number),
                    ("-s", FlagArgType::None),
                    ("-l", FlagArgType::None),
                    ("-t", FlagArgType::None),
                ],
            ]),
            ..Default::default()
        },
    ));

    // git ls-files
    cmds.push((
        "git ls-files".to_string(),
        ExternalCommandConfig {
            safe_flags: merge_flags(&[&[
                ("--cached", FlagArgType::None),
                ("-c", FlagArgType::None),
                ("--deleted", FlagArgType::None),
                ("-d", FlagArgType::None),
                ("--modified", FlagArgType::None),
                ("-m", FlagArgType::None),
                ("--others", FlagArgType::None),
                ("-o", FlagArgType::None),
                ("--ignored", FlagArgType::None),
                ("-i", FlagArgType::None),
                ("--stage", FlagArgType::None),
                ("-s", FlagArgType::None),
                ("--killed", FlagArgType::None),
                ("-k", FlagArgType::None),
                ("--unmerged", FlagArgType::None),
                ("-u", FlagArgType::None),
                ("--directory", FlagArgType::None),
                ("--no-empty-directory", FlagArgType::None),
                ("--eol", FlagArgType::None),
                ("--full-name", FlagArgType::None),
                ("--abbrev", FlagArgType::Number),
                ("--debug", FlagArgType::None),
                ("-z", FlagArgType::None),
                ("-t", FlagArgType::None),
                ("-v", FlagArgType::None),
                ("-f", FlagArgType::None),
                ("--exclude", FlagArgType::String),
                ("-x", FlagArgType::String),
                ("--exclude-from", FlagArgType::String),
                ("-X", FlagArgType::String),
                ("--exclude-per-directory", FlagArgType::String),
                ("--exclude-standard", FlagArgType::None),
                ("--error-unmatch", FlagArgType::None),
                ("--recurse-submodules", FlagArgType::None),
            ]]),
            ..Default::default()
        },
    ));

    // git config --get
    cmds.push((
        "git config --get".to_string(),
        ExternalCommandConfig {
            safe_flags: merge_flags(&[&[
                ("--local", FlagArgType::None),
                ("--global", FlagArgType::None),
                ("--system", FlagArgType::None),
                ("--worktree", FlagArgType::None),
                ("--default", FlagArgType::String),
                ("--type", FlagArgType::String),
                ("--bool", FlagArgType::None),
                ("--int", FlagArgType::None),
                ("--bool-or-int", FlagArgType::None),
                ("--path", FlagArgType::None),
                ("--expiry-date", FlagArgType::None),
                ("-z", FlagArgType::None),
                ("--null", FlagArgType::None),
                ("--name-only", FlagArgType::None),
                ("--show-origin", FlagArgType::None),
                ("--show-scope", FlagArgType::None),
            ]]),
            ..Default::default()
        },
    ));

    // git remote show (must come BEFORE git remote)
    cmds.push((
        "git remote show".to_string(),
        ExternalCommandConfig {
            safe_flags: merge_flags(&[&[("-n", FlagArgType::None)]]),
            additional_command_is_dangerous: Some(git_remote_show_is_dangerous),
            ..Default::default()
        },
    ));

    // git remote
    cmds.push((
        "git remote".to_string(),
        ExternalCommandConfig {
            safe_flags: merge_flags(&[&[
                ("-v", FlagArgType::None),
                ("--verbose", FlagArgType::None),
            ]]),
            additional_command_is_dangerous: Some(git_remote_is_dangerous),
            ..Default::default()
        },
    ));

    // git merge-base
    cmds.push((
        "git merge-base".to_string(),
        ExternalCommandConfig {
            safe_flags: merge_flags(&[&[
                ("--is-ancestor", FlagArgType::None),
                ("--fork-point", FlagArgType::None),
                ("--octopus", FlagArgType::None),
                ("--independent", FlagArgType::None),
                ("--all", FlagArgType::None),
            ]]),
            ..Default::default()
        },
    ));

    // git rev-parse
    cmds.push((
        "git rev-parse".to_string(),
        ExternalCommandConfig {
            safe_flags: merge_flags(&[&[
                ("--verify", FlagArgType::None),
                ("--short", FlagArgType::String),
                ("--abbrev-ref", FlagArgType::None),
                ("--symbolic", FlagArgType::None),
                ("--symbolic-full-name", FlagArgType::None),
                ("--show-toplevel", FlagArgType::None),
                ("--show-cdup", FlagArgType::None),
                ("--show-prefix", FlagArgType::None),
                ("--git-dir", FlagArgType::None),
                ("--git-common-dir", FlagArgType::None),
                ("--absolute-git-dir", FlagArgType::None),
                ("--show-superproject-working-tree", FlagArgType::None),
                ("--is-inside-work-tree", FlagArgType::None),
                ("--is-inside-git-dir", FlagArgType::None),
                ("--is-bare-repository", FlagArgType::None),
                ("--is-shallow-repository", FlagArgType::None),
                ("--is-shallow-update", FlagArgType::None),
                ("--path-prefix", FlagArgType::None),
            ]]),
            ..Default::default()
        },
    ));

    // git rev-list
    cmds.push((
        "git rev-list".to_string(),
        ExternalCommandConfig {
            safe_flags: merge_flags(&[
                GIT_REF_SELECTION_FLAGS,
                GIT_DATE_FILTER_FLAGS,
                GIT_COUNT_FLAGS,
                GIT_AUTHOR_FILTER_FLAGS,
                &[
                    ("--count", FlagArgType::None),
                    ("--reverse", FlagArgType::None),
                    ("--first-parent", FlagArgType::None),
                    ("--ancestry-path", FlagArgType::None),
                    ("--merges", FlagArgType::None),
                    ("--no-merges", FlagArgType::None),
                    ("--min-parents", FlagArgType::Number),
                    ("--max-parents", FlagArgType::Number),
                    ("--no-min-parents", FlagArgType::None),
                    ("--no-max-parents", FlagArgType::None),
                    ("--skip", FlagArgType::Number),
                    ("--max-age", FlagArgType::Number),
                    ("--min-age", FlagArgType::Number),
                    ("--walk-reflogs", FlagArgType::None),
                    ("--oneline", FlagArgType::None),
                    ("--abbrev-commit", FlagArgType::None),
                    ("--pretty", FlagArgType::String),
                    ("--format", FlagArgType::String),
                    ("--abbrev", FlagArgType::Number),
                    ("--full-history", FlagArgType::None),
                    ("--dense", FlagArgType::None),
                    ("--sparse", FlagArgType::None),
                    ("--source", FlagArgType::None),
                    ("--graph", FlagArgType::None),
                ],
            ]),
            ..Default::default()
        },
    ));

    // git describe
    cmds.push((
        "git describe".to_string(),
        ExternalCommandConfig {
            safe_flags: merge_flags(&[&[
                ("--tags", FlagArgType::None),
                ("--match", FlagArgType::String),
                ("--exclude", FlagArgType::String),
                ("--long", FlagArgType::None),
                ("--abbrev", FlagArgType::Number),
                ("--always", FlagArgType::None),
                ("--contains", FlagArgType::None),
                ("--first-match", FlagArgType::None),
                ("--exact-match", FlagArgType::None),
                ("--candidates", FlagArgType::Number),
                ("--dirty", FlagArgType::None),
                ("--broken", FlagArgType::None),
            ]]),
            ..Default::default()
        },
    ));

    // git cat-file
    cmds.push((
        "git cat-file".to_string(),
        ExternalCommandConfig {
            safe_flags: merge_flags(&[&[
                ("-t", FlagArgType::None),
                ("-s", FlagArgType::None),
                ("-p", FlagArgType::None),
                ("-e", FlagArgType::None),
                ("--batch-check", FlagArgType::None),
                ("--allow-undetermined-type", FlagArgType::None),
            ]]),
            ..Default::default()
        },
    ));

    // git for-each-ref
    cmds.push((
        "git for-each-ref".to_string(),
        ExternalCommandConfig {
            safe_flags: merge_flags(&[&[
                ("--format", FlagArgType::String),
                ("--sort", FlagArgType::String),
                ("--count", FlagArgType::Number),
                ("--contains", FlagArgType::String),
                ("--no-contains", FlagArgType::String),
                ("--merged", FlagArgType::String),
                ("--no-merged", FlagArgType::String),
                ("--points-at", FlagArgType::String),
            ]]),
            ..Default::default()
        },
    ));

    // git grep
    cmds.push((
        "git grep".to_string(),
        ExternalCommandConfig {
            safe_flags: merge_flags(&[&[
                ("-e", FlagArgType::String),
                ("-E", FlagArgType::None),
                ("--extended-regexp", FlagArgType::None),
                ("-G", FlagArgType::None),
                ("--basic-regexp", FlagArgType::None),
                ("-F", FlagArgType::None),
                ("--fixed-strings", FlagArgType::None),
                ("-P", FlagArgType::None),
                ("--perl-regexp", FlagArgType::None),
                ("-i", FlagArgType::None),
                ("--ignore-case", FlagArgType::None),
                ("-v", FlagArgType::None),
                ("--invert-match", FlagArgType::None),
                ("-w", FlagArgType::None),
                ("--word-regexp", FlagArgType::None),
                ("-n", FlagArgType::None),
                ("--line-number", FlagArgType::None),
                ("-c", FlagArgType::None),
                ("--count", FlagArgType::None),
                ("-l", FlagArgType::None),
                ("--files-with-matches", FlagArgType::None),
                ("-L", FlagArgType::None),
                ("--files-without-match", FlagArgType::None),
                ("-h", FlagArgType::None),
                ("-H", FlagArgType::None),
                ("--heading", FlagArgType::None),
                ("--break", FlagArgType::None),
                ("--full-name", FlagArgType::None),
                ("--color", FlagArgType::None),
                ("--no-color", FlagArgType::None),
                ("-o", FlagArgType::None),
                ("--only-matching", FlagArgType::None),
                ("-A", FlagArgType::Number),
                ("--after-context", FlagArgType::Number),
                ("-B", FlagArgType::Number),
                ("--before-context", FlagArgType::Number),
                ("-C", FlagArgType::Number),
                ("--context", FlagArgType::Number),
                ("--and", FlagArgType::None),
                ("--or", FlagArgType::None),
                ("--not", FlagArgType::None),
                ("--max-depth", FlagArgType::Number),
                ("--untracked", FlagArgType::None),
                ("--no-index", FlagArgType::None),
                ("--recurse-submodules", FlagArgType::None),
                ("--cached", FlagArgType::None),
                ("--threads", FlagArgType::Number),
                ("-q", FlagArgType::None),
                ("--quiet", FlagArgType::None),
            ]]),
            ..Default::default()
        },
    ));

    // git stash show
    cmds.push((
        "git stash show".to_string(),
        ExternalCommandConfig {
            safe_flags: merge_flags(&[
                GIT_STAT_FLAGS,
                GIT_COLOR_FLAGS,
                GIT_PATCH_FLAGS,
                &[
                    ("--word-diff", FlagArgType::None),
                    ("--word-diff-regex", FlagArgType::String),
                    ("--diff-filter", FlagArgType::String),
                    ("--abbrev", FlagArgType::Number),
                ],
            ]),
            ..Default::default()
        },
    ));

    // git worktree list
    cmds.push((
        "git worktree list".to_string(),
        ExternalCommandConfig {
            safe_flags: merge_flags(&[&[
                ("--porcelain", FlagArgType::None),
                ("-v", FlagArgType::None),
                ("--verbose", FlagArgType::None),
                ("--expire", FlagArgType::String),
            ]]),
            ..Default::default()
        },
    ));

    // git tag
    cmds.push((
        "git tag".to_string(),
        ExternalCommandConfig {
            safe_flags: merge_flags(&[&[
                ("-l", FlagArgType::None),
                ("--list", FlagArgType::None),
                ("-n", FlagArgType::Number),
                ("--contains", FlagArgType::String),
                ("--no-contains", FlagArgType::String),
                ("--merged", FlagArgType::String),
                ("--no-merged", FlagArgType::String),
                ("--sort", FlagArgType::String),
                ("--format", FlagArgType::String),
                ("--points-at", FlagArgType::String),
                ("--column", FlagArgType::None),
                ("--no-column", FlagArgType::None),
                ("-i", FlagArgType::None),
                ("--ignore-case", FlagArgType::None),
            ]]),
            additional_command_is_dangerous: Some(git_tag_is_dangerous),
            ..Default::default()
        },
    ));

    // git branch
    cmds.push((
        "git branch".to_string(),
        ExternalCommandConfig {
            safe_flags: merge_flags(&[&[
                ("-l", FlagArgType::None),
                ("--list", FlagArgType::None),
                ("-a", FlagArgType::None),
                ("--all", FlagArgType::None),
                ("-r", FlagArgType::None),
                ("--remotes", FlagArgType::None),
                ("-v", FlagArgType::None),
                ("-vv", FlagArgType::None),
                ("--verbose", FlagArgType::None),
                ("--color", FlagArgType::None),
                ("--no-color", FlagArgType::None),
                ("--column", FlagArgType::None),
                ("--no-column", FlagArgType::None),
                ("--abbrev", FlagArgType::Number),
                ("--no-abbrev", FlagArgType::None),
                ("--contains", FlagArgType::String),
                ("--no-contains", FlagArgType::String),
                ("--merged", FlagArgType::None),
                ("--no-merged", FlagArgType::None),
                ("--points-at", FlagArgType::String),
                ("--sort", FlagArgType::String),
                ("--show-current", FlagArgType::None),
                ("-i", FlagArgType::None),
                ("--ignore-case", FlagArgType::None),
            ]]),
            additional_command_is_dangerous: Some(git_branch_is_dangerous),
            ..Default::default()
        },
    ));

    cmds
}

// ---- Security callbacks ----

/// Callback: git remote show — allow exactly one alphanumeric remote name.
fn git_remote_show_is_dangerous(_raw_command: &str, args: &[&str]) -> bool {
    let positional: Vec<&&str> = args.iter().filter(|a| **a != "-n").collect();
    if positional.len() != 1 {
        return true;
    }
    let name = *positional[0];
    !name
        .chars()
        .all(|c| c.is_alphanumeric() || c == '_' || c == '-')
}

/// Callback: git remote — only allow bare `git remote` or `git remote -v/--verbose`.
fn git_remote_is_dangerous(_raw_command: &str, args: &[&str]) -> bool {
    args.iter().any(|a| *a != "-v" && *a != "--verbose")
}

/// Callback: git tag — block tag creation via positional arguments.
fn git_tag_is_dangerous(_raw_command: &str, args: &[&str]) -> bool {
    let flags_with_args: &[&str] = &[
        "--contains",
        "--no-contains",
        "--merged",
        "--no-merged",
        "--points-at",
        "--sort",
        "--format",
        "-n",
    ];
    let mut i = 0;
    let mut seen_list_flag = false;
    let mut seen_dash_dash = false;

    while i < args.len() {
        let token = args[i];
        if token.is_empty() {
            i += 1;
            continue;
        }
        if token == "--" && !seen_dash_dash {
            seen_dash_dash = true;
            i += 1;
            continue;
        }
        if !seen_dash_dash && token.starts_with('-') {
            if token == "--list" || token == "-l" {
                seen_list_flag = true;
            } else if token.len() > 2
                && token.as_bytes()[0] == b'-'
                && token.as_bytes()[1] != b'-'
                && !token.contains('=')
                && token[1..].contains('l')
            {
                seen_list_flag = true;
            }
            if token.contains('=') {
                i += 1;
            } else if flags_with_args.contains(&token) {
                i += 2;
            } else {
                i += 1;
            }
        } else if !seen_list_flag {
            return true;
        } else {
            i += 1;
        }
    }
    false
}

/// Callback: git branch — block branch creation via positional arguments.
fn git_branch_is_dangerous(_raw_command: &str, args: &[&str]) -> bool {
    let flags_with_args: &[&str] = &["--contains", "--no-contains", "--points-at", "--sort"];
    let flags_with_optional_args: &[&str] = &["--merged", "--no-merged"];
    let mut i = 0;
    let mut last_flag = "";
    let mut seen_list_flag = false;
    let mut seen_dash_dash = false;

    while i < args.len() {
        let token = args[i];
        if token.is_empty() {
            i += 1;
            continue;
        }
        if token == "--" && !seen_dash_dash {
            seen_dash_dash = true;
            last_flag = "";
            i += 1;
            continue;
        }
        if !seen_dash_dash && token.starts_with('-') {
            if token == "--list" || token == "-l" {
                seen_list_flag = true;
            } else if token.len() > 2
                && token.as_bytes()[0] == b'-'
                && token.as_bytes()[1] != b'-'
                && !token.contains('=')
                && token[1..].contains('l')
            {
                seen_list_flag = true;
            }
            if token.contains('=') {
                last_flag = token.split('=').next().unwrap_or("");
                i += 1;
            } else if flags_with_args.contains(&token) {
                last_flag = token;
                i += 2;
            } else {
                last_flag = token;
                i += 1;
            }
        } else {
            let last_has_optional = flags_with_optional_args.contains(&last_flag);
            if !seen_list_flag && !last_has_optional {
                return true;
            }
            i += 1;
        }
    }
    false
}
