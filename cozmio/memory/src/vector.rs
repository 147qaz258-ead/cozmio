//! Vector runtime — FastEmbed-backed vector index for memory files.
//!
//! Provides SQLite-backed vector storage for packets, chunks, branches,
//! and spine. Embedding is a default runtime resource; failure never
//! prevents packet or Gold write.
//!
//! Anchor: `docs/superpowers/plans/2026-06-01-stage1-11-world-digestion-pipeline-plan.md` RP-3

use std::path::Path;

use serde::{Deserialize, Serialize};

/// Status of the vector model provider.
#[derive(Debug, Clone, Serialize, Deserialize)]
pub struct VectorModelStatus {
    pub provider: String,
    pub model: String,
    pub compiled: bool,
    pub available: bool,
    pub dimension: usize,
    pub last_checked_at: String,
}

/// A neighbor result from vector similarity search.
#[derive(Debug, Clone)]
pub struct VectorNeighbor {
    pub id: String,
    pub kind: String,
    pub path: String,
    pub similarity: f32,
}

/// Initialize the vector index SQLite database.
///
/// Creates the `memory_vectors` table and indexes if they don't exist.
pub fn init_vector_index(index_path: &Path) -> Result<(), String> {
    if let Some(parent) = index_path.parent() {
        std::fs::create_dir_all(parent).map_err(|e| format!("create vector dir failed: {e}"))?;
    }

    let conn = rusqlite::Connection::open(index_path)
        .map_err(|e| format!("open vector index failed: {e}"))?;

    conn.execute_batch(
        "CREATE TABLE IF NOT EXISTS memory_vectors (
            id TEXT PRIMARY KEY,
            kind TEXT NOT NULL,
            path TEXT NOT NULL,
            content_hash TEXT NOT NULL,
            embedding_model TEXT NOT NULL,
            embedding_dim INTEGER NOT NULL,
            embedding BLOB NOT NULL,
            created_at TEXT NOT NULL,
            embedding_signature TEXT NOT NULL DEFAULT '',
            source_mtime TEXT NOT NULL DEFAULT ''
        );
        CREATE INDEX IF NOT EXISTS idx_memory_vectors_kind
            ON memory_vectors(kind);
        CREATE INDEX IF NOT EXISTS idx_memory_vectors_hash
            ON memory_vectors(content_hash);",
    )
    .map_err(|e| format!("create vector tables failed: {e}"))?;

    // Migration: add columns to existing databases that predate RP-3+RP-4.
    add_column_if_missing(
        &conn,
        "memory_vectors",
        "embedding_signature",
        "TEXT NOT NULL DEFAULT ''",
    );
    add_column_if_missing(
        &conn,
        "memory_vectors",
        "source_mtime",
        "TEXT NOT NULL DEFAULT ''",
    );

    Ok(())
}

/// Add a column to a table if it doesn't already exist.
///
/// SQLite returns an error if the column already exists; this helper
/// silently ignores that specific error.
fn add_column_if_missing(conn: &rusqlite::Connection, table: &str, column: &str, col_type: &str) {
    let sql = format!("ALTER TABLE {} ADD COLUMN {} {}", table, column, col_type);
    let _ = conn.execute(&sql, []);
}

/// Compute embedding signature string for a provider.
///
/// Format: `provider=<provider_name>;model=<model_name>;dims=<dimension>`
fn embedding_signature(provider: &dyn crate::embed_provider::EmbeddingProvider) -> String {
    format!(
        "provider={};model={};dims={}",
        provider.provider_name(),
        provider.model_name(),
        provider.dimension()
    )
}

/// Write the model status file.
pub fn write_model_status(status_path: &Path, status: &VectorModelStatus) -> Result<(), String> {
    if let Some(parent) = status_path.parent() {
        std::fs::create_dir_all(parent).map_err(|e| format!("create vector dir failed: {e}"))?;
    }
    let json = serde_json::to_string_pretty(status)
        .map_err(|e| format!("serialize model status failed: {e}"))?;
    let tmp_path = status_path.with_extension("json.tmp");
    std::fs::write(&tmp_path, &json).map_err(|e| format!("write model status tmp failed: {e}"))?;
    std::fs::rename(&tmp_path, status_path)
        .map_err(|e| format!("rename model status failed: {e}"))?;
    Ok(())
}

/// Read the model status from disk.
pub fn read_model_status(status_path: &Path) -> Option<VectorModelStatus> {
    let data = std::fs::read_to_string(status_path).ok()?;
    serde_json::from_str(&data).ok()
}

/// Embed a text and store the vector in the index.
///
/// Returns Ok(true) if embedded and stored, Ok(false) if embedding
/// failed (non-fatal), Err on storage failure.
pub fn embed_and_store(
    index_path: &Path,
    id: &str,
    kind: &str,
    path: &str,
    content_hash: &str,
    text: &str,
    provider: &dyn crate::embed_provider::EmbeddingProvider,
    source_mtime: &str,
) -> Result<bool, String> {
    if !provider.is_available() {
        return Ok(false);
    }

    let embedding = match provider.embed(text) {
        Ok(e) => e,
        Err(e) => {
            log::warn!("[memory_vector] embed failed for {kind}/{id}: {e}");
            return Ok(false);
        }
    };

    let blob = embedding_to_blob(&embedding);
    let now = chrono::Utc::now().to_rfc3339();
    let sig = embedding_signature(provider);

    let conn = rusqlite::Connection::open(index_path)
        .map_err(|e| format!("open vector index failed: {e}"))?;

    conn.execute(
        "INSERT OR REPLACE INTO memory_vectors (id, kind, path, content_hash, embedding_model, embedding_dim, embedding, created_at, embedding_signature, source_mtime)
         VALUES (?1, ?2, ?3, ?4, ?5, ?6, ?7, ?8, ?9, ?10)",
        rusqlite::params![
            id,
            kind,
            path,
            content_hash,
            provider.model_name(),
            provider.dimension() as i64,
            blob,
            now,
            sig,
            source_mtime,
        ],
    )
    .map_err(|e| format!("insert vector failed: {e}"))?;

    Ok(true)
}

/// Find nearest neighbors of a given vector by kind.
pub fn nearest_neighbors(
    index_path: &Path,
    kind: &str,
    vector: &[f32],
    limit: usize,
) -> Result<Vec<VectorNeighbor>, String> {
    let conn = rusqlite::Connection::open(index_path)
        .map_err(|e| format!("open vector index failed: {e}"))?;

    let mut stmt = conn
        .prepare("SELECT id, kind, path, embedding FROM memory_vectors WHERE kind = ?1")
        .map_err(|e| format!("prepare query failed: {e}"))?;

    let rows = stmt
        .query_map(rusqlite::params![kind], |row| {
            Ok((
                row.get::<_, String>(0)?,
                row.get::<_, String>(1)?,
                row.get::<_, String>(2)?,
                row.get::<_, Vec<u8>>(3)?,
            ))
        })
        .map_err(|e| format!("query vectors failed: {e}"))?;

    let mut scored: Vec<VectorNeighbor> = Vec::new();
    for row in rows {
        let (id, kind, path, blob) = row.map_err(|e| format!("read row failed: {e}"))?;
        let other = blob_to_embedding(&blob);
        let sim = cosine_similarity(vector, &other);
        scored.push(VectorNeighbor {
            id,
            kind,
            path,
            similarity: sim,
        });
    }

    scored.sort_by(|a, b| {
        b.similarity
            .partial_cmp(&a.similarity)
            .unwrap_or(std::cmp::Ordering::Equal)
    });
    scored.truncate(limit);
    Ok(scored)
}

/// Find near-duplicate candidates (similarity >= 0.94).
pub fn near_duplicate_candidates(
    index_path: &Path,
    vector: &[f32],
) -> Result<Vec<VectorNeighbor>, String> {
    let conn = rusqlite::Connection::open(index_path)
        .map_err(|e| format!("open vector index failed: {e}"))?;

    let mut stmt = conn
        .prepare("SELECT id, kind, path, embedding FROM memory_vectors")
        .map_err(|e| format!("prepare query failed: {e}"))?;

    let rows = stmt
        .query_map([], |row| {
            Ok((
                row.get::<_, String>(0)?,
                row.get::<_, String>(1)?,
                row.get::<_, String>(2)?,
                row.get::<_, Vec<u8>>(3)?,
            ))
        })
        .map_err(|e| format!("query vectors failed: {e}"))?;

    let mut candidates: Vec<VectorNeighbor> = Vec::new();
    for row in rows {
        let (id, kind, path, blob) = row.map_err(|e| format!("read row failed: {e}"))?;
        let other = blob_to_embedding(&blob);
        let sim = cosine_similarity(vector, &other);
        if sim >= 0.94 {
            candidates.push(VectorNeighbor {
                id,
                kind,
                path,
                similarity: sim,
            });
        }
    }

    candidates.sort_by(|a, b| {
        b.similarity
            .partial_cmp(&a.similarity)
            .unwrap_or(std::cmp::Ordering::Equal)
    });
    Ok(candidates)
}

/// Convert embedding Vec<f32> to byte blob for SQLite storage.
fn embedding_to_blob(embedding: &[f32]) -> Vec<u8> {
    let mut blob = Vec::with_capacity(embedding.len() * 4);
    for &v in embedding {
        blob.extend_from_slice(&v.to_le_bytes());
    }
    blob
}

/// Convert byte blob back to Vec<f32>.
fn blob_to_embedding(blob: &[u8]) -> Vec<f32> {
    blob.chunks_exact(4)
        .map(|c| f32::from_le_bytes([c[0], c[1], c[2], c[3]]))
        .collect()
}

/// Compute cosine similarity between two vectors.
fn cosine_similarity(a: &[f32], b: &[f32]) -> f32 {
    if a.len() != b.len() || a.is_empty() {
        return 0.0;
    }
    let dot: f32 = a.iter().zip(b.iter()).map(|(x, y)| x * y).sum();
    let mag_a: f32 = a.iter().map(|x| x * x).sum::<f32>().sqrt();
    let mag_b: f32 = b.iter().map(|x| x * x).sum::<f32>().sqrt();
    if mag_a == 0.0 || mag_b == 0.0 {
        return 0.0;
    }
    dot / (mag_a * mag_b)
}

// ──────────────────────────────────────────────────────────────
// RP-5: Backfill Queue — scan/count/mark for re-embedding
// ──────────────────────────────────────────────────────────────

/// Reason a vector row needs re-embedding.
#[derive(Debug, Clone, PartialEq)]
pub enum BackfillReason {
    /// embedding_signature is empty (pre-migration row)
    MissingSignature,
    /// embedding_signature doesn't match current provider signature
    SignatureChanged,
}

/// A vector row that needs re-embedding.
#[derive(Debug, Clone)]
pub struct BackfillEntry {
    /// Row id (text for memory_vectors, integer-as-string for raw_world_vectors)
    pub id: String,
    /// Which table: "memory_vectors" or "raw_world_vectors"
    pub table: String,
    /// Why it needs backfill
    pub reason: BackfillReason,
    /// The content reference (path for memory_vectors, source_ref for raw_world_vectors)
    pub content_ref: String,
}

/// Scan both vector tables for rows needing backfill.
///
/// Returns entries for rows with missing or mismatched embedding signatures.
/// Does NOT modify any rows — pure read operation.
pub fn scan_backfill_queue(
    index_path: &Path,
    current_signature: &str,
) -> Result<Vec<BackfillEntry>, String> {
    let conn = rusqlite::Connection::open(index_path)
        .map_err(|e| format!("open vector index failed: {e}"))?;

    let mut entries: Vec<BackfillEntry> = Vec::new();

    // Scan memory_vectors — id is TEXT, path is the content ref.
    {
        let mut stmt = conn
            .prepare(
                "SELECT id, path, embedding_signature FROM memory_vectors
                 WHERE embedding_signature = '' OR embedding_signature != ?1",
            )
            .map_err(|e| format!("prepare backfill scan (memory_vectors) failed: {e}"))?;

        let rows = stmt
            .query_map(rusqlite::params![current_signature], |row| {
                Ok((
                    row.get::<_, String>(0)?,
                    row.get::<_, String>(1)?,
                    row.get::<_, String>(2)?,
                ))
            })
            .map_err(|e| format!("query backfill scan (memory_vectors) failed: {e}"))?;

        for row in rows {
            let (id, path, sig) = row.map_err(|e| format!("read backfill row failed: {e}"))?;
            let reason = if sig.is_empty() {
                BackfillReason::MissingSignature
            } else {
                BackfillReason::SignatureChanged
            };
            entries.push(BackfillEntry {
                id,
                table: "memory_vectors".to_string(),
                reason,
                content_ref: path,
            });
        }
    }

    // Scan raw_world_vectors — id is INTEGER, source_ref is the content ref.
    {
        let mut stmt = conn
            .prepare(
                "SELECT id, source_ref, embedding_signature FROM raw_world_vectors
                 WHERE embedding_signature = '' OR embedding_signature != ?1",
            )
            .map_err(|e| format!("prepare backfill scan (raw_world_vectors) failed: {e}"))?;

        let rows = stmt
            .query_map(rusqlite::params![current_signature], |row| {
                Ok((
                    row.get::<_, i64>(0)?,
                    row.get::<_, String>(1)?,
                    row.get::<_, String>(2)?,
                ))
            })
            .map_err(|e| format!("query backfill scan (raw_world_vectors) failed: {e}"))?;

        for row in rows {
            let (id, source_ref, sig) =
                row.map_err(|e| format!("read backfill row failed: {e}"))?;
            let reason = if sig.is_empty() {
                BackfillReason::MissingSignature
            } else {
                BackfillReason::SignatureChanged
            };
            entries.push(BackfillEntry {
                id: id.to_string(),
                table: "raw_world_vectors".to_string(),
                reason,
                content_ref: source_ref,
            });
        }
    }

    Ok(entries)
}

/// Update a row's embedding_signature after successful re-embedding.
///
/// Called after embed_and_store() or embed_raw_world_range() succeeds.
pub fn mark_backfilled(
    index_path: &Path,
    table: &str,
    id: &str,
    new_signature: &str,
) -> Result<(), String> {
    // Validate table name to prevent SQL injection.
    if table != "memory_vectors" && table != "raw_world_vectors" {
        return Err(format!("invalid table name: {table}"));
    }

    let conn = rusqlite::Connection::open(index_path)
        .map_err(|e| format!("open vector index failed: {e}"))?;

    let sql = format!(
        "UPDATE {} SET embedding_signature = ?1 WHERE id = ?2",
        table
    );
    let updated = conn
        .execute(&sql, rusqlite::params![new_signature, id])
        .map_err(|e| format!("mark_backfilled failed: {e}"))?;

    if updated == 0 {
        return Err(format!("no row found with id={id} in {table}"));
    }

    Ok(())
}

/// Count rows needing backfill without loading them all.
pub fn backfill_queue_count(index_path: &Path, current_signature: &str) -> Result<usize, String> {
    let conn = rusqlite::Connection::open(index_path)
        .map_err(|e| format!("open vector index failed: {e}"))?;

    let mem_count: i64 = conn
        .query_row(
            "SELECT COUNT(*) FROM memory_vectors
             WHERE embedding_signature = '' OR embedding_signature != ?1",
            rusqlite::params![current_signature],
            |row| row.get(0),
        )
        .map_err(|e| format!("count backfill (memory_vectors) failed: {e}"))?;

    let raw_count: i64 = conn
        .query_row(
            "SELECT COUNT(*) FROM raw_world_vectors
             WHERE embedding_signature = '' OR embedding_signature != ?1",
            rusqlite::params![current_signature],
            |row| row.get(0),
        )
        .map_err(|e| format!("count backfill (raw_world_vectors) failed: {e}"))?;

    Ok((mem_count + raw_count) as usize)
}

// ──────────────────────────────────────────────────────────────
// RP-6: Raw World Vector Index (before Gold chunks exist)
// ──────────────────────────────────────────────────────────────

/// A neighbor result from raw world vector search.
#[derive(Debug, Clone)]
pub struct RawWorldNeighbor {
    pub source_ref: String,
    pub start_ms: i64,
    pub end_ms: i64,
    pub content_hash: String,
    pub similarity: f32,
}

/// Initialize the raw_world_vectors table in the vector index database.
pub fn init_raw_world_vectors(index_path: &Path) -> Result<(), String> {
    let conn = rusqlite::Connection::open(index_path)
        .map_err(|e| format!("open vector index failed: {e}"))?;

    conn.execute_batch(
        "CREATE TABLE IF NOT EXISTS raw_world_vectors (
            id INTEGER PRIMARY KEY AUTOINCREMENT,
            source_ref TEXT NOT NULL,
            db_path TEXT NOT NULL,
            start_ms INTEGER NOT NULL,
            end_ms INTEGER NOT NULL,
            content_hash TEXT NOT NULL,
            embedding_provider TEXT NOT NULL,
            embedding_model TEXT NOT NULL,
            embedding_dim INTEGER NOT NULL,
            vector_blob BLOB NOT NULL,
            created_at TEXT NOT NULL,
            embedding_signature TEXT NOT NULL DEFAULT '',
            source_mtime TEXT NOT NULL DEFAULT ''
        );
        CREATE INDEX IF NOT EXISTS idx_raw_world_vectors_ref
            ON raw_world_vectors(source_ref);
        CREATE INDEX IF NOT EXISTS idx_raw_world_vectors_hash
            ON raw_world_vectors(content_hash);
        CREATE INDEX IF NOT EXISTS idx_raw_world_vectors_time
            ON raw_world_vectors(start_ms, end_ms);",
    )
    .map_err(|e| format!("create raw_world_vectors table failed: {e}"))?;

    // Migration: add columns to existing databases that predate RP-3+RP-6.
    add_column_if_missing(
        &conn,
        "raw_world_vectors",
        "embedding_signature",
        "TEXT NOT NULL DEFAULT ''",
    );
    add_column_if_missing(
        &conn,
        "raw_world_vectors",
        "source_mtime",
        "TEXT NOT NULL DEFAULT ''",
    );

    Ok(())
}

/// Embed a screen-memory range and store in raw_world_vectors.
///
/// Returns Ok(true) if embedded and stored, Ok(false) if embedding
/// failed (non-fatal), Err on storage failure.
pub fn embed_raw_world_range(
    index_path: &Path,
    source_ref: &str,
    db_path: &str,
    start_ms: i64,
    end_ms: i64,
    content_hash: &str,
    text: &str,
    provider: &dyn crate::embed_provider::EmbeddingProvider,
    source_mtime: &str,
) -> Result<bool, String> {
    if !provider.is_available() {
        return Ok(false);
    }

    let embedding = match provider.embed(text) {
        Ok(e) => e,
        Err(e) => {
            log::warn!("[raw_world_vector] embed failed for {source_ref}: {e}");
            return Ok(false);
        }
    };

    let blob = embedding_to_blob(&embedding);
    let now = chrono::Utc::now().to_rfc3339();
    let sig = embedding_signature(provider);

    let conn = rusqlite::Connection::open(index_path)
        .map_err(|e| format!("open vector index failed: {e}"))?;

    conn.execute(
        "INSERT INTO raw_world_vectors (source_ref, db_path, start_ms, end_ms, content_hash, embedding_provider, embedding_model, embedding_dim, vector_blob, created_at, embedding_signature, source_mtime)
         VALUES (?1, ?2, ?3, ?4, ?5, ?6, ?7, ?8, ?9, ?10, ?11, ?12)",
        rusqlite::params![
            source_ref,
            db_path,
            start_ms,
            end_ms,
            content_hash,
            provider.provider_name(),   // ?6 embedding_provider
            provider.model_name(),      // ?7 embedding_model
            provider.dimension() as i64, // ?8 embedding_dim
            blob,                       // ?9 vector_blob
            now,                        // ?10 created_at
            sig,                        // ?11 embedding_signature
            source_mtime,              // ?12 source_mtime
        ],
    )
    .map_err(|e| format!("insert raw_world_vector failed: {e}"))?;

    Ok(true)
}

/// Find nearest neighbors in raw_world_vectors.
pub fn raw_world_nearest_neighbors(
    index_path: &Path,
    vector: &[f32],
    limit: usize,
) -> Result<Vec<RawWorldNeighbor>, String> {
    let conn = rusqlite::Connection::open(index_path)
        .map_err(|e| format!("open vector index failed: {e}"))?;

    let mut stmt = conn
        .prepare(
            "SELECT source_ref, start_ms, end_ms, content_hash, vector_blob FROM raw_world_vectors",
        )
        .map_err(|e| format!("prepare query failed: {e}"))?;

    let rows = stmt
        .query_map([], |row| {
            Ok((
                row.get::<_, String>(0)?,
                row.get::<_, i64>(1)?,
                row.get::<_, i64>(2)?,
                row.get::<_, String>(3)?,
                row.get::<_, Vec<u8>>(4)?,
            ))
        })
        .map_err(|e| format!("query raw_world_vectors failed: {e}"))?;

    let mut scored: Vec<RawWorldNeighbor> = Vec::new();
    for row in rows {
        let (source_ref, start_ms, end_ms, content_hash, blob) =
            row.map_err(|e| format!("read row failed: {e}"))?;
        let other = blob_to_embedding(&blob);
        let sim = cosine_similarity(vector, &other);
        scored.push(RawWorldNeighbor {
            source_ref,
            start_ms,
            end_ms,
            content_hash,
            similarity: sim,
        });
    }

    scored.sort_by(|a, b| {
        b.similarity
            .partial_cmp(&a.similarity)
            .unwrap_or(std::cmp::Ordering::Equal)
    });
    scored.truncate(limit);
    Ok(scored)
}

/// Check if a raw_world_vector already exists for a given source_ref + content_hash.
pub fn raw_world_vector_exists(
    index_path: &Path,
    source_ref: &str,
    content_hash: &str,
) -> Result<bool, String> {
    let conn = rusqlite::Connection::open(index_path)
        .map_err(|e| format!("open vector index failed: {e}"))?;

    let count: i64 = conn
        .query_row(
            "SELECT COUNT(*) FROM raw_world_vectors WHERE source_ref = ?1 AND content_hash = ?2",
            rusqlite::params![source_ref, content_hash],
            |row| row.get(0),
        )
        .map_err(|e| format!("query raw_world_vectors failed: {e}"))?;

    Ok(count > 0)
}

/// Embed recent screen-memory ranges into raw_world_vectors.
///
/// Called from bootstrap to ensure raw world vectors exist before Gold chunks.
/// Reads the last `lookback_hours` of screen memory and embeds hourly ranges
/// that don't already have vectors.
pub fn embed_recent_screen_memory_ranges(
    _index_path: &Path,
    _db_path: &Path,
    _lookback_hours: i64,
    _provider: &dyn crate::embed_provider::EmbeddingProvider,
) -> Result<usize, String> {
    // TODO: use trait-based ScreenMemoryReader from core (cyclic dep fix)
    // Requires cozmio_perception::storage::reader::ScreenMemoryReader
    Err("untranslated: embed_recent_screen_memory_ranges not yet ported".into())
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn init_vector_index_creates_table() {
        let dir = tempfile::tempdir().unwrap();
        let index_path = dir.path().join("vector").join("index.sqlite");
        init_vector_index(&index_path).unwrap();
        assert!(index_path.exists());
    }

    #[test]
    fn write_and_read_model_status_roundtrip() {
        let dir = tempfile::tempdir().unwrap();
        let status_path = dir.path().join("model_status.json");
        let status = VectorModelStatus {
            provider: "fastembed".to_string(),
            model: "fastembed-default".to_string(),
            compiled: true,
            available: true,
            dimension: 384,
            last_checked_at: "2026-06-01T00:00:00Z".to_string(),
        };
        write_model_status(&status_path, &status).unwrap();
        let loaded = read_model_status(&status_path).unwrap();
        assert_eq!(loaded.provider, "fastembed");
        assert_eq!(loaded.dimension, 384);
    }

    #[test]
    fn embedding_blob_roundtrip() {
        let original = vec![1.0f32, 0.5, -0.3, 0.0, 2.5];
        let blob = embedding_to_blob(&original);
        let restored = blob_to_embedding(&blob);
        assert_eq!(original.len(), restored.len());
        for (a, b) in original.iter().zip(restored.iter()) {
            assert!((a - b).abs() < 1e-6);
        }
    }

    #[test]
    fn cosine_similarity_identical_vectors() {
        let v = vec![1.0, 0.0, 0.0];
        assert!((cosine_similarity(&v, &v) - 1.0).abs() < 1e-6);
    }

    #[test]
    fn cosine_similarity_orthogonal_vectors() {
        let a = vec![1.0, 0.0, 0.0];
        let b = vec![0.0, 1.0, 0.0];
        assert!((cosine_similarity(&a, &b)).abs() < 1e-6);
    }

    #[test]
    fn cosine_similarity_empty_vectors() {
        let a: Vec<f32> = vec![];
        let b: Vec<f32> = vec![];
        assert_eq!(cosine_similarity(&a, &b), 0.0);
    }

    #[test]
    fn nearest_neighbors_returns_empty_on_empty_index() {
        let dir = tempfile::tempdir().unwrap();
        let index_path = dir.path().join("vector").join("index.sqlite");
        init_vector_index(&index_path).unwrap();
        let result = nearest_neighbors(&index_path, "chunk", &[1.0, 0.0, 0.0], 5).unwrap();
        assert!(result.is_empty());
    }

    #[test]
    fn near_duplicate_candidates_returns_empty_on_empty_index() {
        let dir = tempfile::tempdir().unwrap();
        let index_path = dir.path().join("vector").join("index.sqlite");
        init_vector_index(&index_path).unwrap();
        let result = near_duplicate_candidates(&index_path, &[1.0, 0.0, 0.0]).unwrap();
        assert!(result.is_empty());
    }

    #[test]
    fn embed_and_store_skips_when_unavailable() {
        let dir = tempfile::tempdir().unwrap();
        let index_path = dir.path().join("vector").join("index.sqlite");
        init_vector_index(&index_path).unwrap();

        let provider =
            crate::embed_provider::create_provider(crate::embed_provider::ProviderType::Disabled)
                .unwrap();
        let result = embed_and_store(
            &index_path,
            "test-1",
            "chunk",
            "chunks/test.md",
            "abc123",
            "test content",
            provider.as_ref(),
            "none",
        )
        .unwrap();
        assert!(!result); // should be false because provider is disabled
    }

    #[test]
    fn embed_raw_world_range_insert_succeeds() {
        let dir = tempfile::tempdir().unwrap();
        let index_path = dir.path().join("vector").join("index.sqlite");
        init_raw_world_vectors(&index_path).unwrap();

        let provider =
            crate::embed_provider::create_provider(crate::embed_provider::ProviderType::Mock)
                .unwrap();

        let result = embed_raw_world_range(
            &index_path,
            "screen_memory:range:1000:2000",
            "/tmp/test.db",
            1000,
            2000,
            "hash_abc",
            "test embedding text",
            provider.as_ref(),
            "none",
        )
        .unwrap();
        assert!(result);

        // Verify row count
        let conn = rusqlite::Connection::open(&index_path).unwrap();
        let count: i64 = conn
            .query_row("SELECT COUNT(*) FROM raw_world_vectors", [], |row| {
                row.get(0)
            })
            .unwrap();
        assert_eq!(count, 1);

        // Verify embedding_provider and embedding_model values
        let (embedding_provider, embedding_model): (String, String) = conn
            .query_row(
                "SELECT embedding_provider, embedding_model FROM raw_world_vectors LIMIT 1",
                [],
                |row| Ok((row.get(0)?, row.get(1)?)),
            )
            .unwrap();
        assert_eq!(embedding_provider, "mock");
        assert_eq!(embedding_model, "mock");
    }

    #[test]
    fn embedding_signature_is_populated() {
        let dir = tempfile::tempdir().unwrap();
        let index_path = dir.path().join("vector").join("index.sqlite");
        init_vector_index(&index_path).unwrap();

        let provider =
            crate::embed_provider::create_provider(crate::embed_provider::ProviderType::Mock)
                .unwrap();

        let result = embed_and_store(
            &index_path,
            "test-sig-1",
            "chunk",
            "chunks/test.md",
            "hash_sig",
            "test content for signature",
            provider.as_ref(),
            "2026-06-08T10:00:00Z",
        )
        .unwrap();
        assert!(result);

        let conn = rusqlite::Connection::open(&index_path).unwrap();
        let (sig, source_mtime): (String, String) = conn
            .query_row(
                "SELECT embedding_signature, source_mtime FROM memory_vectors WHERE id = 'test-sig-1'",
                [],
                |row| Ok((row.get(0)?, row.get(1)?)),
            )
            .unwrap();
        assert!(!sig.is_empty(), "embedding_signature must be non-empty");
        assert!(sig.contains("model="), "signature must contain model= key");
        assert!(sig.contains("dims="), "signature must contain dims= key");
        assert_eq!(source_mtime, "2026-06-08T10:00:00Z");
    }

    #[test]
    fn raw_world_embedding_signature_is_populated() {
        let dir = tempfile::tempdir().unwrap();
        let index_path = dir.path().join("vector").join("index.sqlite");
        init_raw_world_vectors(&index_path).unwrap();

        let provider =
            crate::embed_provider::create_provider(crate::embed_provider::ProviderType::Mock)
                .unwrap();

        let result = embed_raw_world_range(
            &index_path,
            "screen_memory:range:3000:4000",
            "/tmp/test.db",
            3000,
            4000,
            "hash_sig_raw",
            "test embedding text for signature",
            provider.as_ref(),
            "none",
        )
        .unwrap();
        assert!(result);

        let conn = rusqlite::Connection::open(&index_path).unwrap();
        let sig: String = conn
            .query_row(
                "SELECT embedding_signature FROM raw_world_vectors LIMIT 1",
                [],
                |row| row.get(0),
            )
            .unwrap();
        assert!(!sig.is_empty(), "embedding_signature must be non-empty");
        assert!(sig.contains("model="), "signature must contain model= key");
        assert!(sig.contains("dims="), "signature must contain dims= key");
    }

    #[test]
    fn schema_migration_adds_columns_to_memory_vectors() {
        let dir = tempfile::tempdir().unwrap();
        let index_path = dir.path().join("vector").join("index.sqlite");

        // Create table without the new columns (simulating pre-RP-3 schema).
        {
            let conn = rusqlite::Connection::open(&index_path).unwrap();
            conn.execute_batch(
                "CREATE TABLE IF NOT EXISTS memory_vectors (
                    id TEXT PRIMARY KEY,
                    kind TEXT NOT NULL,
                    path TEXT NOT NULL,
                    content_hash TEXT NOT NULL,
                    embedding_model TEXT NOT NULL,
                    embedding_dim INTEGER NOT NULL,
                    embedding BLOB NOT NULL,
                    created_at TEXT NOT NULL
                );",
            )
            .unwrap();
        }

        // Run init to trigger migration.
        init_vector_index(&index_path).unwrap();

        // Verify columns exist.
        let conn = rusqlite::Connection::open(&index_path).unwrap();
        let mut stmt = conn.prepare("PRAGMA table_info(memory_vectors)").unwrap();
        let columns: Vec<String> = stmt
            .query_map([], |row| row.get::<_, String>(1))
            .unwrap()
            .filter_map(|r| r.ok())
            .collect();

        assert!(
            columns.contains(&"embedding_signature".to_string()),
            "embedding_signature column must exist"
        );
        assert!(
            columns.contains(&"source_mtime".to_string()),
            "source_mtime column must exist"
        );
    }

    #[test]
    fn schema_migration_adds_columns_to_raw_world_vectors() {
        let dir = tempfile::tempdir().unwrap();
        let index_path = dir.path().join("vector").join("index.sqlite");

        // Create table without the new column (simulating pre-RP-3 schema).
        {
            let conn = rusqlite::Connection::open(&index_path).unwrap();
            conn.execute_batch(
                "CREATE TABLE IF NOT EXISTS raw_world_vectors (
                    id INTEGER PRIMARY KEY AUTOINCREMENT,
                    source_ref TEXT NOT NULL,
                    db_path TEXT NOT NULL,
                    start_ms INTEGER NOT NULL,
                    end_ms INTEGER NOT NULL,
                    content_hash TEXT NOT NULL,
                    embedding_provider TEXT NOT NULL,
                    embedding_model TEXT NOT NULL,
                    embedding_dim INTEGER NOT NULL,
                    vector_blob BLOB NOT NULL,
                    created_at TEXT NOT NULL
                );",
            )
            .unwrap();
        }

        // Run init to trigger migration.
        init_raw_world_vectors(&index_path).unwrap();

        // Verify column exists.
        let conn = rusqlite::Connection::open(&index_path).unwrap();
        let mut stmt = conn
            .prepare("PRAGMA table_info(raw_world_vectors)")
            .unwrap();
        let columns: Vec<String> = stmt
            .query_map([], |row| row.get::<_, String>(1))
            .unwrap()
            .filter_map(|r| r.ok())
            .collect();

        assert!(
            columns.contains(&"embedding_signature".to_string()),
            "embedding_signature column must exist"
        );
        assert!(
            columns.contains(&"source_mtime".to_string()),
            "source_mtime column must exist"
        );
    }

    // ── RP-5: Backfill queue tests ──────────────────────────

    #[test]
    fn scan_backfill_queue_finds_missing_signature() {
        let dir = tempfile::tempdir().unwrap();
        let index_path = dir.path().join("vector").join("index.sqlite");
        init_vector_index(&index_path).unwrap();
        init_raw_world_vectors(&index_path).unwrap();

        // Insert a row with empty embedding_signature (pre-migration style).
        let conn = rusqlite::Connection::open(&index_path).unwrap();
        conn.execute(
            "INSERT INTO memory_vectors (id, kind, path, content_hash, embedding_model, embedding_dim, embedding, created_at, embedding_signature, source_mtime)
             VALUES ('test-1', 'chunk', 'chunks/test.md', 'hash1', 'model1', 3, X'0000803F0000003FCDCC4C3E', '2026-06-08T00:00:00Z', '', '')",
            [],
        ).unwrap();

        let current_sig = "provider=fastembed;model=default;dims=384";
        let entries = scan_backfill_queue(&index_path, current_sig).unwrap();
        assert_eq!(entries.len(), 1);
        assert_eq!(entries[0].id, "test-1");
        assert_eq!(entries[0].table, "memory_vectors");
        assert_eq!(entries[0].reason, BackfillReason::MissingSignature);
        assert_eq!(entries[0].content_ref, "chunks/test.md");
    }

    #[test]
    fn scan_backfill_queue_finds_changed_signature() {
        let dir = tempfile::tempdir().unwrap();
        let index_path = dir.path().join("vector").join("index.sqlite");
        init_vector_index(&index_path).unwrap();
        init_raw_world_vectors(&index_path).unwrap();

        let old_sig = "provider=fastembed;model=old-model;dims=128";
        let conn = rusqlite::Connection::open(&index_path).unwrap();
        conn.execute(
            "INSERT INTO memory_vectors (id, kind, path, content_hash, embedding_model, embedding_dim, embedding, created_at, embedding_signature, source_mtime)
             VALUES ('test-2', 'chunk', 'chunks/other.md', 'hash2', 'old-model', 3, X'0000803F0000003FCDCC4C3E', '2026-06-08T00:00:00Z', ?1, '')",
            rusqlite::params![old_sig],
        ).unwrap();

        // Also insert a raw_world_vectors row with mismatched signature.
        conn.execute(
            "INSERT INTO raw_world_vectors (source_ref, db_path, start_ms, end_ms, content_hash, embedding_provider, embedding_model, embedding_dim, vector_blob, created_at, embedding_signature, source_mtime)
             VALUES ('screen_memory:range:1000:2000', '/tmp/test.db', 1000, 2000, 'hash3', 'old', 'old-model', 3, X'0000803F0000003FCDCC4C3E', '2026-06-08T00:00:00Z', ?1, '')",
            rusqlite::params![old_sig],
        ).unwrap();

        let current_sig = "provider=fastembed;model=default;dims=384";
        let entries = scan_backfill_queue(&index_path, current_sig).unwrap();
        assert_eq!(entries.len(), 2);

        let mem_entry = entries
            .iter()
            .find(|e| e.table == "memory_vectors")
            .unwrap();
        assert_eq!(mem_entry.reason, BackfillReason::SignatureChanged);

        let raw_entry = entries
            .iter()
            .find(|e| e.table == "raw_world_vectors")
            .unwrap();
        assert_eq!(raw_entry.reason, BackfillReason::SignatureChanged);
        assert_eq!(raw_entry.content_ref, "screen_memory:range:1000:2000");
    }

    #[test]
    fn scan_backfill_queue_empty_when_all_match() {
        let dir = tempfile::tempdir().unwrap();
        let index_path = dir.path().join("vector").join("index.sqlite");
        init_vector_index(&index_path).unwrap();
        init_raw_world_vectors(&index_path).unwrap();

        let provider =
            crate::embed_provider::create_provider(crate::embed_provider::ProviderType::Mock)
                .unwrap();

        // Insert rows that use the current provider signature.
        embed_and_store(
            &index_path,
            "test-match-1",
            "chunk",
            "chunks/match.md",
            "hash_match",
            "test content",
            provider.as_ref(),
            "none",
        )
        .unwrap();

        embed_raw_world_range(
            &index_path,
            "screen_memory:range:5000:6000",
            "/tmp/test.db",
            5000,
            6000,
            "hash_match_raw",
            "test raw content",
            provider.as_ref(),
            "none",
        )
        .unwrap();

        let current_sig = super::embedding_signature(provider.as_ref());
        let entries = scan_backfill_queue(&index_path, &current_sig).unwrap();
        assert!(
            entries.is_empty(),
            "expected no backfill entries when all match, got {}",
            entries.len()
        );
    }

    #[test]
    fn mark_backfilled_updates_signature() {
        let dir = tempfile::tempdir().unwrap();
        let index_path = dir.path().join("vector").join("index.sqlite");
        init_vector_index(&index_path).unwrap();
        init_raw_world_vectors(&index_path).unwrap();

        // Insert a memory_vectors row with empty signature.
        let conn = rusqlite::Connection::open(&index_path).unwrap();
        conn.execute(
            "INSERT INTO memory_vectors (id, kind, path, content_hash, embedding_model, embedding_dim, embedding, created_at, embedding_signature, source_mtime)
             VALUES ('mark-1', 'chunk', 'chunks/mark.md', 'hash_mark', 'model1', 3, X'0000803F0000003FCDCC4C3E', '2026-06-08T00:00:00Z', '', '')",
            [],
        ).unwrap();

        let new_sig = "provider=new;model=new-model;dims=384";
        mark_backfilled(&index_path, "memory_vectors", "mark-1", new_sig).unwrap();

        let stored_sig: String = conn
            .query_row(
                "SELECT embedding_signature FROM memory_vectors WHERE id = 'mark-1'",
                [],
                |row| row.get(0),
            )
            .unwrap();
        assert_eq!(stored_sig, new_sig);
    }

    #[test]
    fn mark_backfilled_rejects_invalid_table() {
        let dir = tempfile::tempdir().unwrap();
        let index_path = dir.path().join("vector").join("index.sqlite");
        init_vector_index(&index_path).unwrap();

        let result = mark_backfilled(&index_path, "DROP TABLE students;", "1", "sig");
        assert!(result.is_err());
        assert!(result.unwrap_err().contains("invalid table name"));
    }

    #[test]
    fn backfill_queue_count_correct() {
        let dir = tempfile::tempdir().unwrap();
        let index_path = dir.path().join("vector").join("index.sqlite");
        init_vector_index(&index_path).unwrap();
        init_raw_world_vectors(&index_path).unwrap();

        let conn = rusqlite::Connection::open(&index_path).unwrap();

        let current_sig = "provider=fastembed;model=default;dims=384";
        let old_sig = "provider=fastembed;model=old;dims=128";

        // memory_vectors: 2 rows with empty sig, 1 with old sig, 1 with current sig.
        conn.execute(
            "INSERT INTO memory_vectors (id, kind, path, content_hash, embedding_model, embedding_dim, embedding, created_at, embedding_signature, source_mtime)
             VALUES ('mc-1', 'chunk', 'p1', 'h1', 'm', 3, X'0000803F0000003FCDCC4C3E', '2026-06-08T00:00:00Z', '', '')",
            [],
        ).unwrap();
        conn.execute(
            "INSERT INTO memory_vectors (id, kind, path, content_hash, embedding_model, embedding_dim, embedding, created_at, embedding_signature, source_mtime)
             VALUES ('mc-2', 'chunk', 'p2', 'h2', 'm', 3, X'0000803F0000003FCDCC4C3E', '2026-06-08T00:00:00Z', '', '')",
            [],
        ).unwrap();
        conn.execute(
            "INSERT INTO memory_vectors (id, kind, path, content_hash, embedding_model, embedding_dim, embedding, created_at, embedding_signature, source_mtime)
             VALUES ('mc-3', 'chunk', 'p3', 'h3', 'm', 3, X'0000803F0000003FCDCC4C3E', '2026-06-08T00:00:00Z', ?1, '')",
            rusqlite::params![old_sig],
        ).unwrap();
        conn.execute(
            "INSERT INTO memory_vectors (id, kind, path, content_hash, embedding_model, embedding_dim, embedding, created_at, embedding_signature, source_mtime)
             VALUES ('mc-4', 'chunk', 'p4', 'h4', 'm', 3, X'0000803F0000003FCDCC4C3E', '2026-06-08T00:00:00Z', ?1, '')",
            rusqlite::params![current_sig],
        ).unwrap();

        // raw_world_vectors: 1 with empty sig, 1 with current sig.
        conn.execute(
            "INSERT INTO raw_world_vectors (source_ref, db_path, start_ms, end_ms, content_hash, embedding_provider, embedding_model, embedding_dim, vector_blob, created_at, embedding_signature, source_mtime)
             VALUES ('rw-1', '/tmp/db', 0, 1000, 'rh1', 'p', 'm', 3, X'0000803F0000003FCDCC4C3E', '2026-06-08T00:00:00Z', '', '')",
            [],
        ).unwrap();
        conn.execute(
            "INSERT INTO raw_world_vectors (source_ref, db_path, start_ms, end_ms, content_hash, embedding_provider, embedding_model, embedding_dim, vector_blob, created_at, embedding_signature, source_mtime)
             VALUES ('rw-2', '/tmp/db', 1000, 2000, 'rh2', 'p', 'm', 3, X'0000803F0000003FCDCC4C3E', '2026-06-08T00:00:00Z', ?1, '')",
            rusqlite::params![current_sig],
        ).unwrap();

        // memory_vectors: 2 (empty) + 1 (old) = 3 needing backfill
        // raw_world_vectors: 1 (empty) = 1 needing backfill
        // Total: 4
        let count = backfill_queue_count(&index_path, current_sig).unwrap();
        assert_eq!(count, 4, "expected 4 rows needing backfill");
    }
}
