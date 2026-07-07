use std::path::Path;

use serde::{Deserialize, Serialize};

use super::budget::{estimate_tokens, BRANCH_HARD_REJECT_TOKENS, GOLD_CHUNK_HARD_REJECT_TOKENS};

/// Mechanical index of branches and chunks.
/// No semantic intent fields — only path, size, mtime, source refs, vector facts.
#[derive(Debug, Clone, Serialize, Deserialize)]
pub struct TreeIndex {
    pub generated_at: String,
    pub spine_path: String,
    pub branches: Vec<BranchIndexEntry>,
    pub chunks: Vec<ChunkIndexEntry>,
}

#[derive(Debug, Clone, Serialize, Deserialize)]
pub struct BranchIndexEntry {
    pub path: String,
    pub kind: String,
    pub byte_size: u64,
    pub estimated_tokens: u32,
    pub mtime: String,
    pub source_ref_count: usize,
    pub packet_count: usize,
    pub chunk_count: usize,
    pub embedding_model: Option<String>,
    pub embedding_dim: Option<usize>,
    pub near_cap: bool,
}

#[derive(Debug, Clone, Serialize, Deserialize)]
pub struct ChunkIndexEntry {
    pub id: String,
    pub path: String,
    pub kind: String,
    pub byte_size: u64,
    pub mtime: String,
    pub estimated_tokens: u32,
    pub source_ref_count: usize,
    pub packet_count: usize,
    pub embedding_model: Option<String>,
    pub embedding_dim: Option<usize>,
    pub near_cap: bool,
}

/// Determine branch kind from its relative path.
fn classify_branch_kind(rel_path: &str) -> String {
    if rel_path.starts_with("source/") {
        "source_branch".to_string()
    } else if rel_path.starts_with("topic/") {
        "topic_branch".to_string()
    } else if rel_path.starts_with("daily/") {
        "daily_branch".to_string()
    } else {
        "branch".to_string()
    }
}

/// Check if estimated tokens are near the hard cap (>= 80%).
fn is_near_cap(estimated_tokens: u32, hard_cap: u32) -> bool {
    estimated_tokens >= (hard_cap * 80 / 100)
}

/// Count packet references in content.
fn count_packet_refs(content: &str) -> usize {
    content.matches("<!-- packet_id:").count()
}

/// Count chunk references in content.
fn count_chunk_refs(content: &str) -> usize {
    content.matches("<!-- chunk_ref:").count()
}

/// Build a tree index from the current state of branches and chunks on disk.
pub fn build_tree_index(data_dir: &Path, generated_at: &str) -> Result<TreeIndex, String> {
    let paths = super::paths::MemoryRuntimePaths::from_app_paths(
        &crate::utils::paths::AppPaths::new(data_dir),
    );

    // Try to load vector index for embedding info
    let vector_conn = if paths.vector_index_path.exists() {
        rusqlite::Connection::open_with_flags(
            &paths.vector_index_path,
            rusqlite::OpenFlags::SQLITE_OPEN_READ_ONLY,
        )
        .ok()
    } else {
        None
    };

    let mut branches = Vec::new();
    if paths.branches_dir.exists() {
        let branch_files = paths.list_branch_files()?;
        for branch_path in branch_files {
            let rel = branch_path
                .strip_prefix(&paths.branches_dir)
                .unwrap_or(&branch_path)
                .to_string_lossy()
                .to_string();
            let meta = std::fs::metadata(&branch_path)
                .map_err(|e| format!("branch metadata failed: {e}"))?;
            let content = std::fs::read_to_string(&branch_path).unwrap_or_default();
            let mtime = meta
                .modified()
                .ok()
                .and_then(|t| {
                    let dt: chrono::DateTime<chrono::Utc> = t.into();
                    Some(dt.to_rfc3339())
                })
                .unwrap_or_default();

            let tokens = estimate_tokens(&content);
            let kind = classify_branch_kind(&rel);

            // Query vector info if available
            let (embedding_model, embedding_dim) = if let Some(ref conn) = vector_conn {
                query_vector_info(conn, &rel).unwrap_or((None, None))
            } else {
                (None, None)
            };

            branches.push(BranchIndexEntry {
                path: rel,
                kind,
                byte_size: meta.len(),
                estimated_tokens: tokens,
                mtime,
                source_ref_count: count_source_refs(&content),
                packet_count: count_packet_refs(&content),
                chunk_count: count_chunk_refs(&content),
                embedding_model,
                embedding_dim,
                near_cap: is_near_cap(tokens, BRANCH_HARD_REJECT_TOKENS),
            });
        }
    }

    let mut chunks = Vec::new();
    if paths.chunks_dir.exists() {
        let chunk_files = paths.list_chunk_files()?;
        for chunk_path in chunk_files {
            let id = chunk_path
                .file_stem()
                .unwrap_or_default()
                .to_string_lossy()
                .to_string();
            let meta = std::fs::metadata(&chunk_path)
                .map_err(|e| format!("chunk metadata failed: {e}"))?;
            let content = std::fs::read_to_string(&chunk_path).unwrap_or_default();
            let mtime = meta
                .modified()
                .ok()
                .and_then(|t| {
                    let dt: chrono::DateTime<chrono::Utc> = t.into();
                    Some(dt.to_rfc3339())
                })
                .unwrap_or_default();

            let tokens = estimate_tokens(&content);
            let rel_path = chunk_path
                .strip_prefix(&paths.chunks_dir)
                .unwrap_or(&chunk_path)
                .to_string_lossy()
                .to_string();

            // Query vector info if available
            let (embedding_model, embedding_dim) = if let Some(ref conn) = vector_conn {
                query_vector_info(conn, &id).unwrap_or((None, None))
            } else {
                (None, None)
            };

            chunks.push(ChunkIndexEntry {
                id,
                path: rel_path,
                kind: "chunk".to_string(),
                byte_size: meta.len(),
                mtime,
                estimated_tokens: tokens,
                source_ref_count: count_source_refs(&content),
                packet_count: count_packet_refs(&content),
                embedding_model,
                embedding_dim,
                near_cap: is_near_cap(tokens, GOLD_CHUNK_HARD_REJECT_TOKENS),
            });
        }
    }

    Ok(TreeIndex {
        generated_at: generated_at.to_string(),
        spine_path: "memory/spine.md".to_string(),
        branches,
        chunks,
    })
}

/// Query vector embedding info for a given path.
fn query_vector_info(
    conn: &rusqlite::Connection,
    path: &str,
) -> Result<(Option<String>, Option<usize>), String> {
    let mut stmt = conn
        .prepare(
            "SELECT embedding_model, embedding_dim FROM memory_vectors WHERE path = ?1 LIMIT 1",
        )
        .map_err(|e| format!("prepare query failed: {e}"))?;

    let result = stmt
        .query_row(rusqlite::params![path], |row| {
            Ok((row.get::<_, String>(0)?, row.get::<_, i64>(1)? as usize))
        })
        .ok()
        .map(|(model, dim)| (Some(model), Some(dim)));

    Ok(result.unwrap_or((None, None)))
}

/// Write the tree index atomically.
pub fn write_tree_index(data_dir: &Path, index: &TreeIndex) -> Result<(), String> {
    let paths = super::paths::MemoryRuntimePaths::from_app_paths(
        &crate::utils::paths::AppPaths::new(data_dir),
    );
    let json = serde_json::to_string_pretty(index)
        .map_err(|e| format!("serialize tree index failed: {e}"))?;
    let tmp_path = paths.tree_index_path.with_extension("json.tmp");
    std::fs::write(&tmp_path, &json).map_err(|e| format!("write tree index tmp failed: {e}"))?;
    std::fs::rename(&tmp_path, &paths.tree_index_path)
        .map_err(|e| format!("rename tree index failed: {e}"))?;
    Ok(())
}

/// Read the tree index from disk.
pub fn read_tree_index(data_dir: &Path) -> Option<TreeIndex> {
    let paths = super::paths::MemoryRuntimePaths::from_app_paths(
        &crate::utils::paths::AppPaths::new(data_dir),
    );
    let data = std::fs::read_to_string(&paths.tree_index_path).ok()?;
    serde_json::from_str(&data).ok()
}

/// Build a human-readable summary of the branch index for spine injection.
pub fn branch_index_summary(index: &TreeIndex) -> String {
    if index.branches.is_empty() {
        return "(no branches yet)".to_string();
    }
    let mut lines = Vec::new();
    for b in &index.branches {
        lines.push(format!(
            "- {} ({}, ~{} tokens, {} refs)",
            b.path, b.kind, b.estimated_tokens, b.source_ref_count
        ));
    }
    lines.join("\n")
}

/// Count `[frame_id:...]` or `[segment_id:...]` source refs in content.
fn count_source_refs(content: &str) -> usize {
    content.matches("[frame_id:").count() + content.matches("[segment_id:").count()
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn build_tree_index_empty_dirs() {
        let dir = tempfile::tempdir().unwrap();
        let paths = super::super::paths::MemoryRuntimePaths::from_app_paths(
            &crate::utils::paths::AppPaths::new(dir.path()),
        );
        paths.ensure_dirs().unwrap();

        let index = build_tree_index(dir.path(), "2026-06-01T00:00:00Z").unwrap();
        assert!(index.branches.is_empty());
        assert!(index.chunks.is_empty());
    }

    #[test]
    fn build_tree_index_with_branches_and_chunks() {
        let dir = tempfile::tempdir().unwrap();
        let paths = super::super::paths::MemoryRuntimePaths::from_app_paths(
            &crate::utils::paths::AppPaths::new(dir.path()),
        );
        paths.ensure_dirs().unwrap();

        // Create a source branch
        std::fs::create_dir_all(paths.source_branches_dir.join("")).unwrap();
        std::fs::write(
            paths.source_branches_dir.join("world-session.md"),
            "# Session\nSome content with [frame_id:ABC12345]\n",
        )
        .unwrap();

        // Create a chunk
        std::fs::write(
            paths.chunks_dir.join("chunk-001.md"),
            "# Chunk\nContent [segment_id:XYZ98765]\n",
        )
        .unwrap();

        let index = build_tree_index(dir.path(), "2026-06-01T00:00:00Z").unwrap();
        assert_eq!(index.branches.len(), 1);
        assert_eq!(index.chunks.len(), 1);
        assert_eq!(index.branches[0].source_ref_count, 1);
        assert_eq!(index.branches[0].kind, "source_branch");
        assert_eq!(index.chunks[0].source_ref_count, 1);
        assert_eq!(index.chunks[0].kind, "chunk");
    }

    #[test]
    fn write_and_read_tree_index_roundtrip() {
        let dir = tempfile::tempdir().unwrap();
        let paths = super::super::paths::MemoryRuntimePaths::from_app_paths(
            &crate::utils::paths::AppPaths::new(dir.path()),
        );
        paths.ensure_dirs().unwrap();

        let index = TreeIndex {
            generated_at: "2026-06-01T00:00:00Z".to_string(),
            spine_path: "memory/spine.md".to_string(),
            branches: vec![],
            chunks: vec![],
        };
        write_tree_index(dir.path(), &index).unwrap();
        let loaded = read_tree_index(dir.path()).unwrap();
        assert_eq!(loaded.generated_at, "2026-06-01T00:00:00Z");
    }

    #[test]
    fn branch_index_summary_empty() {
        let index = TreeIndex {
            generated_at: "".to_string(),
            spine_path: "".to_string(),
            branches: vec![],
            chunks: vec![],
        };
        assert_eq!(branch_index_summary(&index), "(no branches yet)");
    }

    #[test]
    fn branch_index_summary_shows_entries() {
        let index = TreeIndex {
            generated_at: "".to_string(),
            spine_path: "".to_string(),
            branches: vec![BranchIndexEntry {
                path: "projects/cozmio.md".to_string(),
                kind: "source_branch".to_string(),
                byte_size: 1200,
                estimated_tokens: 343,
                mtime: "".to_string(),
                source_ref_count: 3,
                packet_count: 0,
                chunk_count: 0,
                embedding_model: None,
                embedding_dim: None,
                near_cap: false,
            }],
            chunks: vec![],
        };
        let summary = branch_index_summary(&index);
        assert!(summary.contains("projects/cozmio.md"));
        assert!(summary.contains("3 refs"));
    }

    #[test]
    fn count_source_refs_mixed() {
        let content = "text [frame_id:ABC12345] more [segment_id:XYZ98765] end";
        assert_eq!(count_source_refs(content), 2);
    }

    #[test]
    fn classify_branch_kind_source() {
        assert_eq!(
            classify_branch_kind("source/world-session.md"),
            "source_branch"
        );
    }

    #[test]
    fn classify_branch_kind_topic() {
        assert_eq!(
            classify_branch_kind("topic/rust-programming.md"),
            "topic_branch"
        );
    }

    #[test]
    fn classify_branch_kind_daily() {
        assert_eq!(classify_branch_kind("daily/2026-06-01.md"), "daily_branch");
    }

    #[test]
    fn is_near_cap_above_80_percent() {
        assert!(is_near_cap(2200, BRANCH_HARD_REJECT_TOKENS));
        assert!(!is_near_cap(1000, BRANCH_HARD_REJECT_TOKENS));
    }

    #[test]
    fn count_packet_refs_works() {
        let content = "<!-- packet_id:abc -->\ntext\n<!-- packet_id:def -->\n";
        assert_eq!(count_packet_refs(content), 2);
    }

    #[test]
    fn count_chunk_refs_works() {
        let content = "<!-- chunk_ref:abc -->\ntext\n";
        assert_eq!(count_chunk_refs(content), 1);
    }
}
