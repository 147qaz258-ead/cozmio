use std::path::Path;

use rusqlite::Connection;

pub struct ChunkVectorNeighbor {
    pub id: String,
    pub path: String,
    pub similarity: f32,
}

pub struct RawWorldVectorNeighbor {
    pub source_ref: String,
    pub start_ms: i64,
    pub end_ms: i64,
    pub similarity: f32,
}

pub fn nearest_chunk_neighbors(
    vector_db_path: &Path,
    query_embedding: &[f32],
    limit: usize,
) -> Result<Vec<ChunkVectorNeighbor>, String> {
    let conn =
        Connection::open(vector_db_path).map_err(|e| format!("open vector index failed: {e}"))?;

    let mut stmt = conn
        .prepare("SELECT id, path, embedding FROM memory_vectors WHERE kind = ?1")
        .map_err(|e| format!("prepare query failed: {e}"))?;

    let rows = stmt
        .query_map(["chunk"], |row| {
            Ok((
                row.get::<_, String>(0)?,
                row.get::<_, String>(1)?,
                row.get::<_, Vec<u8>>(2)?,
            ))
        })
        .map_err(|e| format!("query vectors failed: {e}"))?;

    let mut scored = Vec::new();
    for row in rows {
        let (id, path, blob) = row.map_err(|e| format!("read row failed: {e}"))?;
        scored.push(ChunkVectorNeighbor {
            id,
            path,
            similarity: cosine_similarity(query_embedding, &blob_to_embedding(&blob)),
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

pub fn nearest_raw_world_neighbors(
    vector_db_path: &Path,
    query_embedding: &[f32],
    limit: usize,
) -> Result<Vec<RawWorldVectorNeighbor>, String> {
    let conn =
        Connection::open(vector_db_path).map_err(|e| format!("open vector index failed: {e}"))?;

    let mut stmt = conn
        .prepare("SELECT source_ref, start_ms, end_ms, vector_blob FROM raw_world_vectors")
        .map_err(|e| format!("prepare query failed: {e}"))?;

    let rows = stmt
        .query_map([], |row| {
            Ok((
                row.get::<_, String>(0)?,
                row.get::<_, i64>(1)?,
                row.get::<_, i64>(2)?,
                row.get::<_, Vec<u8>>(3)?,
            ))
        })
        .map_err(|e| format!("query raw_world_vectors failed: {e}"))?;

    let mut scored = Vec::new();
    for row in rows {
        let (source_ref, start_ms, end_ms, blob) =
            row.map_err(|e| format!("read row failed: {e}"))?;
        scored.push(RawWorldVectorNeighbor {
            source_ref,
            start_ms,
            end_ms,
            similarity: cosine_similarity(query_embedding, &blob_to_embedding(&blob)),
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

#[cfg(test)]
pub fn init_memory_vector_index(vector_db_path: &Path) -> Result<(), String> {
    if let Some(parent) = vector_db_path.parent() {
        std::fs::create_dir_all(parent).map_err(|e| format!("create vector dir failed: {e}"))?;
    }
    let conn =
        Connection::open(vector_db_path).map_err(|e| format!("open vector index failed: {e}"))?;
    conn.execute_batch(
        "CREATE TABLE IF NOT EXISTS memory_vectors (
            id TEXT PRIMARY KEY,
            kind TEXT NOT NULL,
            path TEXT NOT NULL,
            embedding BLOB NOT NULL
        );",
    )
    .map_err(|e| format!("create vector tables failed: {e}"))
}

#[cfg(test)]
pub fn init_raw_world_vector_index(vector_db_path: &Path) -> Result<(), String> {
    if let Some(parent) = vector_db_path.parent() {
        std::fs::create_dir_all(parent).map_err(|e| format!("create vector dir failed: {e}"))?;
    }
    let conn =
        Connection::open(vector_db_path).map_err(|e| format!("open vector index failed: {e}"))?;
    conn.execute_batch(
        "CREATE TABLE IF NOT EXISTS raw_world_vectors (
            source_ref TEXT NOT NULL,
            start_ms INTEGER NOT NULL,
            end_ms INTEGER NOT NULL,
            vector_blob BLOB NOT NULL
        );",
    )
    .map_err(|e| format!("create raw_world_vectors table failed: {e}"))
}

#[cfg(test)]
pub fn mock_embedding_dimension() -> usize {
    384
}

#[cfg(test)]
pub fn embed_memory_chunk(vector_db_path: &Path) -> Result<(), String> {
    let conn =
        Connection::open(vector_db_path).map_err(|e| format!("open vector index failed: {e}"))?;
    conn.execute(
        "INSERT INTO memory_vectors (id, kind, path, embedding)
         VALUES (?1, ?2, ?3, ?4)",
        rusqlite::params![
            "chunk-1",
            "chunk",
            "chunks/test.md",
            embedding_to_blob(&vec![1.0; mock_embedding_dimension()])
        ],
    )
    .map(|_| ())
    .map_err(|e| format!("insert vector failed: {e}"))
}

#[cfg(test)]
pub fn embed_raw_world_range(vector_db_path: &Path) -> Result<(), String> {
    let conn =
        Connection::open(vector_db_path).map_err(|e| format!("open vector index failed: {e}"))?;
    conn.execute(
        "INSERT INTO raw_world_vectors (source_ref, start_ms, end_ms, vector_blob)
         VALUES (?1, ?2, ?3, ?4)",
        rusqlite::params![
            "screen_memory:range:1000:2000",
            1000_i64,
            2000_i64,
            embedding_to_blob(&vec![1.0; mock_embedding_dimension()])
        ],
    )
    .map(|_| ())
    .map_err(|e| format!("insert raw_world_vector failed: {e}"))
}

#[cfg(test)]
fn embedding_to_blob(embedding: &[f32]) -> Vec<u8> {
    let mut blob = Vec::with_capacity(embedding.len() * 4);
    for &value in embedding {
        blob.extend_from_slice(&value.to_le_bytes());
    }
    blob
}

fn blob_to_embedding(blob: &[u8]) -> Vec<f32> {
    blob.chunks_exact(4)
        .map(|chunk| f32::from_le_bytes([chunk[0], chunk[1], chunk[2], chunk[3]]))
        .collect()
}

fn cosine_similarity(a: &[f32], b: &[f32]) -> f32 {
    if a.len() != b.len() || a.is_empty() {
        return 0.0;
    }

    let dot: f32 = a.iter().zip(b.iter()).map(|(x, y)| x * y).sum();
    let mag_a = a.iter().map(|x| x * x).sum::<f32>().sqrt();
    let mag_b = b.iter().map(|x| x * x).sum::<f32>().sqrt();
    if mag_a == 0.0 || mag_b == 0.0 {
        return 0.0;
    }

    dot / (mag_a * mag_b)
}
