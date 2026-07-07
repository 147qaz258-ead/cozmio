//! Git utilities for repository detection.

use std::path::{Path, PathBuf};

/// Find the canonical git root directory by searching upward from the given path.
/// Returns `None` if no `.git` directory or file is found.
pub fn find_canonical_git_root(start: &Path) -> Option<PathBuf> {
    let mut current = start.to_path_buf();
    loop {
        if current.join(".git").exists() {
            return Some(current);
        }
        if !current.pop() {
            return None;
        }
    }
}
