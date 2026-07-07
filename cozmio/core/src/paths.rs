//! Centralized path constants for the Cozmio config directory.
//!
//! All runtime code that constructs `.claude/` (or future `.cozmio/`) paths
//! should use these functions so the directory name can be switched in one
//! place.  Phase 1 keeps the value as `.claude` for backward compatibility;
//! Phase 2 will change to `.cozmio` with a fallback check.

/// Returns the Cozmio config directory name.
///
/// Currently `".claude"` for backward compatibility.
/// Phase 2 will switch to `".cozmio"` with a fallback to `".claude"`.
pub fn cozmio_dir_name() -> &'static str {
    ".claude"
}

/// Returns the Cozmio config file name (lives in the project root or home).
///
/// Currently `".claude.json"` for backward compatibility.
pub fn cozmio_config_file() -> &'static str {
    ".claude.json"
}
