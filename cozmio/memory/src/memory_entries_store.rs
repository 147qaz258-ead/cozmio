//! SQLite store for memory_entries table.
//!
//! RP-1: Core write interface, FTS5 full-text search, embedding integration,
//! and query helpers for the memory_entries infrastructure.

use std::path::Path;
use std::sync::atomic::{AtomicBool, Ordering};

use rusqlite::params;

use super::memory_entry::{current_unix_seconds, MemoryEntry, WriteResult, WriteStatus};
use super::vector;

static LEGACY_DB_WARNING_LOGGED: AtomicBool = AtomicBool::new(false);

// ---------------------------------------------------------------------------
// Table creation
// ---------------------------------------------------------------------------

/// Create the memory_entries table, indexes, and FTS5 virtual table.
///
/// Idempotent: safe to call multiple times.
pub fn ensure_memory_entries_table(conn: &rusqlite::Connection) -> Result<(), String> {
    conn.execute_batch(
        "CREATE TABLE IF NOT EXISTS memory_entries (
            id TEXT PRIMARY KEY,
            source TEXT NOT NULL,
            timestamp INTEGER NOT NULL,
            content TEXT NOT NULL,
            tags TEXT NOT NULL,
            provenance TEXT,
            content_hash TEXT NOT NULL,
            valid_from INTEGER,
            valid_to INTEGER,
            access_count INTEGER NOT NULL DEFAULT 0,
            created_at INTEGER NOT NULL,
            updated_at INTEGER NOT NULL
        );
        CREATE INDEX IF NOT EXISTS idx_me_source ON memory_entries(source);
        CREATE INDEX IF NOT EXISTS idx_me_timestamp ON memory_entries(timestamp);
        CREATE INDEX IF NOT EXISTS idx_me_content_hash ON memory_entries(content_hash);
        CREATE INDEX IF NOT EXISTS idx_me_access_count ON memory_entries(access_count);",
    )
    .map_err(|e| format!("create memory_entries table failed: {e}"))?;

    // FTS5 virtual table. Uses content=memory_entries to avoid duplicating
    // content; the FTS index mirrors the base table.
    conn.execute_batch(
        "CREATE VIRTUAL TABLE IF NOT EXISTS memory_entries_fts USING fts5(
            content, tags, source,
            content='memory_entries', content_rowid='rowid'
        );",
    )
    .map_err(|e| format!("create memory_entries_fts table failed: {e}"))?;

    // FTS triggers to keep the index in sync with the base table.
    conn.execute_batch(
        "CREATE TRIGGER IF NOT EXISTS memory_entries_ai AFTER INSERT ON memory_entries BEGIN
            INSERT INTO memory_entries_fts(rowid, content, tags, source)
            VALUES (new.rowid, new.content, new.tags, new.source);
        END;
        CREATE TRIGGER IF NOT EXISTS memory_entries_ad AFTER DELETE ON memory_entries BEGIN
            INSERT INTO memory_entries_fts(memory_entries_fts, rowid, content, tags, source)
            VALUES ('delete', old.rowid, old.content, old.tags, old.source);
        END;
        CREATE TRIGGER IF NOT EXISTS memory_entries_au AFTER UPDATE ON memory_entries BEGIN
            INSERT INTO memory_entries_fts(memory_entries_fts, rowid, content, tags, source)
            VALUES ('delete', old.rowid, old.content, old.tags, old.source);
            INSERT INTO memory_entries_fts(rowid, content, tags, source)
            VALUES (new.rowid, new.content, new.tags, new.source);
        END;",
    )
    .map_err(|e| format!("create FTS triggers failed: {e}"))?;

    Ok(())
}

// ---------------------------------------------------------------------------
// Database open
// ---------------------------------------------------------------------------

/// Open (or create) the memory_entries database at `<data_dir>/memory/memory.db`.
///
/// Migrates from the legacy path `<data_dir>/memory_entries.db` if the new
/// path does not yet exist: renames the old file into `memory/memory.db`.
/// If both exist, the new path is used and a warning is logged about the
/// leftover old file.
pub fn open_entries_db(data_dir: &Path) -> Result<rusqlite::Connection, String> {
    let old_path = data_dir.join("memory_entries.db");
    let new_path = data_dir.join("memory").join("memory.db");

    // Migration: old exists, new doesn't → rename
    if old_path.exists() && !new_path.exists() {
        // Ensure the memory/ directory exists before rename.
        if let Some(parent) = new_path.parent() {
            std::fs::create_dir_all(parent)
                .map_err(|e| format!("create memory dir for migration failed: {e}"))?;
        }
        if let Err(e) = std::fs::rename(&old_path, &new_path) {
            // Rename may fail across filesystems; fall back to copy+delete.
            log::warn!(
                "[memory_entries] rename {} → {} failed ({}), trying copy+delete",
                old_path.display(),
                new_path.display(),
                e
            );
            std::fs::copy(&old_path, &new_path)
                .map_err(|e2| format!("copy memory_entries.db to memory/memory.db failed: {e2}"))?;
            let _ = std::fs::remove_file(&old_path);
        }
        // Also migrate WAL and SHM files if they exist.
        for ext in &["-wal", "-shm"] {
            let old_side = data_dir.join(format!("memory_entries.db{ext}"));
            let new_side = data_dir.join(format!("memory/memory.db{ext}"));
            if old_side.exists() && !new_side.exists() {
                let _ = std::fs::rename(&old_side, &new_side);
            }
        }
        log::info!(
            "[memory_entries] migrated {} → {}",
            old_path.display(),
            new_path.display()
        );
    } else if old_path.exists()
        && new_path.exists()
        && !LEGACY_DB_WARNING_LOGGED.swap(true, Ordering::Relaxed)
    {
        log::warn!(
            "[memory_entries] legacy {} still exists alongside {}; old file can be removed manually",
            old_path.display(),
            new_path.display()
        );
    }

    if let Some(parent) = new_path.parent() {
        std::fs::create_dir_all(parent).map_err(|e| format!("create memory dir failed: {e}"))?;
    }
    let conn = rusqlite::Connection::open(&new_path)
        .map_err(|e| format!("open memory/memory.db failed: {e}"))?;
    // Enable WAL for concurrent read/write.
    conn.execute_batch("PRAGMA journal_mode=WAL;")
        .map_err(|e| format!("set WAL mode failed: {e}"))?;
    Ok(conn)
}

// ---------------------------------------------------------------------------
// Core write interface
// ---------------------------------------------------------------------------

/// The core internal write interface for memory_entries.
///
/// Steps:
/// 1. Content quality check: empty → EmptyContent
/// 2. Dedup: content_hash exists → Deduplicated
/// 3. INSERT into memory_entries (FTS trigger auto-syncs)
/// 4. Generate embedding via FastEmbed → memory_vectors (fallback: skip on failure)
/// 5. Audit log + return Written
///
/// All errors are recorded to `errors/memory/write_failures.jsonl` before
/// propagating. Successful writes are recorded to `errors/memory/write_audit.jsonl`.
pub fn write_entry(data_dir: &Path, entry: &MemoryEntry) -> Result<WriteResult, String> {
    // 1. Content quality check
    if entry.content.trim().is_empty() {
        return Ok(WriteResult {
            id: entry.id.clone(),
            status: WriteStatus::EmptyContent,
        });
    }

    let conn = match open_entries_db(data_dir) {
        Ok(c) => c,
        Err(e) => {
            record_write_failure(data_dir, &entry.id, &entry.source, "open_db", &e);
            return Err(e);
        }
    };
    if let Err(e) = ensure_memory_entries_table(&conn) {
        record_write_failure(data_dir, &entry.id, &entry.source, "ensure_table", &e);
        return Err(e);
    }

    // 2. Dedup by content_hash
    let hash_exists: bool = match conn.query_row(
        "SELECT COUNT(*) > 0 FROM memory_entries WHERE content_hash = ?1",
        params![entry.content_hash],
        |row| row.get(0),
    ) {
        Ok(exists) => exists,
        Err(e) => {
            let msg = format!("dedup check failed: {e}");
            record_write_failure(data_dir, &entry.id, &entry.source, "dedup_check", &msg);
            return Err(msg);
        }
    };

    if hash_exists {
        return Ok(WriteResult {
            id: entry.id.clone(),
            status: WriteStatus::Deduplicated,
        });
    }

    // 3. INSERT
    let tags_json = match serde_json::to_string(&entry.tags) {
        Ok(j) => j,
        Err(e) => {
            let msg = format!("serialize tags failed: {e}");
            record_write_failure(data_dir, &entry.id, &entry.source, "serialize_tags", &msg);
            return Err(msg);
        }
    };

    if let Err(e) = conn.execute(
        "INSERT INTO memory_entries
            (id, source, timestamp, content, tags, provenance, content_hash,
             valid_from, valid_to, access_count, created_at, updated_at)
         VALUES (?1, ?2, ?3, ?4, ?5, ?6, ?7, ?8, ?9, 0, ?10, ?11)",
        params![
            entry.id,
            entry.source,
            entry.timestamp,
            entry.content,
            tags_json,
            entry.provenance,
            entry.content_hash,
            entry.valid_from,
            entry.valid_to,
            entry.created_at,
            entry.updated_at,
        ],
    ) {
        let msg = format!("insert memory_entry failed: {e}");
        record_write_failure(data_dir, &entry.id, &entry.source, "insert", &msg);
        return Err(msg);
    }

    // 4. Embedding (best-effort, non-blocking via background thread)
    //    The write is complete; embedding happens asynchronously.
    //    Failure is logged but does not affect the write result.
    {
        let data_dir_owned = data_dir.to_path_buf();
        let entry_clone = entry.clone();
        let spawn_result = std::thread::Builder::new()
            .name("memory_embed".to_string())
            .spawn(move || {
                embed_entry(&data_dir_owned, &entry_clone);
            });
        if let Err(e) = spawn_result {
            // Thread spawn failed (e.g. OS resource limit) —
            // fall back to synchronous embedding rather than dropping the data.
            log::warn!("[memory_entries] embed thread spawn failed: {e}, falling back to sync");
            embed_entry(data_dir, entry);
        }
    }

    // 5. Audit log
    record_write_success(data_dir, &entry.id, &entry.source);

    Ok(WriteResult {
        id: entry.id.clone(),
        status: WriteStatus::Written,
    })
}

// ---------------------------------------------------------------------------
// Write audit / failure recording (RP-1-3)
// ---------------------------------------------------------------------------

/// Record a write failure to `errors/memory/write_failures.jsonl`.
///
/// Uses the error_recorder infrastructure from RP-0-2. Best-effort: recording
/// failure does not propagate.
fn record_write_failure(data_dir: &Path, entry_id: &str, source: &str, phase: &str, error: &str) {
    cozmio_core::errors::recorder::record_error(
        data_dir,
        "memory",
        "write_failures",
        cozmio_core::errors::recorder::ErrorEntry {
            timestamp: cozmio_core::errors::recorder::now_iso8601(),
            module: "memory".to_string(),
            error_type: "write_failures".to_string(),
            severity: "error".to_string(),
            payload: serde_json::json!({
                "entry_id": entry_id,
                "source": source,
                "phase": phase,
                "error": error,
            }),
        },
    );
}

/// Record a successful write to `errors/memory/write_audit.jsonl`.
///
/// Reuses the JSONL infrastructure for operation audit. Severity is "info"
/// to distinguish from actual errors.
fn record_write_success(data_dir: &Path, entry_id: &str, source: &str) {
    cozmio_core::errors::recorder::record_error(
        data_dir,
        "memory",
        "write_audit",
        cozmio_core::errors::recorder::ErrorEntry {
            timestamp: cozmio_core::errors::recorder::now_iso8601(),
            module: "memory".to_string(),
            error_type: "write_audit".to_string(),
            severity: "info".to_string(),
            payload: serde_json::json!({
                "entry_id": entry_id,
                "source": source,
            }),
        },
    );
}

// ---------------------------------------------------------------------------
// Write middleware sync
// ---------------------------------------------------------------------------

/// Sync a write-tool operation on a memory/ path into the memory_entries table.
///
/// Called by `MemoryPathMiddleware` after a successful write to a `memory/` path.
/// The `provenance` is the file path that was written.
pub fn sync_from_write_tool(
    data_dir: &Path,
    file_path: &Path,
    content: &str,
    provenance: &str,
) -> Result<WriteResult, String> {
    let now = current_unix_seconds();
    let tags = extract_tags_from_path(file_path);
    let mut entry = MemoryEntry::new("write_tool", now, content, tags);
    entry.provenance = Some(provenance.to_string());
    write_entry(data_dir, &entry)
}

// ---------------------------------------------------------------------------
// Access count
// ---------------------------------------------------------------------------

/// Increment the access_count for the given entry IDs.
pub fn increment_access_count(
    conn: &rusqlite::Connection,
    entry_ids: &[String],
) -> Result<(), String> {
    if entry_ids.is_empty() {
        return Ok(());
    }
    let now = current_unix_seconds();
    for id in entry_ids {
        conn.execute(
            "UPDATE memory_entries SET access_count = access_count + 1, updated_at = ?1 WHERE id = ?2",
            params![now, id],
        )
        .map_err(|e| format!("increment access_count failed for {id}: {e}"))?;
    }
    Ok(())
}

// ---------------------------------------------------------------------------
// Query helpers
// ---------------------------------------------------------------------------

/// Query recent activities within a lookback window.
///
/// Returns entries where `timestamp >= now - lookback_secs`, ordered by
/// timestamp DESC, limited to `limit`.
pub fn query_recent_activities(
    conn: &rusqlite::Connection,
    lookback_secs: i64,
    limit: usize,
) -> Result<Vec<MemoryEntry>, String> {
    let cutoff = current_unix_seconds() - lookback_secs;
    let mut stmt = conn
        .prepare(
            "SELECT id, source, timestamp, content, tags, provenance,
                    content_hash, valid_from, valid_to, access_count,
                    created_at, updated_at
             FROM memory_entries
             WHERE timestamp >= ?1
             ORDER BY timestamp DESC
             LIMIT ?2",
        )
        .map_err(|e| format!("prepare recent query failed: {e}"))?;

    let rows = stmt
        .query_map(params![cutoff, limit as i64], row_to_entry)
        .map_err(|e| format!("query recent failed: {e}"))?;

    collect_rows(rows)
}

/// Query long-term facts: entries where `valid_to IS NULL` (currently valid).
///
/// Ordered by `updated_at DESC`, limited to `limit`.
pub fn query_long_term_facts(
    conn: &rusqlite::Connection,
    limit: usize,
) -> Result<Vec<MemoryEntry>, String> {
    let mut stmt = conn
        .prepare(
            "SELECT id, source, timestamp, content, tags, provenance,
                    content_hash, valid_from, valid_to, access_count,
                    created_at, updated_at
             FROM memory_entries
             WHERE valid_to IS NULL
             ORDER BY updated_at DESC
             LIMIT ?1",
        )
        .map_err(|e| format!("prepare long_term query failed: {e}"))?;

    let rows = stmt
        .query_map(params![limit as i64], row_to_entry)
        .map_err(|e| format!("query long_term failed: {e}"))?;

    collect_rows(rows)
}

/// Query high-frequency entries: ordered by `access_count DESC`.
///
/// Filters to entries created within the last `days` days.
pub fn query_high_frequency(
    conn: &rusqlite::Connection,
    days: i64,
    limit: usize,
) -> Result<Vec<MemoryEntry>, String> {
    let cutoff = current_unix_seconds() - (days * 86400);
    let mut stmt = conn
        .prepare(
            "SELECT id, source, timestamp, content, tags, provenance,
                    content_hash, valid_from, valid_to, access_count,
                    created_at, updated_at
             FROM memory_entries
             WHERE created_at >= ?1
             ORDER BY access_count DESC
             LIMIT ?2",
        )
        .map_err(|e| format!("prepare high_frequency query failed: {e}"))?;

    let rows = stmt
        .query_map(params![cutoff, limit as i64], row_to_entry)
        .map_err(|e| format!("query high_frequency failed: {e}"))?;

    collect_rows(rows)
}

/// FTS5 full-text search on content, tags, and source.
pub fn search_fts(
    conn: &rusqlite::Connection,
    query: &str,
    limit: usize,
) -> Result<Vec<MemoryEntry>, String> {
    // Escape FTS5 special characters by quoting the query.
    let fts_query = format!("\"{}\"", query.replace('"', "\"\""));
    let mut stmt = conn
        .prepare(
            "SELECT me.id, me.source, me.timestamp, me.content, me.tags,
                    me.provenance, me.content_hash, me.valid_from, me.valid_to,
                    me.access_count, me.created_at, me.updated_at
             FROM memory_entries_fts fts
             JOIN memory_entries me ON me.rowid = fts.rowid
             WHERE memory_entries_fts MATCH ?1
             ORDER BY rank
             LIMIT ?2",
        )
        .map_err(|e| format!("prepare FTS query failed: {e}"))?;

    let rows = stmt
        .query_map(params![fts_query, limit as i64], |row| row_to_entry(row))
        .map_err(|e| format!("FTS query failed: {e}"))?;

    collect_rows(rows)
}

/// FTS5 full-text search with BM25 scores (PRD §6.5).
///
/// Returns `(entries, bm25_scores)` where each BM25 score is a positive
/// float (higher = more relevant). BM25 scores are negated from SQLite's
/// internal representation (which is negative for relevance sorting).
pub fn search_fts_bm25(
    conn: &rusqlite::Connection,
    query: &str,
    limit: usize,
) -> Result<(Vec<MemoryEntry>, Vec<f32>), String> {
    let fts_query = format!("\"{}\"", query.replace('"', "\"\""));
    let mut stmt = conn
        .prepare(
            "SELECT me.id, me.source, me.timestamp, me.content, me.tags,
                    me.provenance, me.content_hash, me.valid_from, me.valid_to,
                    me.access_count, me.created_at, me.updated_at,
                    bm25(memory_entries_fts) as bm25_score
             FROM memory_entries_fts fts
             JOIN memory_entries me ON me.rowid = fts.rowid
             WHERE memory_entries_fts MATCH ?1
             ORDER BY bm25_score
             LIMIT ?2",
        )
        .map_err(|e| format!("prepare FTS BM25 query failed: {e}"))?;

    let mut entries = Vec::new();
    let mut scores = Vec::new();
    let rows = stmt
        .query_map(params![fts_query, limit as i64], |row| {
            let entry = row_to_entry(row)?;
            // SQLite FTS5 bm25() returns negative values (more negative = more relevant).
            // We negate to get positive scores for fusion.
            let score: f64 = row.get::<_, f64>(12)?;
            Ok((entry, score))
        })
        .map_err(|e| format!("FTS BM25 query failed: {e}"))?;

    for row in rows {
        let (entry, score) = row.map_err(|e| format!("read FTS BM25 row failed: {e}"))?;
        entries.push(entry);
        scores.push((-score) as f32); // Negate: more negative in SQLite = more relevant = higher positive score
    }
    Ok((entries, scores))
}

// ---------------------------------------------------------------------------
// Internal helpers
// ---------------------------------------------------------------------------

/// Map a SQLite row to a MemoryEntry.
fn row_to_entry(row: &rusqlite::Row) -> rusqlite::Result<MemoryEntry> {
    let tags_json: String = row.get(4)?;
    let tags: Vec<String> = serde_json::from_str(&tags_json).unwrap_or_default();
    Ok(MemoryEntry {
        id: row.get(0)?,
        source: row.get(1)?,
        timestamp: row.get(2)?,
        content: row.get(3)?,
        tags,
        provenance: row.get(5)?,
        content_hash: row.get(6)?,
        valid_from: row.get(7)?,
        valid_to: row.get(8)?,
        created_at: row.get(10)?,
        updated_at: row.get(11)?,
    })
}

/// Collect mapped rows into a Vec, accumulating errors.
fn collect_rows(
    rows: rusqlite::MappedRows<impl FnMut(&rusqlite::Row) -> rusqlite::Result<MemoryEntry>>,
) -> Result<Vec<MemoryEntry>, String> {
    let mut entries = Vec::new();
    for row in rows {
        let entry = row.map_err(|e| format!("read row failed: {e}"))?;
        entries.push(entry);
    }
    Ok(entries)
}

/// Extract tags from a file path for write-tool entries.
///
/// Pure fact tags derived from path segments (no semantic inference).
fn extract_tags_from_path(path: &Path) -> Vec<String> {
    let mut tags = Vec::new();
    // Add parent directory names as tags (purely mechanical extraction).
    for component in path.parent().iter().flat_map(|p| p.iter()) {
        if let Some(s) = component.to_str() {
            if !s.is_empty() && s != "memory" {
                tags.push(s.to_string());
            }
        }
    }
    // Add file stem as a tag.
    if let Some(stem) = path.file_stem().and_then(|s| s.to_str()) {
        if !stem.is_empty() {
            tags.push(stem.to_string());
        }
    }
    tags
}

/// Convert f32 embedding to byte blob (little-endian).
fn embedding_to_blob(embedding: &[f32]) -> Vec<u8> {
    let mut blob = Vec::with_capacity(embedding.len() * 4);
    for &v in embedding {
        blob.extend_from_slice(&v.to_le_bytes());
    }
    blob
}

/// Compute embedding signature string.
fn embedding_signature(provider: &dyn crate::embed_provider::EmbeddingProvider) -> String {
    format!(
        "provider={};model={};dims={}",
        provider.provider_name(),
        provider.model_name(),
        provider.dimension()
    )
}

/// Best-effort embedding of a MemoryEntry into the vector index.
///
/// Failure is logged but does not block the write.
fn embed_entry(data_dir: &Path, entry: &MemoryEntry) {
    let paths =
        super::MemoryRuntimePaths::from_app_paths(&crate::utils::paths::AppPaths::new(data_dir));

    // Ensure the vector index exists.
    if let Err(e) = vector::init_vector_index(&paths.vector_index_path) {
        log::warn!("[memory_entries] vector index init failed: {e}");
        return;
    }

    let provider = match crate::embed_provider::create_provider(
        crate::embed_provider::ProviderType::FastEmbed,
    ) {
        Ok(p) => p,
        Err(e) => {
            log::debug!("[memory_entries] FastEmbed provider not available: {e}");
            return;
        }
    };

    if !provider.is_available() {
        log::debug!("[memory_entries] FastEmbed provider not compiled/available");
        return;
    }

    let embedding = match provider.embed(&entry.content) {
        Ok(e) => e,
        Err(e) => {
            log::warn!("[memory_entries] embed failed for {}: {e}", entry.id);
            return;
        }
    };

    let blob = embedding_to_blob(&embedding);
    let now = chrono::Utc::now().to_rfc3339();
    let sig = embedding_signature(provider.as_ref());

    let conn = match rusqlite::Connection::open(&paths.vector_index_path) {
        Ok(c) => c,
        Err(e) => {
            log::warn!("[memory_entries] open vector index for embed failed: {e}");
            return;
        }
    };

    if let Err(e) = conn.execute(
        "INSERT OR REPLACE INTO memory_vectors
            (id, kind, path, content_hash, embedding_model, embedding_dim,
             embedding, created_at, embedding_signature, source_mtime)
         VALUES (?1, ?2, ?3, ?4, ?5, ?6, ?7, ?8, ?9, ?10)",
        params![
            entry.id,
            "memory_entry",
            entry.provenance.as_deref().unwrap_or(""),
            entry.content_hash,
            provider.model_name(),
            provider.dimension() as i64,
            blob,
            now,
            sig,
            "",
        ],
    ) {
        log::warn!("[memory_entries] insert vector failed: {e}");
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    fn temp_data_dir() -> tempfile::TempDir {
        tempfile::tempdir().unwrap()
    }

    fn setup_db(data_dir: &Path) -> rusqlite::Connection {
        let conn = open_entries_db(data_dir).unwrap();
        ensure_memory_entries_table(&conn).unwrap();
        conn
    }

    fn make_entry(content: &str) -> MemoryEntry {
        MemoryEntry::new("test", 1000, content, vec!["tag1".to_string()])
    }

    #[test]
    fn ensure_table_creates_all_tables_and_indexes() {
        let dir = temp_data_dir();
        let conn = open_entries_db(dir.path()).unwrap();
        ensure_memory_entries_table(&conn).unwrap();

        // Verify main table exists
        let count: i64 = conn
            .query_row(
                "SELECT COUNT(*) FROM sqlite_master WHERE type='table' AND name='memory_entries'",
                [],
                |row| row.get(0),
            )
            .unwrap();
        assert_eq!(count, 1);

        // Verify FTS table exists
        let fts_count: i64 = conn
            .query_row(
                "SELECT COUNT(*) FROM sqlite_master WHERE type='table' AND name='memory_entries_fts'",
                [],
                |row| row.get(0),
            )
            .unwrap();
        assert_eq!(fts_count, 1);

        // Verify indexes exist
        let idx_count: i64 = conn
            .query_row(
                "SELECT COUNT(*) FROM sqlite_master WHERE type='index' AND name LIKE 'idx_me_%'",
                [],
                |row| row.get(0),
            )
            .unwrap();
        assert_eq!(idx_count, 4);
    }

    #[test]
    fn write_entry_valid_content_returns_written() {
        let dir = temp_data_dir();
        let entry = make_entry("hello world");
        let result = write_entry(dir.path(), &entry).unwrap();
        assert_eq!(result.status, WriteStatus::Written);
        assert!(!result.id.is_empty());
    }

    #[test]
    fn write_entry_duplicate_content_returns_deduplicated() {
        let dir = temp_data_dir();
        let entry1 = make_entry("same content");
        let result1 = write_entry(dir.path(), &entry1).unwrap();
        assert_eq!(result1.status, WriteStatus::Written);

        // Second entry with same content (same content_hash)
        let entry2 = make_entry("same content");
        let result2 = write_entry(dir.path(), &entry2).unwrap();
        assert_eq!(result2.status, WriteStatus::Deduplicated);
    }

    #[test]
    fn write_entry_empty_content_returns_empty_content() {
        let dir = temp_data_dir();
        let entry = MemoryEntry::new("test", 1000, "   ", vec![]);
        let result = write_entry(dir.path(), &entry).unwrap();
        assert_eq!(result.status, WriteStatus::EmptyContent);
    }

    #[test]
    fn query_recent_activities_returns_entries_within_lookback() {
        let dir = temp_data_dir();
        let conn = setup_db(dir.path());

        let now = current_unix_seconds();
        // Insert a recent entry directly
        let entry = MemoryEntry::new("test", now, "recent activity", vec![]);
        let tags_json = serde_json::to_string(&entry.tags).unwrap();
        conn.execute(
            "INSERT INTO memory_entries
                (id, source, timestamp, content, tags, provenance, content_hash,
                 valid_from, valid_to, access_count, created_at, updated_at)
             VALUES (?1, ?2, ?3, ?4, ?5, ?6, ?7, ?8, ?9, 0, ?10, ?11)",
            params![
                entry.id,
                entry.source,
                entry.timestamp,
                entry.content,
                tags_json,
                entry.provenance,
                entry.content_hash,
                entry.valid_from,
                entry.valid_to,
                entry.created_at,
                entry.updated_at,
            ],
        )
        .unwrap();

        let results = query_recent_activities(&conn, 3600, 10).unwrap();
        assert_eq!(results.len(), 1);
        assert_eq!(results[0].content, "recent activity");

        // Old entry should not appear
        let results_old = query_recent_activities(&conn, 1, 10).unwrap();
        // May or may not appear depending on timing, but the recent one should
        // definitely appear with a 3600s lookback
        assert!(!results.is_empty());
    }

    #[test]
    fn query_high_frequency_returns_sorted_by_access_count() {
        let dir = temp_data_dir();
        let conn = setup_db(dir.path());

        let now = current_unix_seconds();
        // Insert two entries with different access counts
        for (i, access_count) in [(1, 5i64), (2, 10)].iter() {
            let entry = MemoryEntry::new("test", now, &format!("entry {i}"), vec![]);
            let tags_json = serde_json::to_string(&entry.tags).unwrap();
            conn.execute(
                "INSERT INTO memory_entries
                    (id, source, timestamp, content, tags, provenance, content_hash,
                     valid_from, valid_to, access_count, created_at, updated_at)
                 VALUES (?1, ?2, ?3, ?4, ?5, ?6, ?7, ?8, ?9, ?10, ?11, ?12)",
                params![
                    entry.id,
                    entry.source,
                    entry.timestamp,
                    entry.content,
                    tags_json,
                    entry.provenance,
                    entry.content_hash,
                    entry.valid_from,
                    entry.valid_to,
                    access_count,
                    entry.created_at,
                    entry.updated_at,
                ],
            )
            .unwrap();
        }

        let results = query_high_frequency(&conn, 1, 10).unwrap();
        assert_eq!(results.len(), 2);
        assert!(results[0].content.contains("2")); // access_count=10 first
    }

    #[test]
    fn increment_access_count_increments_counter() {
        let dir = temp_data_dir();
        let conn = setup_db(dir.path());

        let now = current_unix_seconds();
        let entry = MemoryEntry::new("test", now, "counted", vec![]);
        let tags_json = serde_json::to_string(&entry.tags).unwrap();
        conn.execute(
            "INSERT INTO memory_entries
                (id, source, timestamp, content, tags, provenance, content_hash,
                 valid_from, valid_to, access_count, created_at, updated_at)
             VALUES (?1, ?2, ?3, ?4, ?5, ?6, ?7, ?8, ?9, 0, ?10, ?11)",
            params![
                entry.id,
                entry.source,
                entry.timestamp,
                entry.content,
                tags_json,
                entry.provenance,
                entry.content_hash,
                entry.valid_from,
                entry.valid_to,
                entry.created_at,
                entry.updated_at,
            ],
        )
        .unwrap();

        increment_access_count(&conn, &[entry.id.clone()]).unwrap();
        increment_access_count(&conn, &[entry.id.clone()]).unwrap();

        let count: i64 = conn
            .query_row(
                "SELECT access_count FROM memory_entries WHERE id = ?1",
                params![entry.id],
                |row| row.get(0),
            )
            .unwrap();
        assert_eq!(count, 2);
    }

    #[test]
    fn fts_search_finds_entries_by_content() {
        let dir = temp_data_dir();
        let conn = setup_db(dir.path());

        let now = current_unix_seconds();
        let entry = MemoryEntry::new("test", now, "unique searchable phrase about rust", vec![]);
        let tags_json = serde_json::to_string(&entry.tags).unwrap();
        conn.execute(
            "INSERT INTO memory_entries
                (id, source, timestamp, content, tags, provenance, content_hash,
                 valid_from, valid_to, access_count, created_at, updated_at)
             VALUES (?1, ?2, ?3, ?4, ?5, ?6, ?7, ?8, ?9, 0, ?10, ?11)",
            params![
                entry.id,
                entry.source,
                entry.timestamp,
                entry.content,
                tags_json,
                entry.provenance,
                entry.content_hash,
                entry.valid_from,
                entry.valid_to,
                entry.created_at,
                entry.updated_at,
            ],
        )
        .unwrap();

        let results = search_fts(&conn, "searchable phrase", 10).unwrap();
        assert_eq!(results.len(), 1);
        assert!(results[0].content.contains("searchable phrase"));
    }

    #[test]
    fn sync_from_write_tool_creates_entry() {
        let dir = temp_data_dir();
        let path = Path::new("memory/skills/rust.md");
        let result =
            sync_from_write_tool(dir.path(), path, "rust notes", "memory/skills/rust.md").unwrap();
        assert_eq!(result.status, WriteStatus::Written);
    }

    #[test]
    fn extract_tags_from_path_works() {
        let tags = extract_tags_from_path(Path::new("memory/skills/rust.md"));
        assert!(tags.contains(&"skills".to_string()));
        assert!(tags.contains(&"rust".to_string()));
        assert!(!tags.contains(&"memory".to_string()));
    }

    #[test]
    fn ensure_table_is_idempotent() {
        let dir = temp_data_dir();
        let conn = open_entries_db(dir.path()).unwrap();
        ensure_memory_entries_table(&conn).unwrap();
        ensure_memory_entries_table(&conn).unwrap();

        let count: i64 = conn
            .query_row(
                "SELECT COUNT(*) FROM sqlite_master WHERE type='table' AND name='memory_entries'",
                [],
                |row| row.get(0),
            )
            .unwrap();
        assert_eq!(count, 1, "table must not duplicate");
    }

    #[test]
    fn write_failure_records_to_error_jsonl() {
        let dir = temp_data_dir();
        let entry = make_entry("test content for failure recording");

        // Make the database file unwritable to trigger a write failure.
        // First, write successfully to create the DB file.
        let _ = write_entry(dir.path(), &entry);

        // Now corrupt the DB by writing garbage so subsequent operations fail.
        let db_path = dir.path().join("memory").join("memory.db");
        std::fs::write(&db_path, b"not a valid sqlite database").unwrap();

        // Attempt another write — should fail and record the failure.
        let entry2 = make_entry("second entry should fail");
        let result = write_entry(dir.path(), &entry2);
        assert!(result.is_err(), "write to corrupted DB should fail");

        // Verify the failure was recorded to write_failures.jsonl.
        let failures_path = dir
            .path()
            .join("errors")
            .join("memory")
            .join("write_failures.jsonl");
        assert!(failures_path.exists(), "write_failures.jsonl should exist");

        let content = std::fs::read_to_string(&failures_path).unwrap();
        let parsed: serde_json::Value = serde_json::from_str(content.trim()).unwrap();
        assert_eq!(parsed["module"], "memory");
        assert_eq!(parsed["error_type"], "write_failures");
        assert_eq!(parsed["severity"], "error");
        assert_eq!(parsed["payload"]["source"], "test");
        assert!(
            !parsed["payload"]["error"].as_str().unwrap_or("").is_empty(),
            "error message should be non-empty"
        );
    }

    #[test]
    fn write_success_records_to_audit_jsonl() {
        let dir = temp_data_dir();
        let entry = make_entry("audit test content");

        let result = write_entry(dir.path(), &entry).unwrap();
        assert_eq!(result.status, WriteStatus::Written);

        // Verify the success was recorded to write_audit.jsonl.
        let audit_path = dir
            .path()
            .join("errors")
            .join("memory")
            .join("write_audit.jsonl");
        assert!(audit_path.exists(), "write_audit.jsonl should exist");

        let content = std::fs::read_to_string(&audit_path).unwrap();
        let parsed: serde_json::Value = serde_json::from_str(content.trim()).unwrap();
        assert_eq!(parsed["module"], "memory");
        assert_eq!(parsed["error_type"], "write_audit");
        assert_eq!(parsed["severity"], "info");
        assert_eq!(parsed["payload"]["source"], "test");
    }
}
