//! Shared git flag groups used across multiple git subcommands.

use super::types::FlagArgType;

/// Git ref selection flags.
pub const GIT_REF_SELECTION_FLAGS: &[(&str, FlagArgType)] = &[
    ("--all", FlagArgType::None),
    ("--branches", FlagArgType::None),
    ("--tags", FlagArgType::None),
    ("--remotes", FlagArgType::None),
];

/// Git date filter flags.
pub const GIT_DATE_FILTER_FLAGS: &[(&str, FlagArgType)] = &[
    ("--since", FlagArgType::String),
    ("--after", FlagArgType::String),
    ("--until", FlagArgType::String),
    ("--before", FlagArgType::String),
];

/// Git log display flags.
pub const GIT_LOG_DISPLAY_FLAGS: &[(&str, FlagArgType)] = &[
    ("--oneline", FlagArgType::None),
    ("--graph", FlagArgType::None),
    ("--decorate", FlagArgType::None),
    ("--no-decorate", FlagArgType::None),
    ("--date", FlagArgType::String),
    ("--relative-date", FlagArgType::None),
];

/// Git count flags.
pub const GIT_COUNT_FLAGS: &[(&str, FlagArgType)] = &[
    ("--max-count", FlagArgType::Number),
    ("-n", FlagArgType::Number),
];

/// Git stat output flags.
pub const GIT_STAT_FLAGS: &[(&str, FlagArgType)] = &[
    ("--stat", FlagArgType::None),
    ("--numstat", FlagArgType::None),
    ("--shortstat", FlagArgType::None),
    ("--name-only", FlagArgType::None),
    ("--name-status", FlagArgType::None),
];

/// Git color output flags.
pub const GIT_COLOR_FLAGS: &[(&str, FlagArgType)] = &[
    ("--color", FlagArgType::None),
    ("--no-color", FlagArgType::None),
];

/// Git patch display flags.
pub const GIT_PATCH_FLAGS: &[(&str, FlagArgType)] = &[
    ("--patch", FlagArgType::None),
    ("-p", FlagArgType::None),
    ("--no-patch", FlagArgType::None),
    ("--no-ext-diff", FlagArgType::None),
    ("-s", FlagArgType::None),
];

/// Git author/committer filter flags.
pub const GIT_AUTHOR_FILTER_FLAGS: &[(&str, FlagArgType)] = &[
    ("--author", FlagArgType::String),
    ("--committer", FlagArgType::String),
    ("--grep", FlagArgType::String),
];

/// Helper to merge multiple flag slices into one Vec.
pub fn merge_flags(slices: &[&[(&str, FlagArgType)]]) -> Vec<(String, FlagArgType)> {
    slices
        .iter()
        .flat_map(|s| s.iter())
        .map(|(k, v)| (k.to_string(), *v))
        .collect()
}
