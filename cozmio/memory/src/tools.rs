use std::path::Path;

use super::paths::MemoryRuntimePaths;

/// Read a memory file (spine, branch, or chunk) by path.
/// Returns the file content if the path is under a model-visible memory root.
pub fn read_memory(data_dir: &Path, relative_path: &str) -> Result<String, MemoryToolError> {
    let paths = MemoryRuntimePaths::from_app_paths(&crate::utils::paths::AppPaths::new(data_dir));
    let resolved = resolve_memory_path(&paths, relative_path)?;

    std::fs::read_to_string(&resolved).map_err(|e| MemoryToolError::FileNotFound {
        requested_path: relative_path.to_string(),
        resolved_path: resolved.to_string_lossy().to_string(),
        error: e.to_string(),
    })
}

/// Search memory files (spine, branches, chunks) for a query string.
pub fn grep_memory(
    data_dir: &Path,
    query: &str,
    scope: GrepScope,
) -> Result<Vec<GrepHit>, MemoryToolError> {
    let paths = MemoryRuntimePaths::from_app_paths(&crate::utils::paths::AppPaths::new(data_dir));
    let mut hits = Vec::new();

    let files_to_search =
        match scope {
            GrepScope::Spine => {
                vec![paths.spine_path.clone()]
            }
            GrepScope::Branches => {
                paths
                    .list_branch_files()
                    .map_err(|e| MemoryToolError::InternalError {
                        message: format!("list branches failed: {e}"),
                    })?
            }
            GrepScope::SpineAndBranches => {
                let mut files = vec![paths.spine_path.clone()];
                files.extend(paths.list_branch_files().map_err(|e| {
                    MemoryToolError::InternalError {
                        message: format!("list branches failed: {e}"),
                    }
                })?);
                files
            }
            GrepScope::AllMemory => {
                let mut files = vec![paths.spine_path.clone()];
                files.extend(paths.list_branch_files().map_err(|e| {
                    MemoryToolError::InternalError {
                        message: format!("list branches failed: {e}"),
                    }
                })?);
                files.extend(paths.list_chunk_files().map_err(|e| {
                    MemoryToolError::InternalError {
                        message: format!("list chunks failed: {e}"),
                    }
                })?);
                files
            }
        };

    let query_lower = query.to_lowercase();
    for file_path in &files_to_search {
        if let Ok(content) = std::fs::read_to_string(file_path) {
            for (line_num, line) in content.lines().enumerate() {
                if line.to_lowercase().contains(&query_lower) {
                    let rel_path = file_path
                        .strip_prefix(&paths.memory_root)
                        .unwrap_or(file_path)
                        .to_string_lossy()
                        .to_string();
                    hits.push(GrepHit {
                        path: rel_path,
                        line_number: line_num + 1,
                        line_content: line.to_string(),
                    });
                }
            }
        }
    }

    Ok(hits)
}

/// List all memory branches with metadata.
pub fn list_memory_branches(data_dir: &Path) -> Result<Vec<BranchSummary>, MemoryToolError> {
    let paths = MemoryRuntimePaths::from_app_paths(&crate::utils::paths::AppPaths::new(data_dir));
    let branch_files = paths
        .list_branch_files()
        .map_err(|e| MemoryToolError::InternalError {
            message: format!("list branches failed: {e}"),
        })?;

    let mut summaries = Vec::new();
    for branch_path in &branch_files {
        let meta = std::fs::metadata(branch_path).map_err(|e| MemoryToolError::FileNotFound {
            requested_path: branch_path.to_string_lossy().to_string(),
            resolved_path: branch_path.to_string_lossy().to_string(),
            error: e.to_string(),
        })?;

        let rel_path = branch_path
            .strip_prefix(&paths.branches_dir)
            .unwrap_or(branch_path)
            .to_string_lossy()
            .to_string();

        let mtime = meta
            .modified()
            .ok()
            .map(|t| {
                let dt: chrono::DateTime<chrono::Utc> = t.into();
                dt.to_rfc3339()
            })
            .unwrap_or_default();

        summaries.push(BranchSummary {
            path: rel_path,
            byte_size: meta.len(),
            updated_at: mtime,
        });
    }

    Ok(summaries)
}

/// Grep search scope.
#[derive(Debug, Clone, Copy)]
pub enum GrepScope {
    Spine,
    Branches,
    SpineAndBranches,
    AllMemory,
}

/// A grep search hit.
#[derive(Debug, Clone)]
pub struct GrepHit {
    pub path: String,
    pub line_number: usize,
    pub line_content: String,
}

/// Branch summary for listing.
#[derive(Debug, Clone)]
pub struct BranchSummary {
    pub path: String,
    pub byte_size: u64,
    pub updated_at: String,
}

/// Resolve a relative memory path to an absolute path under the memory root.
/// Only allows paths under model-visible directories (spine, branches, chunks).
fn resolve_memory_path(
    paths: &MemoryRuntimePaths,
    relative_path: &str,
) -> Result<std::path::PathBuf, MemoryToolError> {
    // Normalize the path
    let normalized = relative_path
        .replace('\\', "/")
        .trim_start_matches("memory/")
        .to_string();

    // Check against allowed prefixes
    let allowed_prefixes = ["spine.md", "branches/", "chunks/"];
    let is_allowed = allowed_prefixes
        .iter()
        .any(|prefix| normalized.starts_with(prefix) || normalized == *prefix);

    if !is_allowed {
        return Err(MemoryToolError::PathNotAllowed {
            requested_path: relative_path.to_string(),
            allowed_roots: vec![
                "memory/spine.md".to_string(),
                "memory/branches/".to_string(),
                "memory/chunks/".to_string(),
            ],
        });
    }

    let resolved = paths.memory_root.join(&normalized);

    // Ensure the resolved path is under the memory root
    let canonical_root = paths
        .memory_root
        .canonicalize()
        .unwrap_or_else(|_| paths.memory_root.clone());
    let canonical_resolved = resolved.canonicalize().unwrap_or_else(|_| resolved.clone());

    if !canonical_resolved.starts_with(&canonical_root) {
        return Err(MemoryToolError::PathNotAllowed {
            requested_path: relative_path.to_string(),
            allowed_roots: vec![
                "memory/spine.md".to_string(),
                "memory/branches/".to_string(),
                "memory/chunks/".to_string(),
            ],
        });
    }

    Ok(resolved)
}

/// Read an evidence file from the world or traces directory.
/// Evidence roots are `world` and `traces` under the data dir.
pub fn read_evidence(data_dir: &Path, relative_path: &str) -> Result<String, MemoryToolError> {
    let normalized = relative_path.replace('\\', "/");

    // Only allow world/ and traces/ evidence roots
    let allowed_prefixes = ["world/", "traces/"];
    let is_allowed = allowed_prefixes
        .iter()
        .any(|prefix| normalized.starts_with(prefix));

    if !is_allowed {
        return Err(MemoryToolError::PathNotAllowed {
            requested_path: relative_path.to_string(),
            allowed_roots: vec!["world/".to_string(), "traces/".to_string()],
        });
    }

    let resolved = data_dir.join(&normalized);

    // Ensure the resolved path is under the data dir
    let canonical_root = data_dir
        .canonicalize()
        .unwrap_or_else(|_| data_dir.to_path_buf());
    let canonical_resolved = resolved.canonicalize().unwrap_or_else(|_| resolved.clone());

    if !canonical_resolved.starts_with(&canonical_root) {
        return Err(MemoryToolError::PathNotAllowed {
            requested_path: relative_path.to_string(),
            allowed_roots: vec!["world/".to_string(), "traces/".to_string()],
        });
    }

    std::fs::read_to_string(&resolved).map_err(|e| MemoryToolError::FileNotFound {
        requested_path: relative_path.to_string(),
        resolved_path: resolved.to_string_lossy().to_string(),
        error: e.to_string(),
    })
}

/// Memory tool error with recovery fields for the model.
#[derive(Debug, Clone)]
pub enum MemoryToolError {
    PathNotAllowed {
        requested_path: String,
        allowed_roots: Vec<String>,
    },
    FileNotFound {
        requested_path: String,
        resolved_path: String,
        error: String,
    },
    InternalError {
        message: String,
    },
}

impl std::fmt::Display for MemoryToolError {
    fn fmt(&self, f: &mut std::fmt::Formatter<'_>) -> std::fmt::Result {
        match self {
            MemoryToolError::PathNotAllowed {
                requested_path,
                allowed_roots,
            } => {
                write!(
                    f,
                    "path not allowed: {requested_path}, allowed roots: {allowed_roots:?}"
                )
            }
            MemoryToolError::FileNotFound {
                requested_path,
                resolved_path,
                error,
            } => {
                write!(
                    f,
                    "file not found: {requested_path} (resolved: {resolved_path}): {error}"
                )
            }
            MemoryToolError::InternalError { message } => {
                write!(f, "internal error: {message}")
            }
        }
    }
}

impl std::error::Error for MemoryToolError {}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn read_memory_spine() {
        let dir = tempfile::tempdir().unwrap();
        let paths =
            MemoryRuntimePaths::from_app_paths(&crate::utils::paths::AppPaths::new(dir.path()));
        paths.ensure_dirs().unwrap();
        std::fs::write(&paths.spine_path, "# Spine Content\n").unwrap();

        let content = read_memory(dir.path(), "memory/spine.md").unwrap();
        assert!(content.contains("Spine Content"));
    }

    #[test]
    fn read_memory_branch() {
        let dir = tempfile::tempdir().unwrap();
        let paths =
            MemoryRuntimePaths::from_app_paths(&crate::utils::paths::AppPaths::new(dir.path()));
        paths.ensure_dirs().unwrap();
        std::fs::create_dir_all(paths.branches_dir.join("projects")).unwrap();
        std::fs::write(
            paths.branches_dir.join("projects/cozmio.md"),
            "# Cozmio Branch\n",
        )
        .unwrap();

        let content = read_memory(dir.path(), "memory/branches/projects/cozmio.md").unwrap();
        assert!(content.contains("Cozmio Branch"));
    }

    #[test]
    fn read_memory_rejects_legacy_paths() {
        let dir = tempfile::tempdir().unwrap();
        let paths =
            MemoryRuntimePaths::from_app_paths(&crate::utils::paths::AppPaths::new(dir.path()));
        paths.ensure_dirs().unwrap();

        let result = read_memory(dir.path(), "memory_compaction/something.md");
        assert!(matches!(
            result,
            Err(MemoryToolError::PathNotAllowed { .. })
        ));
    }

    #[test]
    fn read_memory_rejects_world_paths() {
        let dir = tempfile::tempdir().unwrap();
        let paths =
            MemoryRuntimePaths::from_app_paths(&crate::utils::paths::AppPaths::new(dir.path()));
        paths.ensure_dirs().unwrap();

        let result = read_memory(dir.path(), "world/current.md");
        assert!(matches!(
            result,
            Err(MemoryToolError::PathNotAllowed { .. })
        ));
    }

    #[test]
    fn grep_memory_finds_matches() {
        let dir = tempfile::tempdir().unwrap();
        let paths =
            MemoryRuntimePaths::from_app_paths(&crate::utils::paths::AppPaths::new(dir.path()));
        paths.ensure_dirs().unwrap();
        std::fs::write(&paths.spine_path, "# Spine\nContains cozmio project\n").unwrap();
        std::fs::write(
            paths.branches_dir.join("user.md"),
            "# User\nPrefers dark mode\n",
        )
        .unwrap();

        let hits = grep_memory(dir.path(), "cozmio", GrepScope::SpineAndBranches).unwrap();
        assert!(!hits.is_empty());
        assert!(hits.iter().any(|h| h.line_content.contains("cozmio")));
    }

    #[test]
    fn grep_memory_case_insensitive() {
        let dir = tempfile::tempdir().unwrap();
        let paths =
            MemoryRuntimePaths::from_app_paths(&crate::utils::paths::AppPaths::new(dir.path()));
        paths.ensure_dirs().unwrap();
        std::fs::write(&paths.spine_path, "COZMIO is great\n").unwrap();

        let hits = grep_memory(dir.path(), "cozmio", GrepScope::Spine).unwrap();
        assert_eq!(hits.len(), 1);
    }

    #[test]
    fn list_memory_branches_empty() {
        let dir = tempfile::tempdir().unwrap();
        let paths =
            MemoryRuntimePaths::from_app_paths(&crate::utils::paths::AppPaths::new(dir.path()));
        paths.ensure_dirs().unwrap();

        let branches = list_memory_branches(dir.path()).unwrap();
        assert!(branches.is_empty());
    }

    #[test]
    fn list_memory_branches_with_files() {
        let dir = tempfile::tempdir().unwrap();
        let paths =
            MemoryRuntimePaths::from_app_paths(&crate::utils::paths::AppPaths::new(dir.path()));
        paths.ensure_dirs().unwrap();
        std::fs::write(paths.branches_dir.join("user.md"), "# User").unwrap();

        let branches = list_memory_branches(dir.path()).unwrap();
        assert_eq!(branches.len(), 1);
        assert_eq!(branches[0].path, "user.md");
    }

    #[test]
    fn resolve_memory_path_normalizes_backslash() {
        let dir = tempfile::tempdir().unwrap();
        let paths =
            MemoryRuntimePaths::from_app_paths(&crate::utils::paths::AppPaths::new(dir.path()));
        paths.ensure_dirs().unwrap();

        let resolved = resolve_memory_path(&paths, "memory\\spine.md").unwrap();
        assert!(resolved.ends_with("spine.md"));
    }

    #[test]
    fn read_evidence_world() {
        let dir = tempfile::tempdir().unwrap();
        std::fs::create_dir_all(dir.path().join("state").join("world")).unwrap();
        std::fs::write(dir.path().join("state/world/current.md"), "# Current\n").unwrap();

        let content = read_evidence(dir.path(), "world/current.md").unwrap();
        assert!(content.contains("Current"));
    }

    #[test]
    fn read_evidence_rejects_memory_paths() {
        let dir = tempfile::tempdir().unwrap();
        let result = read_evidence(dir.path(), "memory/spine.md");
        assert!(matches!(
            result,
            Err(MemoryToolError::PathNotAllowed { .. })
        ));
    }

    #[test]
    fn read_evidence_rejects_traversal() {
        let dir = tempfile::tempdir().unwrap();
        let result = read_evidence(dir.path(), "world/../../etc/passwd");
        assert!(matches!(
            result,
            Err(MemoryToolError::PathNotAllowed { .. })
        ));
    }
}
