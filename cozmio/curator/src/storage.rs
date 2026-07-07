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
//! - Provenance belongs to runtime traces/write audit, not forced machine IDs
//!   inside the memory prose.
//! - Writes are atomic: `.tmp` sibling + `rename`.

use std::fs::{File, OpenOptions};
use std::io::{Read, Write as IoWrite};
use std::path::{Component, Path, PathBuf};

use chrono::{DateTime, Utc};
use serde::{Deserialize, Serialize};
use walkdir::WalkDir;

use crate::agent_contract::paths::CuratorPaths;
use crate::evidence_ref::{count_evidence_refs, validate_content_has_evidence, EvidenceRefError};
use crate::schema::MEMORY_DIR_NAMES;

// ---------- Constants for INDEX.md ----------

const INDEX_FILENAME: &str = "INDEX.md";
const INDEX_LINE_HARD_LIMIT: usize = 200;
const INDEX_DESCRIPTION_MAX_CHARS: usize = 80;

// ---------- Error type ----------

#[derive(Debug, Clone, PartialEq, Eq)]
pub enum StorageError {
    /// rel_path is empty, absolute, contains `..`, has a Windows prefix, etc.
    PathInvalid { reason: String },
    /// rel_path's first segment is not one of the 6 fixed top-level dirs.
    PathOutsideMemoryDirs { rel_path: String },
    /// Legacy error variant kept for old callers; new writes do not require
    /// model-emitted machine IDs in memory prose.
    EvidenceRefMissing(String),
    /// `create` op attempted on an existing file.
    FileAlreadyExists { rel_path: String },
    /// `update` / `read` / `supersede` requested a missing file.
    FileNotFound { rel_path: String },
    /// Underlying IO failure (preserved as a human/agent-readable string).
    Io { reason: String },
    /// grep limit must be 1..=200.
    GrepLimitInvalid,
    /// INDEX.md exceeds the 200-line hard limit. The file was still written.
    IndexTooLarge { line_count: usize },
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
            StorageError::EvidenceRefMissing(reason) => write!(f, "provenance error: {}", reason),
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
            StorageError::IndexTooLarge { line_count } => {
                write!(
                    f,
                    "INDEX.md has {} lines, exceeds hard limit of {}",
                    line_count, INDEX_LINE_HARD_LIMIT
                )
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
    /// Days since the file was last modified; 0 if mtime unavailable.
    pub age_days: u64,
    /// Freshness reminder hint based on age and path category.
    pub freshness_reminder: String,
}

// ---------- Freshness reminder ----------

#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum ReminderKind {
    /// preferences/, lessons/ — apply directly without verification.
    Behavioral,
    /// facts/, procedures/ — may be stale, verify before asserting.
    Factual,
    /// decisions/, open_questions/ — user may have changed their mind.
    Decision,
}

/// Classify a rel_path into a `ReminderKind` based on its top-level directory.
/// Unknown top-level dirs fall back to `Factual`.
pub fn classify_path(rel_path: &str) -> ReminderKind {
    if rel_path.starts_with("preferences/") || rel_path.starts_with("lessons/") {
        ReminderKind::Behavioral
    } else if rel_path.starts_with("decisions/") || rel_path.starts_with("open_questions/") {
        ReminderKind::Decision
    } else {
        ReminderKind::Factual
    }
}

/// Build a freshness reminder string from the path, age, and kind.
pub fn build_freshness_reminder(rel_path: &str, age_days: u64, kind: ReminderKind) -> String {
    let kind_hint = match kind {
        ReminderKind::Behavioral => {
            "Behavioral rules (preferences/lessons) apply directly without verification."
        }
        ReminderKind::Factual => {
            "Factual claims (paths, function names, system state) may be stale. \
             Verify against current state before asserting."
        }
        ReminderKind::Decision => {
            "Decisions reflect what was decided at write time. \
             User may have changed their mind. Confirm if recent answer must follow."
        }
    };
    format!(
        "This memory ({}) is {} days old. {}",
        rel_path, age_days, kind_hint
    )
}

/// Compute age in whole days from a `SystemTime` mtime.
/// Returns 0 if mtime is in the future or unavailable.
pub fn age_days_from_mtime(mtime: std::time::SystemTime) -> u64 {
    use std::time::SystemTime;
    let now = SystemTime::now();
    let dur = now.duration_since(mtime).unwrap_or_default();
    dur.as_secs() / 86400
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

    for entry in WalkDir::new(memory_root).into_iter().filter_map(|e| e.ok()) {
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

        // Compute age_days and freshness_reminder from mtime.
        let (age_days, freshness_reminder) = {
            let kind = classify_path(&rel_str);
            match std::fs::metadata(path).ok().and_then(|m| m.modified().ok()) {
                Some(mtime) => {
                    let days = age_days_from_mtime(mtime);
                    let reminder = build_freshness_reminder(&rel_str, days, kind);
                    (days, reminder)
                }
                None => {
                    let reminder = build_freshness_reminder(&rel_str, 0, kind);
                    (0, reminder)
                }
            }
        };

        hits.push(GrepHit {
            path: rel_str,
            matched_lines,
            evidence_refs_count,
            status,
            modified_at,
            age_days,
            freshness_reminder,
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

/// Atomic write of an md file with op gating.
///
/// Backward-compatible wrapper around [`write_md_with_metadata`] using
/// `WriteMetadata::default()` (no run_id, no links).
pub fn write_md(
    paths: &CuratorPaths,
    rel_path: &str,
    content: &str,
    op: WriteOp,
) -> Result<(), StorageError> {
    write_md_with_metadata(paths, rel_path, content, op, &WriteMetadata::default())
}

/// Atomic write of an md file with frontmatter metadata (A-Mem support).
///
/// On **Create**: generates a new frontmatter (ULID id, timestamps, links,
/// evolution_history=[created]) and prepends it to `content`.
///
/// On **Update**: reads existing frontmatter, preserves id/created, updates
/// `updated` timestamp, appends `body_updated` to evolution_history, merges
/// new links (deduped). If the existing file has no frontmatter, one is
/// created retroactively.
///
/// `content` is the **body** only (no frontmatter). The frontmatter is
/// generated/merged by this function.
pub fn write_md_with_metadata(
    paths: &CuratorPaths,
    rel_path: &str,
    content: &str,
    op: WriteOp,
    metadata: &WriteMetadata,
) -> Result<(), StorageError> {
    let (_top, full) = validate_and_resolve(&paths.memory_root, rel_path)?;

    validate_content_has_evidence(content)?;
    validate_link_types(&metadata.links)?;

    match op {
        WriteOp::Create => {
            if full.exists() {
                return Err(StorageError::FileAlreadyExists {
                    rel_path: rel_path.to_string(),
                });
            }
            if let Some(parent) = full.parent() {
                std::fs::create_dir_all(parent).map_err(io_err)?;
            }
            let fm = new_frontmatter(&metadata.by_run_id, metadata.links.clone());
            let full_content = build_md_with_frontmatter(&fm, content);
            atomic_write(&full, full_content.as_bytes())?;
        }
        WriteOp::Update => {
            if !full.exists() {
                return Err(StorageError::FileNotFound {
                    rel_path: rel_path.to_string(),
                });
            }
            let existing = std::fs::read_to_string(&full).map_err(io_err)?;
            let (mut fm, _body_start) = parse_frontmatter(&existing).unwrap_or_else(|| {
                // No frontmatter — create retroactively.
                let hash = sha256::digest(existing.as_bytes());
                let id = format!("AUTO{}", &hash[..20].to_uppercase());
                let mtime = full
                    .metadata()
                    .and_then(|m| m.modified())
                    .ok()
                    .and_then(|t| t.duration_since(std::time::UNIX_EPOCH).ok())
                    .map(|d| {
                        chrono::DateTime::from_timestamp(d.as_secs() as i64, 0)
                            .map(|dt| dt.to_rfc3339())
                            .unwrap_or_default()
                    })
                    .unwrap_or_else(|| chrono::Utc::now().to_rfc3339());
                (
                    MdFrontmatter {
                        id,
                        created: mtime.clone(),
                        updated: mtime,
                        links: vec![],
                        evolution_history: vec![],
                    },
                    0,
                )
            });

            let now = chrono::Utc::now().to_rfc3339();
            fm.updated = now.clone();
            fm.evolution_history.push(EvolutionEntry {
                timestamp: now,
                by: metadata.by_run_id.clone(),
                action: "body_updated".to_string(),
                from: None,
                to: None,
            });

            // Merge new links (dedup by to_id + link_type).
            for link in &metadata.links {
                let exists = fm
                    .links
                    .iter()
                    .any(|l| l.to_id == link.to_id && l.link_type == link.link_type);
                if !exists {
                    fm.links.push(link.clone());
                }
            }

            let full_content = build_md_with_frontmatter(&fm, content);
            atomic_write(&full, full_content.as_bytes())?;
        }
    }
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

// ---------- Frontmatter helpers (RP-3 A-Mem) ----------

use crate::schema::{
    EvolutionEntry, MdFrontmatter, MdLink, NeighborAction, NeighborMetadataUpdate, WriteMetadata,
};

/// Separator between YAML frontmatter and markdown body.
const FRONTMATTER_DELIM: &str = "---";

/// Parse YAML frontmatter from the top of an md file's content.
///
/// Returns `Some((frontmatter, body_start_offset))` if a valid `---`-delimited
/// block is found and parses successfully. Returns `None` if:
/// - content doesn't start with `---`
/// - frontmatter YAML is malformed
/// - no closing `---` found
///
/// The body starts after the closing `---` line (including its trailing newline).
pub fn parse_frontmatter(content: &str) -> Option<(MdFrontmatter, usize)> {
    let trimmed = content.trim_start();
    if !trimmed.starts_with(FRONTMATTER_DELIM) {
        return None;
    }
    // Find the closing `---` after the opening one.
    let after_open = &trimmed[FRONTMATTER_DELIM.len()..];
    let close_pos = after_open.find(FRONTMATTER_DELIM)?;
    let yaml_str = &after_open[..close_pos];
    let fm: MdFrontmatter = serde_yaml::from_str(yaml_str).ok()?;
    // Body starts after closing `---` + newline.
    let body_offset = FRONTMATTER_DELIM.len() + close_pos + FRONTMATTER_DELIM.len();
    // Skip trailing newline after closing delimiter.
    let trimmed_offset = content.len() - trimmed.len(); // leading whitespace offset
    let abs_offset = trimmed_offset + body_offset;
    let body_start = if content.as_bytes().get(abs_offset) == Some(&b'\n') {
        abs_offset + 1
    } else if content.as_bytes().get(abs_offset) == Some(&b'\r') {
        abs_offset
            + 1
            + if content.as_bytes().get(abs_offset + 1) == Some(&b'\n') {
                1
            } else {
                0
            }
    } else {
        abs_offset
    };
    Some((fm, body_start))
}

/// Serialize an `MdFrontmatter` to a YAML string (without the `---` delimiters).
pub fn serialize_frontmatter_yaml(fm: &MdFrontmatter) -> String {
    serde_yaml::to_string(fm).unwrap_or_default()
}

/// Build a complete md content string with frontmatter + body.
pub fn build_md_with_frontmatter(fm: &MdFrontmatter, body: &str) -> String {
    let yaml = serialize_frontmatter_yaml(fm);
    format!(
        "{}\n{}\n{}\n{}",
        FRONTMATTER_DELIM,
        yaml.trim_end(),
        FRONTMATTER_DELIM,
        body
    )
}

/// Create a new `MdFrontmatter` with default values for a fresh md.
pub fn new_frontmatter(by_run_id: &str, links: Vec<MdLink>) -> MdFrontmatter {
    let now = chrono::Utc::now().to_rfc3339();
    MdFrontmatter {
        id: ulid::Ulid::new().to_string(),
        created: now.clone(),
        updated: now,
        links,
        evolution_history: vec![EvolutionEntry {
            timestamp: chrono::Utc::now().to_rfc3339(),
            by: by_run_id.to_string(),
            action: "created".to_string(),
            from: None,
            to: None,
        }],
    }
}

/// Validate that all link types in the list are one of the 4 allowed values.
pub fn validate_link_types(links: &[MdLink]) -> Result<(), StorageError> {
    use crate::schema::VALID_LINK_TYPES;
    for link in links {
        if !VALID_LINK_TYPES.contains(&link.link_type.as_str()) {
            return Err(StorageError::Io {
                reason: format!(
                    "invalid link_type '{}', must be one of: {}",
                    link.link_type,
                    VALID_LINK_TYPES.join(", ")
                ),
            });
        }
    }
    Ok(())
}

/// Update only the frontmatter of an existing md file. Body bytes are preserved unchanged.
///
/// All updates append a new `evolution_history` entry. Returns `Err` if:
/// - target file doesn't exist
/// - file has no parseable frontmatter
/// - IO failure
pub fn update_neighbor_metadata(
    paths: &CuratorPaths,
    update: &NeighborMetadataUpdate,
) -> Result<(), StorageError> {
    let (_top, full) = validate_and_resolve(&paths.memory_root, &update.target_path)?;

    if !full.exists() {
        return Err(StorageError::FileNotFound {
            rel_path: update.target_path.clone(),
        });
    }

    let existing = std::fs::read_to_string(&full).map_err(io_err)?;

    let (mut fm, body_start) = match parse_frontmatter(&existing) {
        Some((fm, offset)) => (fm, offset),
        None => {
            // File has no frontmatter — create one with best-effort id.
            let hash = sha256::digest(existing.as_bytes());
            let id = format!("AUTO{}", &hash[..20].to_uppercase());
            let mtime = full
                .metadata()
                .and_then(|m| m.modified())
                .ok()
                .and_then(|t| t.duration_since(std::time::UNIX_EPOCH).ok())
                .map(|d| {
                    chrono::DateTime::from_timestamp(d.as_secs() as i64, 0)
                        .map(|dt| dt.to_rfc3339())
                        .unwrap_or_default()
                })
                .unwrap_or_else(|| chrono::Utc::now().to_rfc3339());
            (
                MdFrontmatter {
                    id,
                    created: mtime.clone(),
                    updated: mtime,
                    links: vec![],
                    evolution_history: vec![],
                },
                0, // no frontmatter, body starts at 0
            )
        }
    };

    let body = &existing[body_start..];
    let now = chrono::Utc::now().to_rfc3339();

    // Apply the neighbor action.
    match &update.action {
        NeighborAction::AddLink {
            to_id,
            link_type,
            note,
        } => {
            // Validate link type.
            use crate::schema::VALID_LINK_TYPES;
            if !VALID_LINK_TYPES.contains(&link_type.as_str()) {
                return Err(StorageError::Io {
                    reason: format!("invalid link_type '{}'", link_type),
                });
            }
            // Dedup: don't add if same to_id + link_type already exists.
            let exists = fm
                .links
                .iter()
                .any(|l| l.to_id == *to_id && l.link_type == *link_type);
            if !exists {
                fm.links.push(MdLink {
                    to_id: to_id.clone(),
                    link_type: link_type.clone(),
                    note: note.clone(),
                });
                fm.evolution_history.push(EvolutionEntry {
                    timestamp: now.clone(),
                    by: update.by_run_id.clone(),
                    action: "link_added".to_string(),
                    from: None,
                    to: Some(format!("{}:{}", link_type, to_id)),
                });
            }
        }
        NeighborAction::UpdateTags { from_tags, to_tags } => {
            fm.evolution_history.push(EvolutionEntry {
                timestamp: now.clone(),
                by: update.by_run_id.clone(),
                action: "tags_updated".to_string(),
                from: Some(serde_json::to_string(from_tags).unwrap_or_default()),
                to: Some(serde_json::to_string(to_tags).unwrap_or_default()),
            });
        }
        NeighborAction::UpdateContext {
            from_context,
            to_context,
        } => {
            fm.evolution_history.push(EvolutionEntry {
                timestamp: now.clone(),
                by: update.by_run_id.clone(),
                action: "context_updated".to_string(),
                from: Some(from_context.clone()),
                to: Some(to_context.clone()),
            });
        }
    }

    fm.updated = now;

    // Rebuild: frontmatter + original body (byte-level unchanged).
    let new_content = build_md_with_frontmatter(&fm, body);
    atomic_write(&full, new_content.as_bytes())?;
    Ok(())
}

// ---------- supersede (§6.5) ----------

/// Append a superseded marker to `old_path`, then create `new_path` with content.
/// `old_path` must exist; `new_path` must NOT exist. The old file is never
/// deleted (audit trail).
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

// ---------- INDEX.md rebuild ----------

/// Scan all 6 top-level dirs for `*.md` files (non-recursive within each dir,
/// skipping INDEX.md itself). Group by directory, extract first-line description
/// and age_days, and write an atomic INDEX.md.
///
/// Returns:
/// - `Ok(())` on success.
/// - `Err(StorageError::IndexTooLarge { line_count })` if total lines > 200
///   (INDEX.md was still written, caller should trigger cleanup).
/// - `Err(StorageError::Io { .. })` on filesystem errors.
pub fn rebuild_index(paths: &CuratorPaths) -> Result<(), StorageError> {
    use std::fmt::Write;

    let mut buf = String::new();
    writeln!(buf, "# Memory Index (auto-generated, do not edit)").ok();
    writeln!(
        buf,
        "Generated: {}",
        chrono::Utc::now().to_rfc3339_opts(chrono::SecondsFormat::Secs, true)
    )
    .ok();

    let mut lines_after_header = 0usize;

    for dir_name in MEMORY_DIR_NAMES {
        let dir = paths.memory_root.join(dir_name);
        if !dir.exists() {
            continue;
        }

        let mut entries: Vec<(String, String, u64, Option<String>)> = Vec::new();
        // (rel_path, description, age_days, superseded_by)

        for ent in std::fs::read_dir(&dir).map_err(|e| StorageError::Io {
            reason: e.to_string(),
        })? {
            let ent = ent.map_err(|e| StorageError::Io {
                reason: e.to_string(),
            })?;
            let path = ent.path();
            if path.extension().and_then(|s| s.to_str()) != Some("md") {
                continue;
            }
            if path
                .file_name()
                .map(|n| n == INDEX_FILENAME)
                .unwrap_or(false)
            {
                continue;
            }

            let rel = format!(
                "{}/{}",
                dir_name,
                path.file_name().unwrap().to_string_lossy()
            );
            let content = std::fs::read_to_string(&path).unwrap_or_default();
            let first_line = content
                .lines()
                .next()
                .unwrap_or("")
                .trim_start_matches("# ")
                .trim();
            let desc = clip(first_line, INDEX_DESCRIPTION_MAX_CHARS);
            let age = std::fs::metadata(&path)
                .ok()
                .and_then(|m| m.modified().ok())
                .map(age_days_from_mtime)
                .unwrap_or(0);
            let superseded = extract_superseded_by(&content);
            entries.push((rel, desc, age, superseded));
        }
        if entries.is_empty() {
            continue;
        }

        // Sort by age ascending (newest first).
        entries.sort_by(|a, b| a.2.cmp(&b.2));

        writeln!(buf).ok();
        writeln!(buf, "## {}/", dir_name).ok();
        lines_after_header += 2;
        for (rel, desc, age, superseded) in entries {
            let suffix = match superseded {
                Some(s) => format!(" (superseded_by:{})", s),
                None => String::new(),
            };
            writeln!(buf, "- [{}] -- {} . {}d{}", rel, desc, age, suffix).ok();
            lines_after_header += 1;
        }
    }

    // Write INDEX.md atomically (.tmp + rename).
    let target = paths.memory_root.join(INDEX_FILENAME);
    let tmp = paths.memory_root.join(format!("{}.tmp", INDEX_FILENAME));
    std::fs::write(&tmp, &buf).map_err(|e| StorageError::Io {
        reason: e.to_string(),
    })?;
    std::fs::rename(&tmp, &target).map_err(|e| StorageError::Io {
        reason: e.to_string(),
    })?;

    if lines_after_header > INDEX_LINE_HARD_LIMIT {
        return Err(StorageError::IndexTooLarge {
            line_count: lines_after_header,
        });
    }
    Ok(())
}

/// Clip a string to `max` characters, appending "..." if truncated.
fn clip(s: &str, max: usize) -> String {
    if s.len() <= max {
        return s.to_string();
    }
    let mut out = String::new();
    for (i, ch) in s.chars().enumerate() {
        if i >= max {
            out.push_str("...");
            break;
        }
        out.push(ch);
    }
    out
}

/// Extract the superseded_by target from the last 10 lines of content.
/// Looks for `**状态**：superseded_by:<path>` (Chinese colon).
fn extract_superseded_by(content: &str) -> Option<String> {
    for line in content.lines().rev().take(10) {
        if let Some(rest) = line.strip_prefix("**状态**：superseded_by:") {
            return Some(rest.trim().to_string());
        }
    }
    None
}

// ---------- Tests ----------

#[cfg(test)]
mod tests {
    use super::*;

    fn setup() -> (tempfile::TempDir, CuratorPaths) {
        let tmp = tempfile::tempdir().expect("tempdir");
        let p =
            CuratorPaths::from_app_paths(&cozmio_memory::utils::paths::AppPaths::new(tmp.path()));
        p.ensure_dirs().expect("ensure_dirs");
        (tmp, p)
    }

    const SAMPLE_BODY: &str = "decision body [frame_id:01HX7Z3K9P6V8N2Q4R5T6Y7U8W]\nsecond line\n";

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
            other => panic!(
                "expected PathInvalid or PathOutsideMemoryDirs, got {:?}",
                other
            ),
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
        let err =
            write_md(&paths, "decisions/missing.md", SAMPLE_BODY, WriteOp::Update).unwrap_err();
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
        let new_body = "updated body [frame_id:01HX7Z3K9P6V8N2Q4R5T6Y7U8W]\nrev 2\n";
        write_md(&paths, rel, new_body, WriteOp::Update).unwrap();
        let out = read_md(&paths, rel).unwrap();
        assert_eq!(out, new_body);
    }

    // 11
    #[test]
    fn write_md_accepts_plain_prose_without_machine_ids() {
        let (_t, paths) = setup();
        write_md(
            &paths,
            "decisions/plain.md",
            "no machine ids here",
            WriteOp::Create,
        )
        .unwrap();
        let out = read_md(&paths, "decisions/plain.md").unwrap();
        assert!(out.contains("no machine ids here"));
    }

    // 12
    #[test]
    fn write_md_creates_intermediate_subdirs() {
        let (_t, paths) = setup();
        let rel = "decisions/cozmio/feature-x.md";
        write_md(&paths, rel, SAMPLE_BODY, WriteOp::Create).unwrap();
        let full = paths
            .memory_root
            .join("decisions")
            .join("cozmio")
            .join("feature-x.md");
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
        assert!(hits[0].matched_lines.iter().any(|l| l.contains("RK3588")));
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
                if i < 9 {
                    i.to_string()
                } else {
                    "W".to_string()
                }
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
        assert!(
            !hits[0].path.contains('\\'),
            "path must not contain backslash"
        );

        // Also verify serde_json output is forward-slashed.
        let json = serde_json::to_string(&hits[0]).unwrap();
        assert!(json.contains("decisions/cozmio/sub/feature.md"));
        assert!(!json.contains("\\\\"));
    }

    // ---- Freshness reminder tests (RP-V2-2) ----

    // 21
    #[test]
    fn classify_path_behavioral_for_preferences() {
        assert_eq!(classify_path("preferences/ui.md"), ReminderKind::Behavioral);
        assert_eq!(
            classify_path("preferences/deep/nested.md"),
            ReminderKind::Behavioral
        );
    }

    // 22
    #[test]
    fn classify_path_behavioral_for_lessons() {
        assert_eq!(
            classify_path("lessons/build-fails.md"),
            ReminderKind::Behavioral
        );
    }

    // 23
    #[test]
    fn classify_path_decision_for_decisions() {
        assert_eq!(
            classify_path("decisions/use-rk3588.md"),
            ReminderKind::Decision
        );
    }

    // 24
    #[test]
    fn classify_path_decision_for_open_questions() {
        assert_eq!(
            classify_path("open_questions/auth-design.md"),
            ReminderKind::Decision
        );
    }

    // 25
    #[test]
    fn classify_path_factual_for_facts() {
        assert_eq!(
            classify_path("facts/project-structure.md"),
            ReminderKind::Factual
        );
    }

    // 26
    #[test]
    fn classify_path_factual_for_procedures() {
        assert_eq!(classify_path("procedures/deploy.md"), ReminderKind::Factual);
    }

    // 27
    #[test]
    fn classify_path_factual_for_unknown_top_level() {
        // Any path not matching preferences/lessons/decisions/open_questions
        // falls through to Factual.
        assert_eq!(classify_path("random/foo.md"), ReminderKind::Factual);
    }

    // 28
    #[test]
    fn build_freshness_reminder_includes_path_and_age_and_kind_hint() {
        let r = build_freshness_reminder("preferences/ui.md", 14, ReminderKind::Behavioral);
        assert!(r.contains("preferences/ui.md"), "must include path");
        assert!(r.contains("14 days old"), "must include age");
        assert!(r.contains("apply directly"), "must include Behavioral hint");

        let r2 = build_freshness_reminder("facts/db.md", 90, ReminderKind::Factual);
        assert!(r2.contains("90 days old"));
        assert!(r2.contains("may be stale"), "must include Factual hint");

        let r3 = build_freshness_reminder("decisions/x.md", 60, ReminderKind::Decision);
        assert!(r3.contains("60 days old"));
        assert!(
            r3.contains("changed their mind"),
            "must include Decision hint"
        );
    }

    // 29
    #[test]
    fn age_days_from_mtime_handles_future_mtime_returns_zero() {
        // A time 1 hour in the future should yield 0 days (duration_since returns Err).
        let future = std::time::SystemTime::now() + std::time::Duration::from_secs(3600);
        assert_eq!(age_days_from_mtime(future), 0);
    }

    // 30
    #[test]
    fn grep_md_response_hits_include_age_days_and_reminder() {
        let (_t, paths) = setup();
        write_md(
            &paths,
            "preferences/theme.md",
            "dark mode [frame_id:01HX7Z3K9P6V8N2Q4R5T6Y7U8W]",
            WriteOp::Create,
        )
        .unwrap();

        let hits = grep_md(&paths, "dark mode", None, 50).unwrap();
        assert_eq!(hits.len(), 1);
        assert_eq!(
            hits[0].age_days, 0,
            "just-created file should be 0 days old"
        );
        assert!(
            hits[0].freshness_reminder.contains("preferences/theme.md"),
            "reminder must include the path"
        );
        assert!(
            hits[0].freshness_reminder.contains("Behavioral"),
            "preferences/ should be Behavioral kind"
        );
    }

    // ---- INDEX.md rebuild tests (RP-V2-4) ----

    // 31
    #[test]
    fn rebuild_index_groups_by_top_level_dir() {
        let (_t, paths) = setup();
        write_md(
            &paths,
            "decisions/d1.md",
            "# Decision 1 [frame_id:01HX7Z3K9P6V8N2Q4R5T6Y7U8W]",
            WriteOp::Create,
        )
        .unwrap();
        write_md(
            &paths,
            "lessons/l1.md",
            "# Lesson 1 [frame_id:01HX7Z3K9P6V8N2Q4R5T6Y7U8X]",
            WriteOp::Create,
        )
        .unwrap();
        write_md(
            &paths,
            "facts/f1.md",
            "# Fact 1 [frame_id:01HX7Z3K9P6V8N2Q4R5T6Y7U8Y]",
            WriteOp::Create,
        )
        .unwrap();

        rebuild_index(&paths).unwrap();

        let index = std::fs::read_to_string(paths.memory_root.join("INDEX.md")).unwrap();
        assert!(index.contains("## decisions/"), "must have decisions group");
        assert!(index.contains("## lessons/"), "must have lessons group");
        assert!(index.contains("## facts/"), "must have facts group");
        assert!(index.contains("decisions/d1.md"));
        assert!(index.contains("lessons/l1.md"));
        assert!(index.contains("facts/f1.md"));
        // No directories that are empty should appear.
        assert!(
            !index.contains("## preferences/"),
            "empty dirs must be omitted"
        );
    }

    // 32
    #[test]
    fn rebuild_index_skips_files_outside_six_dirs() {
        let (_t, paths) = setup();
        // Write a file outside the 6 dirs — should not appear in INDEX.
        let rogue = paths.memory_root.join("rogue.md");
        std::fs::write(&rogue, "rogue content").unwrap();

        write_md(
            &paths,
            "decisions/d1.md",
            "# Decision [frame_id:01HX7Z3K9P6V8N2Q4R5T6Y7U8W]",
            WriteOp::Create,
        )
        .unwrap();

        rebuild_index(&paths).unwrap();

        let index = std::fs::read_to_string(paths.memory_root.join("INDEX.md")).unwrap();
        assert!(!index.contains("rogue.md"), "rogue file must not appear");
    }

    // 33
    #[test]
    fn rebuild_index_extracts_first_line_strips_hash() {
        let (_t, paths) = setup();
        write_md(
            &paths,
            "decisions/d1.md",
            "# My Title Here [frame_id:01HX7Z3K9P6V8N2Q4R5T6Y7U8W]\nmore body",
            WriteOp::Create,
        )
        .unwrap();

        rebuild_index(&paths).unwrap();

        let index = std::fs::read_to_string(paths.memory_root.join("INDEX.md")).unwrap();
        assert!(index.contains("My Title Here"), "must strip '# ' prefix");
        assert!(
            !index.contains("# My Title Here"),
            "must not keep the '#' prefix"
        );
    }

    // 34
    #[test]
    fn rebuild_index_truncates_description_to_80_chars() {
        let (_t, paths) = setup();
        let long_title = "A".repeat(120);
        let body = format!("# {} [frame_id:01HX7Z3K9P6V8N2Q4R5T6Y7U8W]", long_title);
        write_md(&paths, "decisions/d1.md", &body, WriteOp::Create).unwrap();

        rebuild_index(&paths).unwrap();

        let index = std::fs::read_to_string(paths.memory_root.join("INDEX.md")).unwrap();
        // The description should be 80 chars + "..."
        assert!(
            index.contains("..."),
            "truncated description must contain '...'"
        );
        // Count the description chars between the " -- " and " . " separators.
        for line in index.lines() {
            if line.contains("decisions/d1.md") {
                // Format: `- [path] -- desc . Xd`
                let desc_part = line.split(" -- ").nth(1).unwrap_or("");
                let desc = desc_part.split(" . ").next().unwrap_or("");
                assert!(
                    desc.len() <= INDEX_DESCRIPTION_MAX_CHARS + 3,
                    "description too long: {} chars",
                    desc.len()
                );
                break;
            }
        }
    }

    // 35
    #[test]
    fn rebuild_index_marks_superseded_files() {
        let (_t, paths) = setup();
        let body = format!(
            "old decision [frame_id:01HX7Z3K9P6V8N2Q4R5T6Y7U8W]\n\n**状态**：superseded_by: decisions/new.md\n**过期原因**：x\n**过期时间**：2026-05-22T00:00:00Z\n"
        );
        write_md(&paths, "decisions/old.md", &body, WriteOp::Create).unwrap();

        rebuild_index(&paths).unwrap();

        let index = std::fs::read_to_string(paths.memory_root.join("INDEX.md")).unwrap();
        assert!(
            index.contains("superseded_by:decisions/new.md"),
            "must mark superseded file:\n{}",
            index
        );
    }

    // 36
    #[test]
    fn rebuild_index_writes_atomically_via_tmp_rename() {
        let (_t, paths) = setup();
        write_md(
            &paths,
            "decisions/d1.md",
            "# Decision [frame_id:01HX7Z3K9P6V8N2Q4R5T6Y7U8W]",
            WriteOp::Create,
        )
        .unwrap();

        rebuild_index(&paths).unwrap();

        let index_path = paths.memory_root.join("INDEX.md");
        let tmp_path = paths.memory_root.join("INDEX.md.tmp");
        assert!(index_path.exists(), "INDEX.md must exist");
        assert!(
            !tmp_path.exists(),
            ".tmp must not remain after atomic write"
        );
    }

    // 37
    #[test]
    fn rebuild_index_returns_err_when_over_200_lines_but_writes_anyway() {
        let (_t, paths) = setup();
        // Create 201 files to exceed the limit.
        for i in 0..201 {
            let rel = format!("decisions/fill_{:03}.md", i);
            let body = format!("fill {} [frame_id:01HX7Z3K9P6V8N2Q4R5T6Y7U8W]", i);
            write_md(&paths, &rel, &body, WriteOp::Create).unwrap();
        }

        let err = rebuild_index(&paths).unwrap_err();
        match err {
            StorageError::IndexTooLarge { line_count } => {
                assert!(
                    line_count > 200,
                    "line_count must exceed 200: {}",
                    line_count
                );
            }
            other => panic!("expected IndexTooLarge, got {:?}", other),
        }

        // INDEX.md must have been written anyway.
        let index = std::fs::read_to_string(paths.memory_root.join("INDEX.md")).unwrap();
        assert!(
            index.contains("fill_000.md"),
            "INDEX.md must still be written"
        );
    }

    // 38
    #[test]
    fn clip_handles_unicode_safely() {
        // Unicode chars may be multi-byte; clip must count chars, not bytes.
        assert_eq!(clip("abc", 5), "abc");
        assert_eq!(clip("abcde", 5), "abcde");
        assert_eq!(clip("abcdef", 5), "abcde...");
        // Multi-byte UTF-8: 3 bytes per CJK char.
        assert_eq!(clip("你好世界好", 3), "你好世...");
        assert_eq!(clip("你好", 3), "你好");
        assert_eq!(clip("", 5), "");
    }

    // 39
    #[test]
    fn extract_superseded_by_finds_in_last_10_lines() {
        // Marker is at the very end of a 15-line file — must be found.
        let mut lines: Vec<String> = (0..14).map(|i| format!("line {}", i)).collect();
        lines.push("**状态**：superseded_by: decisions/new.md".to_string());
        let content = lines.join("\n");
        let result = extract_superseded_by(&content);
        assert_eq!(result, Some("decisions/new.md".to_string()));
    }

    // 40
    #[test]
    fn extract_superseded_by_returns_none_when_absent() {
        let content = "just a normal file\nwith no marker\n";
        assert_eq!(extract_superseded_by(content), None);
    }

    // ---- A-Mem Frontmatter tests (RP-3) ----

    // 41
    #[test]
    fn parse_frontmatter_extracts_id_created_links() {
        let content = r#"---
id: 01HX7Z3K9P6V8N2Q4R5T6Y7U8W
created: "2026-05-27T14:23:00+08:00"
updated: "2026-05-27T14:23:00+08:00"
links:
  - to_id: 01HX7Z3K9P6V8N2Q4R5T6Y7U8X
    type: derived_from
    note: test link
evolution_history:
  - timestamp: "2026-05-27T14:23:00+08:00"
    by: test-run
    action: created
---

# Body here

Some content."#;
        let (fm, body_start) = parse_frontmatter(content).expect("must parse");
        assert_eq!(fm.id, "01HX7Z3K9P6V8N2Q4R5T6Y7U8W");
        assert_eq!(fm.created, "2026-05-27T14:23:00+08:00");
        assert_eq!(fm.links.len(), 1);
        assert_eq!(fm.links[0].to_id, "01HX7Z3K9P6V8N2Q4R5T6Y7U8X");
        assert_eq!(fm.links[0].link_type, "derived_from");
        assert_eq!(fm.evolution_history.len(), 1);
        assert_eq!(fm.evolution_history[0].action, "created");
        // Body starts after the closing ---
        let body = &content[body_start..];
        assert!(
            body.starts_with("# Body here"),
            "body must start after frontmatter"
        );
    }

    // 42
    #[test]
    fn parse_frontmatter_handles_missing_optional_fields() {
        let content = r#"---
id: 01HX7Z3K9P6V8N2Q4R5T6Y7U8W
created: "2026-05-27T14:23:00+08:00"
updated: "2026-05-27T14:23:00+08:00"
---

Body"#;
        let (fm, _) = parse_frontmatter(content).expect("must parse");
        assert!(fm.links.is_empty(), "links should default to empty");
        assert!(
            fm.evolution_history.is_empty(),
            "evolution_history should default to empty"
        );
    }

    // 43
    #[test]
    fn parse_frontmatter_rejects_malformed_yaml() {
        let content = r#"---
id: [not valid yaml
---
Body"#;
        assert!(
            parse_frontmatter(content).is_none(),
            "malformed YAML must return None"
        );
    }

    // 44
    #[test]
    fn parse_frontmatter_returns_none_when_no_delimiter() {
        let content = "# Just a title\n\nNo frontmatter here.";
        assert!(
            parse_frontmatter(content).is_none(),
            "no --- delimiter must return None"
        );
    }

    // 45
    #[test]
    fn serialize_frontmatter_round_trip() {
        let fm = MdFrontmatter {
            id: "01HX7Z3K9P6V8N2Q4R5T6Y7U8W".to_string(),
            created: "2026-05-27T14:23:00+08:00".to_string(),
            updated: "2026-05-27T14:23:00+08:00".to_string(),
            links: vec![MdLink {
                to_id: "01HX7Z3K9P6V8N2Q4R5T6Y7U8X".to_string(),
                link_type: "derived_from".to_string(),
                note: "test".to_string(),
            }],
            evolution_history: vec![EvolutionEntry {
                timestamp: "2026-05-27T14:23:00+08:00".to_string(),
                by: "test-run".to_string(),
                action: "created".to_string(),
                from: None,
                to: None,
            }],
        };
        let yaml = serialize_frontmatter_yaml(&fm);
        let parsed: MdFrontmatter = serde_yaml::from_str(&yaml).expect("must parse back");
        assert_eq!(parsed.id, fm.id);
        assert_eq!(parsed.links.len(), 1);
        assert_eq!(parsed.evolution_history.len(), 1);
    }

    // 46
    #[test]
    fn build_md_with_frontmatter_produces_valid_md() {
        let fm = new_frontmatter("test-run", vec![]);
        let body = "# Title\n\nBody content [frame_id:01HX7Z3K9P6V8N2Q4R5T6Y7U8W]\n";
        let md = build_md_with_frontmatter(&fm, body);
        assert!(
            md.starts_with("---\n"),
            "must start with frontmatter delimiter"
        );
        assert!(md.contains("\n---\n"), "must have closing delimiter");
        assert!(md.contains("# Title"), "must contain body");
        assert!(md.contains("id:"), "must contain frontmatter field");
    }

    // 47
    #[test]
    fn write_md_create_generates_frontmatter_with_id() {
        let (_t, paths) = setup();
        let body = "# Test\n\nContent [frame_id:01HX7Z3K9P6V8N2Q4R5T6Y7U8W]\n";
        write_md(&paths, "decisions/test-fm.md", body, WriteOp::Create).unwrap();

        let full_content =
            std::fs::read_to_string(paths.memory_root.join("decisions/test-fm.md")).unwrap();
        let (fm, body_start) = parse_frontmatter(&full_content).expect("must have frontmatter");
        assert!(!fm.id.is_empty(), "id must be generated");
        assert!(!fm.created.is_empty(), "created must be set");
        assert_eq!(fm.evolution_history.len(), 1);
        assert_eq!(fm.evolution_history[0].action, "created");

        // Body must be preserved exactly.
        let actual_body = &full_content[body_start..];
        assert_eq!(actual_body, body);
    }

    // 48
    #[test]
    fn write_md_update_preserves_id_and_created() {
        let (_t, paths) = setup();
        let body1 = "# V1\n\nContent [frame_id:01HX7Z3K9P6V8N2Q4R5T6Y7U8W]\n";
        write_md(&paths, "decisions/upd.md", body1, WriteOp::Create).unwrap();

        let content1 = std::fs::read_to_string(paths.memory_root.join("decisions/upd.md")).unwrap();
        let (fm1, _) = parse_frontmatter(&content1).unwrap();
        let orig_id = fm1.id.clone();
        let orig_created = fm1.created.clone();

        // Update the file.
        let body2 = "# V2\n\nUpdated [frame_id:01HX7Z3K9P6V8N2Q4R5T6Y7U8X]\n";
        write_md(&paths, "decisions/upd.md", body2, WriteOp::Update).unwrap();

        let content2 = std::fs::read_to_string(paths.memory_root.join("decisions/upd.md")).unwrap();
        let (fm2, _) = parse_frontmatter(&content2).unwrap();
        assert_eq!(fm2.id, orig_id, "id must be preserved");
        assert_eq!(fm2.created, orig_created, "created must be preserved");
        assert!(fm2.updated != orig_created, "updated must change");
        assert_eq!(
            fm2.evolution_history.len(),
            2,
            "must have created + body_updated"
        );
        assert_eq!(fm2.evolution_history[1].action, "body_updated");
    }

    // 49
    #[test]
    fn update_neighbor_metadata_add_link() {
        let (_t, paths) = setup();
        // Create two files.
        let body1 = "# File A\n\nContent [frame_id:01HX7Z3K9P6V8N2Q4R5T6Y7U8W]\n";
        write_md(&paths, "decisions/a.md", body1, WriteOp::Create).unwrap();
        let body2 = "# File B\n\nContent [frame_id:01HX7Z3K9P6V8N2Q4R5T6Y7U8X]\n";
        write_md(&paths, "decisions/b.md", body2, WriteOp::Create).unwrap();

        // Get B's id.
        let b_content = std::fs::read_to_string(paths.memory_root.join("decisions/b.md")).unwrap();
        let (b_fm, _) = parse_frontmatter(&b_content).unwrap();

        // Add a link from A to B.
        let update = NeighborMetadataUpdate {
            target_path: "decisions/a.md".to_string(),
            by_run_id: "test-run".to_string(),
            action: NeighborAction::AddLink {
                to_id: b_fm.id.clone(),
                link_type: "strengthens".to_string(),
                note: "A strengthens B".to_string(),
            },
        };
        update_neighbor_metadata(&paths, &update).unwrap();

        // Verify A now has a link to B.
        let a_content = std::fs::read_to_string(paths.memory_root.join("decisions/a.md")).unwrap();
        let (a_fm, _) = parse_frontmatter(&a_content).unwrap();
        assert_eq!(a_fm.links.len(), 1);
        assert_eq!(a_fm.links[0].to_id, b_fm.id);
        assert_eq!(a_fm.links[0].link_type, "strengthens");
        assert_eq!(a_fm.evolution_history.len(), 2); // created + link_added
        assert_eq!(a_fm.evolution_history[1].action, "link_added");
    }

    // 50
    #[test]
    fn update_neighbor_metadata_body_byte_unchanged() {
        let (_t, paths) = setup();
        let body = "# Original\n\nExact content [frame_id:01HX7Z3K9P6V8N2Q4R5T6Y7U8W]\n";
        write_md(&paths, "decisions/orig.md", body, WriteOp::Create).unwrap();

        let before = std::fs::read_to_string(paths.memory_root.join("decisions/orig.md")).unwrap();
        let (_, body_start_before) = parse_frontmatter(&before).unwrap();
        let body_before = &before[body_start_before..];

        // Add a link.
        let update = NeighborMetadataUpdate {
            target_path: "decisions/orig.md".to_string(),
            by_run_id: "test-run".to_string(),
            action: NeighborAction::AddLink {
                to_id: "01HX7Z3K9P6V8N2Q4R5T6Y7U8X".to_string(),
                link_type: "refines".to_string(),
                note: "refines".to_string(),
            },
        };
        update_neighbor_metadata(&paths, &update).unwrap();

        let after = std::fs::read_to_string(paths.memory_root.join("decisions/orig.md")).unwrap();
        let (_, body_start_after) = parse_frontmatter(&after).unwrap();
        let body_after = &after[body_start_after..];

        assert_eq!(body_before, body_after, "body bytes must be unchanged");
    }

    // 51
    #[test]
    fn update_neighbor_metadata_fails_when_target_missing() {
        let (_t, paths) = setup();
        let update = NeighborMetadataUpdate {
            target_path: "decisions/missing.md".to_string(),
            by_run_id: "test-run".to_string(),
            action: NeighborAction::AddLink {
                to_id: "01HX7Z3K9P6V8N2Q4R5T6Y7U8X".to_string(),
                link_type: "derived_from".to_string(),
                note: "test".to_string(),
            },
        };
        let err = update_neighbor_metadata(&paths, &update).unwrap_err();
        match err {
            StorageError::FileNotFound { rel_path } => {
                assert_eq!(rel_path, "decisions/missing.md");
            }
            other => panic!("expected FileNotFound, got {:?}", other),
        }
    }

    // 52
    #[test]
    fn validate_link_types_rejects_invalid() {
        use crate::schema::VALID_LINK_TYPES;
        let links = vec![MdLink {
            to_id: "01HX7Z3K9P6V8N2Q4R5T6Y7U8X".to_string(),
            link_type: "invalid_type".to_string(),
            note: "test".to_string(),
        }];
        let err = validate_link_types(&links).unwrap_err();
        match err {
            StorageError::Io { reason } => {
                assert!(reason.contains("invalid_type"));
            }
            other => panic!("expected Io error, got {:?}", other),
        }
    }

    // 53
    #[test]
    fn validate_link_types_accepts_valid() {
        let links = vec![
            MdLink {
                to_id: "01HX7Z3K9P6V8N2Q4R5T6Y7U8X".to_string(),
                link_type: "derived_from".to_string(),
                note: "test".to_string(),
            },
            MdLink {
                to_id: "01HX7Z3K9P6V8N2Q4R5T6Y7U8Y".to_string(),
                link_type: "strengthens".to_string(),
                note: "test".to_string(),
            },
            MdLink {
                to_id: "01HX7Z3K9P6V8N2Q4R5T6Y7U8Z".to_string(),
                link_type: "contradicts".to_string(),
                note: "test".to_string(),
            },
            MdLink {
                to_id: "01HX7Z3K9P6V8N2Q4R5T6Y7V0A".to_string(),
                link_type: "refines".to_string(),
                note: "test".to_string(),
            },
        ];
        assert!(
            validate_link_types(&links).is_ok(),
            "all 4 valid types must pass"
        );
    }

    // 54
    #[test]
    fn new_frontmatter_generates_ulid_and_timestamps() {
        let fm = new_frontmatter("test-run", vec![]);
        assert!(!fm.id.is_empty(), "id must be generated");
        assert_eq!(fm.id.len(), 26, "ULID must be 26 chars");
        assert!(!fm.created.is_empty());
        assert!(!fm.updated.is_empty());
        assert!(fm.links.is_empty());
        assert_eq!(fm.evolution_history.len(), 1);
        assert_eq!(fm.evolution_history[0].action, "created");
        assert_eq!(fm.evolution_history[0].by, "test-run");
    }
}
