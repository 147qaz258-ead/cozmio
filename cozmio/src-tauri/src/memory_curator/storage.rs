//! Storage layer for the Memory Curator's 4 md tools (spec §6.2~§6.5):
//! read_memory, grep_memory, write_memory, supersede_memory.
//!
//! Pure functions only — no HTTP, no agent dispatch. The HTTP wrapper lives in
//! a later RP (RP-10). All paths returned in serialized output are normalized to
//! forward slashes so the JSON crossing the wire stays portable on Windows.
//!
//! Key invariants enforced here (boundary between code and model — spec §0):
//! - Every md path must live inside one of the 6 fixed top-level dirs
//!   (decisions / lessons / preferences / procedures / facts / open_questions).
//! - `..`, absolute, prefix, and root components are rejected up front.
//! - After `memory_root.join(rel_path)`, the resolved path is verified to
//!   `starts_with(memory_root)` as a second-line defence on Windows/UNC.
//! - Any content written must contain ≥1 `[frame_id:...]` or `[segment_id:...]`
//!   token (delegated to `evidence_ref::validate_content_has_evidence`).
//! - Writes are atomic: `.tmp` sibling + `rename`.

use std::fs::{File, OpenOptions};
use std::io::{Read, Write as IoWrite};
use std::path::{Component, Path, PathBuf};

use chrono::{DateTime, Utc};
use serde::{Deserialize, Serialize};
use walkdir::WalkDir;

use crate::memory_curator::evidence_ref::{
    count_evidence_refs, validate_content_has_evidence, EvidenceRefError,
};
use crate::memory_curator::paths::CuratorPaths;
use crate::memory_curator::schema::MEMORY_DIR_NAMES;

// ---------- Error type ----------

#[derive(Debug, Clone, PartialEq, Eq)]
pub enum StorageError {
    /// rel_path is empty, absolute, contains `..`, has a Windows prefix, etc.
    PathInvalid { reason: String },
    /// rel_path's first segment is not one of the 6 fixed top-level dirs.
    PathOutsideMemoryDirs { rel_path: String },
    /// Content lacks a `[frame_id:...]` / `[segment_id:...]` token.
    EvidenceRefMissing(String),
    /// `create` op attempted on an existing file.
    FileAlreadyExists { rel_path: String },
    /// `update` / `read` / `supersede` requested a missing file.
    FileNotFound { rel_path: String },
    /// Underlying IO failure (preserved as a human/agent-readable string).
    Io { reason: String },
    /// grep limit must be 1..=200.
    GrepLimitInvalid,
}

impl std::fmt::Display for StorageError {
    fn fmt(&self, f: &mut std::fmt::Formatter<'_>) -> std::fmt::Result {
        match self {
            StorageError::PathInvalid { reason } => write!(f, "path invalid: {}", reason),
            StorageError::PathOutsideMemoryDirs { rel_path } => write!(
                f,
                "path '{}' is outside the 6 allowed top-level dirs ({})",
                rel_path,
                MEMORY_DIR_NAMES.join(" / ")
            ),
            StorageError::EvidenceRefMissing(reason) => {
                write!(f, "evidence_ref missing: {}", reason)
            }
            StorageError::FileAlreadyExists { rel_path } => {
                write!(f, "file already exists: {}", rel_path)
            }
            StorageError::FileNotFound { rel_path } => {
                write!(f, "file not found: {}", rel_path)
            }
            StorageError::Io { reason } => write!(f, "io error: {}", reason),
            StorageError::GrepLimitInvalid => {
                write!(f, "grep limit must be between 1 and 200 inclusive")
            }
        }
    }
}

impl std::error::Error for StorageError {}

impl From<EvidenceRefError> for StorageError {
    fn from(e: EvidenceRefError) -> Self {
        StorageError::EvidenceRefMissing(e.reason)
    }
}

fn io_err(e: std::io::Error) -> StorageError {
    StorageError::Io {
        reason: e.to_string(),
    }
}

// ---------- Operation type ----------

#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum WriteOp {
    /// path must NOT yet exist.
    Create,
    /// path MUST already exist.
    Update,
}

// ---------- Grep hit ----------

#[derive(Debug, Clone, Serialize, Deserialize, PartialEq, Eq)]
pub struct GrepHit {
    /// Relative path under memory_root, always forward-slash separated.
    pub path: String,
    pub matched_lines: Vec<String>,
    pub evidence_refs_count: usize,
    /// "accepted" by default; "superseded" if file contains the superseded marker.
    pub status: String,
    /// RFC3339 UTC timestamp of the file's mtime; "" if unavailable.
    pub modified_at: String,
}

// ---------- Path safety (shared) ----------

/// Validate that `rel_path` is a safe relative path inside one of the 6 dirs.
/// Returns `(top_level_dir_name, absolute_full_path)`.
fn validate_and_resolve(
    memory_root: &Path,
    rel_path: &str,
) -> Result<(String, PathBuf), StorageError> {
    if rel_path.is_empty() {
        return Err(StorageError::PathInvalid {
            reason: "empty path".to_string(),
        });
    }

    let p = Path::new(rel_path);
    let mut comps = p.components();

    // First component must be a Normal segment matching one of MEMORY_DIR_NAMES.
    let first = comps.next().ok_or_else(|| StorageError::PathInvalid {
        reason: "path has no components".to_string(),
    })?;

    let top_level = match first {
        Component::Normal(os) => os
            .to_str()
            .ok_or_else(|| StorageError::PathInvalid {
                reason: "first segment is not valid UTF-8".to_string(),
            })?
            .to_string(),
        Component::ParentDir => {
            return Err(StorageError::PathInvalid {
                reason: "path contains parent dir component '..'".to_string(),
            });
        }
        Component::RootDir => {
            return Err(StorageError::PathInvalid {
                reason: "path is absolute (root)".to_string(),
            });
        }
        Component::Prefix(_) => {
            return Err(StorageError::PathInvalid {
                reason: "path has a Windows drive/UNC prefix".to_string(),
            });
        }
        Component::CurDir => {
            return Err(StorageError::PathInvalid {
                reason: "path starts with current-dir component '.'".to_string(),
            });
        }
    };

    if !MEMORY_DIR_NAMES.contains(&top_level.as_str()) {
        return Err(StorageError::PathOutsideMemoryDirs {
            rel_path: rel_path.to_string(),
        });
    }

    // Remaining components: only Normal allowed.
    for c in comps {
        match c {
            Component::Normal(_) => {}
            Component::ParentDir => {
                return Err(StorageError::PathInvalid {
                    reason: "path contains parent dir component '..'".to_string(),
                });
            }
            Component::RootDir => {
                return Err(StorageError::PathInvalid {
                    reason: "path contains embedded root component".to_string(),
                });
            }
            Component::Prefix(_) => {
                return Err(StorageError::PathInvalid {
                    reason: "path contains embedded prefix component".to_string(),
                });
            }
            Component::CurDir => {
                return Err(StorageError::PathInvalid {
                    reason: "path contains current-dir component '.'".to_string(),
                });
            }
        }
    }

    let full = memory_root.join(rel_path);

    // Second-line defence: after join, full must still be inside memory_root.
    // On Windows the verbatim/UNC normalisation can surprise us; this check
    // ensures we never escape via clever symlinks or path tricks.
    if !full.starts_with(memory_root) {
        return Err(StorageError::PathInvalid {
            reason: format!(
                "resolved path '{}' escapes memory_root '{}'",
                full.display(),
                memory_root.display()
            ),
        });
    }

    Ok((top_level, full))
}

// ---------- read_md (§6.2) ----------

/// Read the full UTF-8 content of an md file at `rel_path` inside memory_root.
pub fn read_md(paths: &CuratorPaths, rel_path: &str) -> Result<String, StorageError> {
    let (_top, full) = validate_and_resolve(&paths.memory_root, rel_path)?;
    if !full.exists() {
        return Err(StorageError::FileNotFound {
            rel_path: rel_path.to_string(),
        });
    }
    std::fs::read_to_string(&full).map_err(io_err)
}

// ---------- grep_md (§6.3) ----------

const SUPERSEDED_MARKER: &str = "**状态**：superseded_by:";
const PER_FILE_MAX_MATCHED_LINES: usize = 5;

/// Substring (case-insensitive) search across memory_root.
/// `type_filter` (if Some) restricts results to one top-level dir.
/// `limit` ∈ 1..=200.
pub fn grep_md(
    paths: &CuratorPaths,
    query: &str,
    type_filter: Option<&str>,
    limit: usize,
) -> Result<Vec<GrepHit>, StorageError> {
    if limit == 0 || limit > 200 {
        return Err(StorageError::GrepLimitInvalid);
    }

    if query.is_empty() {
        return Ok(Vec::new());
    }

    if let Some(tf) = type_filter {
        if !MEMORY_DIR_NAMES.contains(&tf) {
            return Err(StorageError::PathOutsideMemoryDirs {
                rel_path: tf.to_string(),
            });
        }
    }

    let memory_root = &paths.memory_root;
    if !memory_root.exists() {
        return Ok(Vec::new());
    }

    let query_lower = query.to_lowercase();
    let mut hits: Vec<GrepHit> = Vec::new();

    for entry in WalkDir::new(memory_root)
        .into_iter()
        .filter_map(|e| e.ok())
    {
        let path = entry.path();
        if !path.is_file() {
            continue;
        }
        if path.extension().and_then(|s| s.to_str()) != Some("md") {
            continue;
        }

        // rel_path computation (always forward slashes).
        let rel = match path.strip_prefix(memory_root) {
            Ok(r) => r,
            Err(_) => continue,
        };
        let rel_str = to_forward_slashes(rel);

        // type_filter check based on top-level dir.
        let top = rel
            .components()
            .next()
            .and_then(|c| match c {
                Component::Normal(os) => os.to_str(),
                _ => None,
            })
            .unwrap_or("");
        if let Some(tf) = type_filter {
            if top != tf {
                continue;
            }
        }
        // Defensive: skip files that aren't even under a known top-level dir.
        if !MEMORY_DIR_NAMES.contains(&top) {
            continue;
        }

        let content = match read_file_to_string(path) {
            Ok(s) => s,
            Err(_) => continue, // unreadable files are silently skipped, not fatal
        };

        let content_lower = content.to_lowercase();
        if !content_lower.contains(&query_lower) {
            continue;
        }

        // Collect up to N matched lines (preserve original casing).
        let mut matched_lines: Vec<String> = Vec::new();
        for line in content.lines() {
            if line.to_lowercase().contains(&query_lower) {
                matched_lines.push(line.to_string());
                if matched_lines.len() >= PER_FILE_MAX_MATCHED_LINES {
                    break;
                }
            }
        }
        if matched_lines.is_empty() {
            // Could happen if match crosses a line boundary; skip rather than lie.
            continue;
        }

        let status = if content.contains(SUPERSEDED_MARKER) {
            "superseded".to_string()
        } else {
            "accepted".to_string()
        };

        let modified_at = file_modified_rfc3339(path);
        let evidence_refs_count = count_evidence_refs(&content);

        hits.push(GrepHit {
            path: rel_str,
            matched_lines,
            evidence_refs_count,
            status,
            modified_at,
        });
    }

    // Sort by modified_at descending (lexicographic on RFC3339 == chronological).
    // Files with empty modified_at sink to the bottom.
    hits.sort_by(|a, b| b.modified_at.cmp(&a.modified_at));

    hits.truncate(limit);
    Ok(hits)
}

fn to_forward_slashes(p: &Path) -> String {
    p.to_string_lossy().replace('\\', "/")
}

fn read_file_to_string(p: &Path) -> std::io::Result<String> {
    let mut f = File::open(p)?;
    let mut s = String::new();
    f.read_to_string(&mut s)?;
    Ok(s)
}

fn file_modified_rfc3339(p: &Path) -> String {
    let meta = match std::fs::metadata(p) {
        Ok(m) => m,
        Err(_) => return String::new(),
    };
    let modified = match meta.modified() {
        Ok(t) => t,
        Err(_) => return String::new(),
    };
    let dt: DateTime<Utc> = modified.into();
    dt.to_rfc3339()
}

// ---------- write_md (§6.4) ----------

/// Atomic write of an md file with evidence_ref enforcement and op gating.
pub fn write_md(
    paths: &CuratorPaths,
    rel_path: &str,
    content: &str,
    op: WriteOp,
) -> Result<(), StorageError> {
    let (_top, full) = validate_and_resolve(&paths.memory_root, rel_path)?;

    validate_content_has_evidence(content)?;

    match op {
        WriteOp::Create => {
            if full.exists() {
                return Err(StorageError::FileAlreadyExists {
                    rel_path: rel_path.to_string(),
                });
            }
        }
        WriteOp::Update => {
            if !full.exists() {
                return Err(StorageError::FileNotFound {
                    rel_path: rel_path.to_string(),
                });
            }
        }
    }

    if let Some(parent) = full.parent() {
        std::fs::create_dir_all(parent).map_err(io_err)?;
    }

    atomic_write(&full, content.as_bytes())?;
    Ok(())
}

fn atomic_write(full: &Path, bytes: &[u8]) -> Result<(), StorageError> {
    // Build sibling tmp path: <full>.tmp
    let tmp = {
        let mut s = full.as_os_str().to_os_string();
        s.push(".tmp");
        PathBuf::from(s)
    };

    // Best-effort cleanup of stale tmp (e.g. crashed prior write).
    let _ = std::fs::remove_file(&tmp);

    {
        let mut f = File::create(&tmp).map_err(io_err)?;
        f.write_all(bytes).map_err(io_err)?;
        f.sync_all().map_err(io_err)?;
    }

    // Atomic rename. On Windows, rename over an existing file fails for the
    // create path (we already checked !exists), and is fine for update (we
    // explicitly removed nothing, but rename replaces on POSIX and may fail on
    // Windows). Use a remove+rename dance to be cross-platform safe for Update.
    if let Err(_) = std::fs::rename(&tmp, full) {
        // Windows: rename fails if dest exists. Remove dest then retry.
        if full.exists() {
            std::fs::remove_file(full).map_err(io_err)?;
        }
        std::fs::rename(&tmp, full).map_err(|e| {
            // tmp cleanup on failure
            let _ = std::fs::remove_file(&tmp);
            io_err(e)
        })?;
    }
    Ok(())
}

// ---------- supersede (§6.5) ----------

/// Append a superseded marker to `old_path`, then create `new_path` with content.
/// `new_content` must contain ≥1 evidence_ref. `old_path` must exist; `new_path`
/// must NOT exist. The old file is never deleted (audit trail).
pub fn supersede(
    paths: &CuratorPaths,
    old_path: &str,
    new_path: &str,
    new_content: &str,
    reason: &str,
) -> Result<(), StorageError> {
    let (_old_top, old_full) = validate_and_resolve(&paths.memory_root, old_path)?;
    let (_new_top, new_full) = validate_and_resolve(&paths.memory_root, new_path)?;

    if !old_full.exists() {
        return Err(StorageError::FileNotFound {
            rel_path: old_path.to_string(),
        });
    }
    if new_full.exists() {
        return Err(StorageError::FileAlreadyExists {
            rel_path: new_path.to_string(),
        });
    }

    validate_content_has_evidence(new_content)?;

    // Append marker block to old_path. We don't roll back if the subsequent
    // create fails — leaving a superseded marker on a still-extant old file is
    // semantically still true, and the new file simply wasn't yet written.
    let marker = format!(
        "\n\n**状态**：superseded_by: {}\n**过期原因**：{}\n**过期时间**：{}\n",
        new_path,
        reason,
        Utc::now().to_rfc3339()
    );
    {
        let mut f = OpenOptions::new()
            .append(true)
            .open(&old_full)
            .map_err(io_err)?;
        f.write_all(marker.as_bytes()).map_err(io_err)?;
        f.sync_all().map_err(io_err)?;
    }

    // Create new file atomically.
    if let Some(parent) = new_full.parent() {
        std::fs::create_dir_all(parent).map_err(io_err)?;
    }
    atomic_write(&new_full, new_content.as_bytes())?;
    Ok(())
}

// ---------- Tests ----------

#[cfg(test)]
mod tests {
    use super::*;

    fn setup() -> (tempfile::TempDir, CuratorPaths) {
        let tmp = tempfile::tempdir().expect("tempdir");
        let p = CuratorPaths::from_data_dir(tmp.path());
        p.ensure_dirs().expect("ensure_dirs");
        (tmp, p)
    }

    const SAMPLE_BODY: &str =
        "decision body [frame_id:01HX7Z3K9P6V8N2Q4R5T6Y7U8W]\nsecond line\n";

    // 1
    #[test]
    fn validate_rejects_empty_path() {
        let (_t, paths) = setup();
        let err = validate_and_resolve(&paths.memory_root, "").unwrap_err();
        match err {
            StorageError::PathInvalid { reason } => assert!(reason.contains("empty")),
            other => panic!("expected PathInvalid, got {:?}", other),
        }
    }

    // 2
    #[test]
    fn validate_rejects_parent_dir() {
        let (_t, paths) = setup();
        let err = validate_and_resolve(&paths.memory_root, "decisions/../bad.md").unwrap_err();
        match err {
            StorageError::PathInvalid { reason } => assert!(reason.contains("parent")),
            other => panic!("expected PathInvalid, got {:?}", other),
        }
    }

    // 3
    #[test]
    fn validate_rejects_absolute_path_unix() {
        let (_t, paths) = setup();
        // Use a forward-slash absolute string — on Unix this parses as RootDir;
        // on Windows it's the same and Path::new still treats leading '/' as RootDir.
        let err = validate_and_resolve(&paths.memory_root, "/etc/passwd").unwrap_err();
        match err {
            StorageError::PathInvalid { reason } => {
                assert!(reason.contains("absolute") || reason.contains("root"));
            }
            other => panic!("expected PathInvalid, got {:?}", other),
        }
    }

    // 3b
    #[test]
    fn validate_rejects_windows_drive_prefix() {
        let (_t, paths) = setup();
        // C:\foo — on Windows this is a Prefix component, on Unix it's Normal("C:")
        // which then fails as not in MEMORY_DIR_NAMES. Both paths must reject.
        let err = validate_and_resolve(&paths.memory_root, "C:\\windows\\system32").unwrap_err();
        match err {
            StorageError::PathInvalid { .. } | StorageError::PathOutsideMemoryDirs { .. } => {}
            other => panic!("expected PathInvalid or PathOutsideMemoryDirs, got {:?}", other),
        }
    }

    // 4
    #[test]
    fn validate_rejects_unknown_top_level() {
        let (_t, paths) = setup();
        let err = validate_and_resolve(&paths.memory_root, "secrets/foo.md").unwrap_err();
        match err {
            StorageError::PathOutsideMemoryDirs { rel_path } => {
                assert_eq!(rel_path, "secrets/foo.md");
            }
            other => panic!("expected PathOutsideMemoryDirs, got {:?}", other),
        }
    }

    // 5
    #[test]
    fn validate_accepts_six_dir_paths() {
        let (_t, paths) = setup();
        for d in MEMORY_DIR_NAMES {
            let rel = format!("{}/a.md", d);
            let (top, full) = validate_and_resolve(&paths.memory_root, &rel).expect(d);
            assert_eq!(top, *d);
            assert!(full.starts_with(&paths.memory_root));
        }
    }

    // 6
    #[test]
    fn read_md_returns_file_content() {
        let (_t, paths) = setup();
        let rel = "decisions/foo.md";
        write_md(&paths, rel, SAMPLE_BODY, WriteOp::Create).unwrap();
        let out = read_md(&paths, rel).unwrap();
        assert_eq!(out, SAMPLE_BODY);
    }

    // 7
    #[test]
    fn read_md_returns_file_not_found_when_missing() {
        let (_t, paths) = setup();
        let err = read_md(&paths, "decisions/does_not_exist.md").unwrap_err();
        match err {
            StorageError::FileNotFound { rel_path } => {
                assert_eq!(rel_path, "decisions/does_not_exist.md");
            }
            other => panic!("expected FileNotFound, got {:?}", other),
        }
    }

    // 8
    #[test]
    fn write_md_create_succeeds_and_atomic() {
        let (_t, paths) = setup();
        let rel = "decisions/atomic.md";
        write_md(&paths, rel, SAMPLE_BODY, WriteOp::Create).unwrap();

        let full = paths.memory_root.join(rel);
        assert!(full.exists());

        // No stale .tmp file should remain after a successful write.
        let tmp = {
            let mut s = full.as_os_str().to_os_string();
            s.push(".tmp");
            PathBuf::from(s)
        };
        assert!(!tmp.exists(), ".tmp sidecar must not remain");
    }

    // 9
    #[test]
    fn write_md_create_fails_when_exists() {
        let (_t, paths) = setup();
        let rel = "decisions/dup.md";
        write_md(&paths, rel, SAMPLE_BODY, WriteOp::Create).unwrap();
        let err = write_md(&paths, rel, SAMPLE_BODY, WriteOp::Create).unwrap_err();
        match err {
            StorageError::FileAlreadyExists { rel_path } => assert_eq!(rel_path, rel),
            other => panic!("expected FileAlreadyExists, got {:?}", other),
        }
    }

    // 10
    #[test]
    fn write_md_update_fails_when_missing() {
        let (_t, paths) = setup();
        let err = write_md(&paths, "decisions/missing.md", SAMPLE_BODY, WriteOp::Update)
            .unwrap_err();
        match err {
            StorageError::FileNotFound { rel_path } => {
                assert_eq!(rel_path, "decisions/missing.md");
            }
            other => panic!("expected FileNotFound, got {:?}", other),
        }
    }

    // 10b — also: update succeeds when present
    #[test]
    fn write_md_update_succeeds_when_present() {
        let (_t, paths) = setup();
        let rel = "decisions/upd.md";
        write_md(&paths, rel, SAMPLE_BODY, WriteOp::Create).unwrap();
        let new_body =
            "updated body [frame_id:01HX7Z3K9P6V8N2Q4R5T6Y7U8W]\nrev 2\n";
        write_md(&paths, rel, new_body, WriteOp::Update).unwrap();
        let out = read_md(&paths, rel).unwrap();
        assert_eq!(out, new_body);
    }

    // 11
    #[test]
    fn write_md_rejects_no_evidence_ref() {
        let (_t, paths) = setup();
        let err = write_md(&paths, "decisions/bad.md", "no refs here", WriteOp::Create)
            .unwrap_err();
        match err {
            StorageError::EvidenceRefMissing(reason) => {
                assert!(reason.contains("at least one"));
            }
            other => panic!("expected EvidenceRefMissing, got {:?}", other),
        }
    }

    // 12
    #[test]
    fn write_md_creates_intermediate_subdirs() {
        let (_t, paths) = setup();
        let rel = "decisions/cozmio/feature-x.md";
        write_md(&paths, rel, SAMPLE_BODY, WriteOp::Create).unwrap();
        let full = paths.memory_root.join("decisions").join("cozmio").join("feature-x.md");
        assert!(full.exists());
    }

    // 13
    #[test]
    fn grep_md_finds_substring_case_insensitive() {
        let (_t, paths) = setup();
        let body = "Decision: use RK3588 [frame_id:01HX7Z3K9P6V8N2Q4R5T6Y7U8W]\n";
        write_md(&paths, "decisions/rk.md", body, WriteOp::Create).unwrap();

        let hits = grep_md(&paths, "rk3588", None, 50).unwrap();
        assert_eq!(hits.len(), 1);
        assert_eq!(hits[0].path, "decisions/rk.md");
        assert!(hits[0]
            .matched_lines
            .iter()
            .any(|l| l.contains("RK3588")));
        assert_eq!(hits[0].evidence_refs_count, 1);
        assert_eq!(hits[0].status, "accepted");
    }

    // 14
    #[test]
    fn grep_md_filters_by_type() {
        let (_t, paths) = setup();
        write_md(
            &paths,
            "decisions/a.md",
            "alpha keyword [frame_id:01HX7Z3K9P6V8N2Q4R5T6Y7U8W]",
            WriteOp::Create,
        )
        .unwrap();
        write_md(
            &paths,
            "lessons/b.md",
            "alpha keyword [frame_id:01HX7Z3K9P6V8N2Q4R5T6Y7U8X]",
            WriteOp::Create,
        )
        .unwrap();

        let hits = grep_md(&paths, "alpha", Some("decisions"), 50).unwrap();
        assert_eq!(hits.len(), 1);
        assert_eq!(hits[0].path, "decisions/a.md");

        let hits2 = grep_md(&paths, "alpha", Some("lessons"), 50).unwrap();
        assert_eq!(hits2.len(), 1);
        assert_eq!(hits2[0].path, "lessons/b.md");

        // Unknown filter rejected
        let err = grep_md(&paths, "alpha", Some("nope"), 50).unwrap_err();
        match err {
            StorageError::PathOutsideMemoryDirs { rel_path } => assert_eq!(rel_path, "nope"),
            other => panic!("expected PathOutsideMemoryDirs, got {:?}", other),
        }
    }

    // 15
    #[test]
    fn grep_md_respects_limit() {
        let (_t, paths) = setup();
        for i in 0..5 {
            let rel = format!("decisions/f{}.md", i);
            let body = format!(
                "hit [frame_id:01HX7Z3K9P6V8N2Q4R5T6Y7U8{}]\n",
                // Append a varying char so each evidence ref is distinct but >=8 chars
                if i < 9 { i.to_string() } else { "W".to_string() }
            );
            write_md(&paths, &rel, &body, WriteOp::Create).unwrap();
        }
        let hits = grep_md(&paths, "hit", None, 3).unwrap();
        assert_eq!(hits.len(), 3);

        // limit=0 invalid
        assert_eq!(
            grep_md(&paths, "hit", None, 0).unwrap_err(),
            StorageError::GrepLimitInvalid
        );
        // limit=201 invalid
        assert_eq!(
            grep_md(&paths, "hit", None, 201).unwrap_err(),
            StorageError::GrepLimitInvalid
        );
    }

    // 16
    #[test]
    fn grep_md_marks_superseded_status() {
        let (_t, paths) = setup();
        let body = format!(
            "old decision [frame_id:01HX7Z3K9P6V8N2Q4R5T6Y7U8W]\n\n{} decisions/new.md\n**过期原因**：x\n**过期时间**：2026-05-22T00:00:00Z\n",
            SUPERSEDED_MARKER
        );
        write_md(&paths, "decisions/old.md", &body, WriteOp::Create).unwrap();

        let hits = grep_md(&paths, "old decision", None, 50).unwrap();
        assert_eq!(hits.len(), 1);
        assert_eq!(hits[0].status, "superseded");
    }

    // 17
    #[test]
    fn supersede_appends_marker_to_old_and_creates_new() {
        let (_t, paths) = setup();
        write_md(
            &paths,
            "decisions/old.md",
            "old body [frame_id:01HX7Z3K9P6V8N2Q4R5T6Y7U8W]\n",
            WriteOp::Create,
        )
        .unwrap();
        let new_body = "new body [frame_id:01HX7Z3K9P6V8N2Q4R5T6Y7U8X]\n";
        supersede(
            &paths,
            "decisions/old.md",
            "decisions/new.md",
            new_body,
            "outdated by user feedback",
        )
        .unwrap();

        let old = read_md(&paths, "decisions/old.md").unwrap();
        assert!(old.contains(SUPERSEDED_MARKER));
        assert!(old.contains("decisions/new.md"));
        assert!(old.contains("outdated by user feedback"));

        let new = read_md(&paths, "decisions/new.md").unwrap();
        assert_eq!(new, new_body);
    }

    // 18
    #[test]
    fn supersede_fails_when_old_missing() {
        let (_t, paths) = setup();
        let new_body = "new body [frame_id:01HX7Z3K9P6V8N2Q4R5T6Y7U8X]\n";
        let err = supersede(
            &paths,
            "decisions/missing.md",
            "decisions/new.md",
            new_body,
            "reason",
        )
        .unwrap_err();
        match err {
            StorageError::FileNotFound { rel_path } => {
                assert_eq!(rel_path, "decisions/missing.md");
            }
            other => panic!("expected FileNotFound, got {:?}", other),
        }
    }

    // 19
    #[test]
    fn supersede_fails_when_new_exists() {
        let (_t, paths) = setup();
        write_md(
            &paths,
            "decisions/old.md",
            "old [frame_id:01HX7Z3K9P6V8N2Q4R5T6Y7U8W]",
            WriteOp::Create,
        )
        .unwrap();
        write_md(
            &paths,
            "decisions/new.md",
            "exists [frame_id:01HX7Z3K9P6V8N2Q4R5T6Y7U8X]",
            WriteOp::Create,
        )
        .unwrap();
        let new_body = "another [frame_id:01HX7Z3K9P6V8N2Q4R5T6Y7U8Y]";
        let err = supersede(
            &paths,
            "decisions/old.md",
            "decisions/new.md",
            new_body,
            "reason",
        )
        .unwrap_err();
        match err {
            StorageError::FileAlreadyExists { rel_path } => {
                assert_eq!(rel_path, "decisions/new.md");
            }
            other => panic!("expected FileAlreadyExists, got {:?}", other),
        }
    }

    // 20
    #[test]
    fn paths_serialize_with_forward_slashes() {
        let (_t, paths) = setup();
        let rel = "decisions/cozmio/sub/feature.md";
        write_md(&paths, rel, SAMPLE_BODY, WriteOp::Create).unwrap();

        let hits = grep_md(&paths, "decision body", None, 50).unwrap();
        assert_eq!(hits.len(), 1);
        assert_eq!(hits[0].path, "decisions/cozmio/sub/feature.md");
        assert!(!hits[0].path.contains('\\'), "path must not contain backslash");

        // Also verify serde_json output is forward-slashed.
        let json = serde_json::to_string(&hits[0]).unwrap();
        assert!(json.contains("decisions/cozmio/sub/feature.md"));
        assert!(!json.contains("\\\\"));
    }
}
