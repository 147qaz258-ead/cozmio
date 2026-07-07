//! Lexical retrieval: case-insensitive full-text search over markdown files.
//!
//! Walks `state/world/days/*.md`, `state/world/current.md`, `state/self/sessions/*.md`,
//! canonical memory entrypoints under `memory/`, and returns matching
//! lines as `RetrievalCandidate`s. Legacy `memory/profile.md` is searched
//! only as a compatibility fallback when `memory/USER.md` is absent.

use std::path::{Path, PathBuf};

use super::types::{CandidateOrigin, RetrievalCandidate};

const MEMORY_INDEX_FILE: &str = "MEMORY.md";
const CANONICAL_MEMORY_ENTRYPOINTS: &[&str] = &[
    "identity.md",
    "working.md",
    "USER.md",
    "workflow.md",
    "project.md",
    "world.md",
];
const USER_MEMORY_FILE: &str = "USER.md";

/// Search world/ and memory/ files for query text.
///
/// Returns candidates ranked by relevance (exact match first, then partial).
/// Each candidate carries file path, line number, and a snippet of the
/// matching line. Returns an empty vec if `data_root` does not exist or
/// no matches are found.
pub fn search_lexical(
    data_root: &Path,
    query: &str,
    limit: usize,
) -> Result<Vec<RetrievalCandidate>, String> {
    if query.trim().is_empty() {
        return Ok(Vec::new());
    }

    let query_lower = query.to_lowercase();
    let terms: Vec<&str> = query_lower.split_whitespace().collect();
    if terms.is_empty() {
        return Ok(Vec::new());
    }

    let mut candidates: Vec<RetrievalCandidate> = Vec::new();

    // Collect files to search.
    let mut files: Vec<std::path::PathBuf> = Vec::new();

    // state/world/days/*.md
    let days_dir = state_world_days_dir(data_root);
    collect_md_files(&days_dir, &mut files);

    // state/world/current.md
    let current = state_world_current_path(data_root);
    if current.exists() {
        files.push(current);
    }

    // state/self/sessions/*.md
    let sessions_dir = state_self_sessions_dir(data_root);
    collect_md_files(&sessions_dir, &mut files);

    // Canonical memory entrypoints, with legacy profile fallback only
    // when USER.md has not been materialized yet.
    let memory_dir = data_root.join("memory");
    let memory_index = memory_dir.join(MEMORY_INDEX_FILE);
    if memory_index.exists() {
        files.push(memory_index);
    }
    for file in CANONICAL_MEMORY_ENTRYPOINTS {
        let path = memory_dir.join(file);
        if path.exists() {
            files.push(path);
        }
    }
    let canonical_user = memory_dir.join(USER_MEMORY_FILE);
    let legacy_profile = memory_dir.join("profile.md");
    if !canonical_user.exists() && legacy_profile.exists() {
        files.push(legacy_profile);
    }

    for file_path in &files {
        let content = match std::fs::read_to_string(file_path) {
            Ok(c) => c,
            Err(_) => continue,
        };

        let rel_path = file_path
            .strip_prefix(data_root)
            .unwrap_or(file_path)
            .to_string_lossy()
            .replace('\\', "/");

        for (line_idx, line) in content.lines().enumerate() {
            let line_lower = line.to_lowercase();
            let matched = terms.iter().all(|t| line_lower.contains(t));
            if !matched {
                continue;
            }

            let snippet = truncate_snippet(line, 200);
            let line_num = line_idx + 1; // 1-based

            candidates.push(RetrievalCandidate {
                source_path: rel_path.clone(),
                source_range: format!("L{line_num}"),
                snippet,
                origin: CandidateOrigin::Lexical,
                rank: 0, // assigned after sorting
            });
        }
    }

    // Sort: exact-case matches first, then by file path for stability.
    let query_exact = query.to_string();
    candidates.sort_by(|a, b| {
        let a_exact = a.snippet.contains(&query_exact);
        let b_exact = b.snippet.contains(&query_exact);
        b_exact
            .cmp(&a_exact)
            .then(a.source_path.cmp(&b.source_path))
    });

    candidates.truncate(limit);

    // Assign ranks.
    for (i, c) in candidates.iter_mut().enumerate() {
        c.rank = i + 1;
    }

    Ok(candidates)
}

fn state_world_days_dir(data_root: &Path) -> PathBuf {
    data_root.join("state").join("world").join("days")
}

fn state_world_current_path(data_root: &Path) -> PathBuf {
    data_root.join("state").join("world").join("current.md")
}

fn state_self_sessions_dir(data_root: &Path) -> PathBuf {
    data_root.join("state").join("self").join("sessions")
}

/// Recursively collect .md files under `dir`.
fn collect_md_files(dir: &Path, out: &mut Vec<std::path::PathBuf>) {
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
            collect_md_files(&path, out);
        } else if path.extension().map(|e| e == "md").unwrap_or(false) {
            out.push(path);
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
#[path = "retrieval_lexical_tests.rs"]
mod retrieval_lexical_tests;
