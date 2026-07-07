//! Temporal retrieval: recency-based candidate discovery.
//!
//! Lists `state/world/days/*.md` and `state/self/sessions/*.md` sorted by
//! modification time (newest first). Returns as `RetrievalCandidate`s
//! with `source_range = "recent"`.

use std::path::{Path, PathBuf};

use super::types::{CandidateOrigin, RetrievalCandidate};

/// Find candidates from recent sessions/days.
///
/// Returns recent files ranked by modification time (newest first).
/// Returns empty vec if `data_root` does not exist or has no matching files.
pub fn search_temporal(data_root: &Path, limit: usize) -> Result<Vec<RetrievalCandidate>, String> {
    let mut entries: Vec<(std::path::PathBuf, std::time::SystemTime)> = Vec::new();

    // state/world/days/*.md
    let days_dir = state_world_days_dir(data_root);
    collect_md_with_mtime(&days_dir, &mut entries);

    // state/self/sessions/*.md
    let sessions_dir = state_self_sessions_dir(data_root);
    collect_md_with_mtime(&sessions_dir, &mut entries);

    // Sort by mtime descending (newest first).
    entries.sort_by(|a, b| b.1.cmp(&a.1));

    entries.truncate(limit);

    let candidates: Vec<RetrievalCandidate> = entries
        .iter()
        .enumerate()
        .map(|(i, (path, _))| {
            let rel_path = path
                .strip_prefix(data_root)
                .unwrap_or(path)
                .to_string_lossy()
                .replace('\\', "/");

            // Read first line as snippet.
            let snippet = std::fs::read_to_string(path)
                .ok()
                .and_then(|c| c.lines().next().map(|l| truncate_snippet(l, 200)))
                .unwrap_or_default();

            RetrievalCandidate {
                source_path: rel_path,
                source_range: "recent".to_string(),
                snippet,
                origin: CandidateOrigin::Temporal,
                rank: i + 1,
            }
        })
        .collect();

    Ok(candidates)
}

fn state_world_days_dir(data_root: &Path) -> PathBuf {
    data_root.join("state").join("world").join("days")
}

fn state_self_sessions_dir(data_root: &Path) -> PathBuf {
    data_root.join("state").join("self").join("sessions")
}

/// Recursively collect .md files with their mtime.
fn collect_md_with_mtime(dir: &Path, out: &mut Vec<(std::path::PathBuf, std::time::SystemTime)>) {
    if !dir.exists() {
        return;
    }
    let entries = match std::fs::read_dir(dir) {
        Ok(e) => e,
        Err(_) => return,
    };
    for entry in entries.flatten() {
        let path = entry.path();
        if path.is_dir() {
            collect_md_with_mtime(&path, out);
        } else if path.extension().map(|e| e == "md").unwrap_or(false) {
            if let Ok(meta) = path.metadata() {
                if let Ok(mtime) = meta.modified() {
                    out.push((path, mtime));
                }
            }
        }
    }
}

/// Truncate a string to `max_chars` characters.
fn truncate_snippet(s: &str, max_chars: usize) -> String {
    if s.len() <= max_chars {
        s.to_string()
    } else {
        format!("{}...", &s[..max_chars])
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    fn setup_test_files(root: &Path) {
        let days = root.join("state").join("world").join("days");
        std::fs::create_dir_all(&days).unwrap();
        std::fs::write(days.join("2026-06-05.md"), "# June 5\nOlder day\n").unwrap();
        std::fs::write(days.join("2026-06-07.md"), "# June 7\nNewer day\n").unwrap();

        let sessions = root.join("state").join("self").join("sessions");
        std::fs::create_dir_all(&sessions).unwrap();
        std::fs::write(sessions.join("s1.md"), "Session 1 notes\n").unwrap();
    }

    #[test]
    fn search_temporal_returns_files() {
        let dir = tempfile::tempdir().unwrap();
        setup_test_files(dir.path());

        let results = search_temporal(dir.path(), 10).unwrap();
        assert_eq!(results.len(), 3); // 2 days + 1 session
    }

    #[test]
    fn search_temporal_respects_limit() {
        let dir = tempfile::tempdir().unwrap();
        setup_test_files(dir.path());

        let results = search_temporal(dir.path(), 1).unwrap();
        assert_eq!(results.len(), 1);
    }

    #[test]
    fn search_temporal_has_correct_origin() {
        let dir = tempfile::tempdir().unwrap();
        setup_test_files(dir.path());

        let results = search_temporal(dir.path(), 10).unwrap();
        for r in &results {
            assert_eq!(r.origin, CandidateOrigin::Temporal);
        }
    }

    #[test]
    fn search_temporal_has_recent_source_range() {
        let dir = tempfile::tempdir().unwrap();
        setup_test_files(dir.path());

        let results = search_temporal(dir.path(), 10).unwrap();
        for r in &results {
            assert_eq!(r.source_range, "recent");
        }
    }

    #[test]
    fn search_temporal_has_nonzero_rank() {
        let dir = tempfile::tempdir().unwrap();
        setup_test_files(dir.path());

        let results = search_temporal(dir.path(), 10).unwrap();
        for r in &results {
            assert!(r.rank > 0);
        }
    }

    #[test]
    fn search_temporal_handles_missing_root() {
        let results = search_temporal(Path::new("/nonexistent_root"), 10).unwrap();
        assert!(results.is_empty());
    }

    #[test]
    fn search_temporal_includes_snippet() {
        let dir = tempfile::tempdir().unwrap();
        setup_test_files(dir.path());

        let results = search_temporal(dir.path(), 10).unwrap();
        // At least some results should have non-empty snippets
        let has_snippet = results.iter().any(|r| !r.snippet.is_empty());
        assert!(has_snippet, "expected at least one result with a snippet");
    }

    #[test]
    fn search_temporal_rank_is_sequential() {
        let dir = tempfile::tempdir().unwrap();
        setup_test_files(dir.path());

        let results = search_temporal(dir.path(), 10).unwrap();
        for (i, r) in results.iter().enumerate() {
            assert_eq!(r.rank, i + 1);
        }
    }
}
