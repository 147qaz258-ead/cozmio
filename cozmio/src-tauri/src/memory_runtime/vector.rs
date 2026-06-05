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
        std::fs::create_dir_all(parent)
            .map_err(|e| format!("create vector dir failed: {e}"))?;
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
            created_at TEXT NOT NULL
        );
        CREATE INDEX IF NOT EXISTS idx_memory_vectors_kind
            ON memory_vectors(kind);
        CREATE INDEX IF NOT EXISTS idx_memory_vectors_hash
            ON memory_vectors(content_hash);",
    )
    .map_err(|e| format!("create vector tables failed: {e}"))?;

    Ok(())
}

/// Write the model status file.
pub fn write_model_status(status_path: &Path, status: &VectorModelStatus) -> Result<(), String> {
    if let Some(parent) = status_path.parent() {
        std::fs::create_dir_all(parent)
            .map_err(|e| format!("create vector dir failed: {e}"))?;
    }
    let json = serde_json::to_string_pretty(status)
        .map_err(|e| format!("serialize model status failed: {e}"))?;
    let tmp_path = status_path.with_extension("json.tmp");
    std::fs::write(&tmp_path, &json)
        .map_err(|e| format!("write model status tmp failed: {e}"))?;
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
    provider: &dyn cozmio_memory::embed_provider::EmbeddingProvider,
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

    let conn = rusqlite::Connection::open(index_path)
        .map_err(|e| format!("open vector index failed: {e}"))?;

    conn.execute(
        "INSERT OR REPLACE INTO memory_vectors (id, kind, path, content_hash, embedding_model, embedding_dim, embedding, created_at)
         VALUES (?1, ?2, ?3, ?4, ?5, ?6, ?7, ?8)",
        rusqlite::params![
            id,
            kind,
            path,
            content_hash,
            provider.model_name(),
            provider.dimension() as i64,
            blob,
            now,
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

    scored.sort_by(|a, b| b.similarity.partial_cmp(&a.similarity).unwrap_or(std::cmp::Ordering::Equal));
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

    candidates.sort_by(|a, b| b.similarity.partial_cmp(&a.similarity).unwrap_or(std::cmp::Ordering::Equal));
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
            created_at TEXT NOT NULL
        );
        CREATE INDEX IF NOT EXISTS idx_raw_world_vectors_ref
            ON raw_world_vectors(source_ref);
        CREATE INDEX IF NOT EXISTS idx_raw_world_vectors_hash
            ON raw_world_vectors(content_hash);
        CREATE INDEX IF NOT EXISTS idx_raw_world_vectors_time
            ON raw_world_vectors(start_ms, end_ms);",
    )
    .map_err(|e| format!("create raw_world_vectors table failed: {e}"))?;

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
    provider: &dyn cozmio_memory::embed_provider::EmbeddingProvider,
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

    let conn = rusqlite::Connection::open(index_path)
        .map_err(|e| format!("open vector index failed: {e}"))?;

    conn.execute(
        "INSERT INTO raw_world_vectors (source_ref, db_path, start_ms, end_ms, content_hash, embedding_provider, embedding_model, embedding_dim, vector_blob, created_at)
         VALUES (?1, ?2, ?3, ?4, ?5, ?6, ?7, ?8, ?9, ?10)",
        rusqlite::params![
            source_ref,
            db_path,
            start_ms,
            end_ms,
            content_hash,
            provider.model_name(),
            provider.dimension() as i64,
            blob,
            now,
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
        .prepare("SELECT source_ref, start_ms, end_ms, content_hash, vector_blob FROM raw_world_vectors")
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
    index_path: &Path,
    db_path: &Path,
    lookback_hours: i64,
    provider: &dyn cozmio_memory::embed_provider::EmbeddingProvider,
) -> Result<usize, String> {
    use crate::screen_memory::storage::reader::ScreenMemoryReader;

    if !provider.is_available() {
        log::info!("[raw_world_vector] provider not available, skipping embed");
        return Ok(0);
    }

    let reader = ScreenMemoryReader::new(db_path);
    let now_ms = chrono::Utc::now().timestamp_millis();
    let from_ms = now_ms - lookback_hours * 3_600_000;

    let buckets = reader
        .hourly_frame_summary(from_ms, now_ms)
        .map_err(|e| format!("hourly_frame_summary failed: {e}"))?;

    let mut embedded = 0;
    for bucket in &buckets {
        let source_ref = format!(
            "screen_memory:range:{}:{}",
            bucket.start_ms, bucket.end_ms
        );

        // Build embedding text from bucket metadata + OCR char count.
        let text = format!(
            "range={:02}:00-{:02}:59 frames={} segments={} ocr_chars={} first={} last={}",
            bucket.hour,
            bucket.hour,
            bucket.frame_count,
            bucket.segment_count,
            bucket.ocr_char_count,
            bucket.first_frame_id,
            bucket.last_frame_id,
        );

        let hash = super::packet::content_hash(&text);

        // Skip if already embedded.
        if raw_world_vector_exists(index_path, &source_ref, &hash).unwrap_or(false) {
            continue;
        }

        match embed_raw_world_range(
            index_path,
            &source_ref,
            &db_path.to_string_lossy(),
            bucket.start_ms,
            bucket.end_ms,
            &hash,
            &text,
            provider,
        ) {
            Ok(true) => {
                embedded += 1;
                log::debug!("[raw_world_vector] embedded {}", source_ref);
            }
            Ok(false) => {
                log::debug!("[raw_world_vector] embed skipped for {}", source_ref);
            }
            Err(e) => {
                log::warn!("[raw_world_vector] embed failed for {}: {}", source_ref, e);
            }
        }
    }

    Ok(embedded)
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

        let provider = cozmio_memory::embed_provider::create_provider(
            cozmio_memory::embed_provider::ProviderType::Disabled,
        )
        .unwrap();
        let result = embed_and_store(
            &index_path,
            "test-1",
            "chunk",
            "chunks/test.md",
            "abc123",
            "test content",
            provider.as_ref(),
        )
        .unwrap();
        assert!(!result); // should be false because provider is disabled
    }
}
