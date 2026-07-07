//! Path sanitization and normalization utilities.

use std::path::{Path, PathBuf};

/// Sanitize a path for safe use as a directory name or file system key.
/// Replaces path separators and other problematic characters with underscores.
pub fn sanitize_path(path: &Path) -> String {
    let s = path.to_string_lossy();
    s.chars()
        .map(|c| {
            if c == '/' || c == '\\' || c == ':' || c == '\0' {
                '_'
            } else {
                c
            }
        })
        .collect()
}

/// Normalize a path by resolving `.` and `..` components without touching
/// the filesystem. This is a pure lexical operation.
pub fn normalize_path(path: &Path) -> PathBuf {
    let mut components = Vec::new();
    for component in path.components() {
        match component {
            std::path::Component::CurDir => {}
            std::path::Component::ParentDir => {
                if components.last().map_or(false, |c| {
                    !matches!(
                        c,
                        std::path::Component::RootDir | std::path::Component::Prefix(_)
                    )
                }) {
                    components.pop();
                } else {
                    components.push(component);
                }
            }
            c => components.push(c),
        }
    }
    components.iter().collect()
}
