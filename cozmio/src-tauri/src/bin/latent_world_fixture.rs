use std::fs::File;
use std::io::{BufRead, BufReader};
use std::path::{Path, PathBuf};

use cozmio_memory::{create_provider, ProviderType};
use rusqlite::{params, Connection};
use serde::{Deserialize, Serialize};
use serde_json::json;
use sha2::{Digest, Sha256};

#[derive(Debug, Deserialize)]
struct EvidenceEvent {
    event_id: String,
    timestamp: String,
    source: String,
    kind: String,
    text: String,
    payload: serde_json::Value,
    evidence: Evidence,
}

#[derive(Debug, Deserialize, Serialize)]
struct Evidence {
    file_path: String,
    line: Option<i64>,
    window_title: Option<String>,
    app: Option<String>,
    trace_id: Option<String>,
    screenshot_ref: Option<String>,
}

#[derive(Debug)]
struct StoredVector {
    event_id: String,
    timestamp: String,
    source: String,
    kind: String,
    text: String,
    evidence_json: String,
    vector: Vec<f32>,
}

fn main() {
    match run() {
        Ok(report) => match serde_json::to_string_pretty(&report) {
            Ok(text) => println!("{text}"),
            Err(error) => {
                eprintln!("[ERROR] serialize report: {error}");
                std::process::exit(1);
            }
        },
        Err(error) => {
            eprintln!("[ERROR] {error}");
            std::process::exit(1);
        }
    }
}

fn run() -> Result<serde_json::Value, String> {
    let args: Vec<String> = std::env::args().collect();
    let db_path = optional_arg_path(&args, "--db").unwrap_or_else(|| {
        default_data_root()
            .join("latent_world")
            .join("index.sqlite")
    });
    let limit = optional_arg_usize(&args, "--limit").unwrap_or(50);
    let query = optional_arg_value(&args, "--query");

    let provider = create_provider(ProviderType::FastEmbed)
        .map_err(|error| format!("create FastEmbed provider: {error}"))?;
    if !provider.is_compiled() || !provider.is_available() {
        return Err(format!(
            "FastEmbed provider unavailable: compiled={} available={} reason={:?}",
            provider.is_compiled(),
            provider.is_available(),
            provider.unavailable_reason()
        ));
    }

    if let Some(parent) = db_path.parent() {
        std::fs::create_dir_all(parent)
            .map_err(|error| format!("create db parent {}: {error}", parent.display()))?;
    }
    let conn = Connection::open(&db_path)
        .map_err(|error| format!("open latent db {}: {error}", db_path.display()))?;
    ensure_schema(&conn)?;

    let mut written = 0usize;
    if let Some(events_path) = optional_arg_path(&args, "--events") {
        written = embed_events(&conn, &events_path, limit, provider.as_ref())?;
    }

    let neighbors = if let Some(query_text) = query {
        let query_vector = provider
            .embed(&query_text)
            .map_err(|error| format!("embed query with FastEmbed: {error}"))?;
        query_neighbors(&conn, &query_vector, 5)?
    } else {
        Vec::new()
    };

    Ok(json!({
        "status": "PASS",
        "db_path": db_path.display().to_string(),
        "events_written": written,
        "provider_role": "SemanticEncoderProvider",
        "store_role": "LatentVectorStore",
        "embedding_provider": provider.provider_name(),
        "embedding_model": provider.model_name(),
        "embedding_dim": provider.dimension(),
        "embedding_signature": embedding_signature(provider.as_ref()),
        "writes_only_latent_tables": true,
        "old_logic_excluded": [
            "curator",
            "recall_agent",
            "world_projector",
            "memory_md",
            "raw_world_vectors"
        ],
        "query_neighbors": neighbors
    }))
}

fn embed_events(
    conn: &Connection,
    events_path: &Path,
    limit: usize,
    provider: &dyn cozmio_memory::EmbeddingProvider,
) -> Result<usize, String> {
    let file = File::open(events_path)
        .map_err(|error| format!("open events {}: {error}", events_path.display()))?;
    let reader = BufReader::new(file);
    let mut count = 0usize;
    for line in reader.lines() {
        let line = line.map_err(|error| format!("read events line: {error}"))?;
        if line.trim().is_empty() {
            continue;
        }
        let event: EvidenceEvent =
            serde_json::from_str(&line).map_err(|error| format!("parse EvidenceEvent: {error}"))?;
        if event.source != "fact_stream" {
            return Err(format!(
                "only raw fact_stream events are accepted in this fixture, got {}",
                event.source
            ));
        }
        let vector = provider
            .embed(&event.text)
            .map_err(|error| format!("embed event {}: {error}", event.event_id))?;
        insert_event(conn, &event, provider, &vector)?;
        count += 1;
        if count >= limit {
            break;
        }
    }
    Ok(count)
}

fn ensure_schema(conn: &Connection) -> Result<(), String> {
    conn.execute_batch(
        r#"
        CREATE TABLE IF NOT EXISTS latent_events (
            event_id TEXT PRIMARY KEY,
            timestamp TEXT NOT NULL,
            source TEXT NOT NULL,
            kind TEXT NOT NULL,
            text TEXT NOT NULL,
            payload_json TEXT NOT NULL,
            evidence_json TEXT NOT NULL,
            origin_kind TEXT NOT NULL,
            derived_from_old_logic INTEGER NOT NULL DEFAULT 0
        );

        CREATE TABLE IF NOT EXISTS latent_vectors (
            event_id TEXT PRIMARY KEY,
            embedding_provider TEXT NOT NULL,
            embedding_model TEXT NOT NULL,
            embedding_dim INTEGER NOT NULL,
            embedding_signature TEXT NOT NULL,
            vector_blob BLOB NOT NULL,
            content_hash TEXT NOT NULL,
            source_file TEXT NOT NULL,
            source_line INTEGER,
            created_at TEXT NOT NULL,
            FOREIGN KEY(event_id) REFERENCES latent_events(event_id)
        );
        "#,
    )
    .map_err(|error| format!("create latent schema: {error}"))?;
    Ok(())
}

fn insert_event(
    conn: &Connection,
    event: &EvidenceEvent,
    provider: &dyn cozmio_memory::EmbeddingProvider,
    vector: &[f32],
) -> Result<(), String> {
    let evidence_json = serde_json::to_string(&event.evidence)
        .map_err(|error| format!("serialize evidence: {error}"))?;
    let payload_json = serde_json::to_string(&event.payload)
        .map_err(|error| format!("serialize payload: {error}"))?;
    let content_hash = content_hash(event);
    let vector_blob = encode_vector(vector);
    let created_at = chrono::Utc::now().to_rfc3339();

    conn.execute(
        r#"
        INSERT OR REPLACE INTO latent_events
        (event_id, timestamp, source, kind, text, payload_json, evidence_json, origin_kind, derived_from_old_logic)
        VALUES (?1, ?2, ?3, ?4, ?5, ?6, ?7, 'raw_event', 0)
        "#,
        params![
            event.event_id,
            event.timestamp,
            event.source,
            event.kind,
            event.text,
            payload_json,
            evidence_json,
        ],
    )
    .map_err(|error| format!("insert latent_event {}: {error}", event.event_id))?;

    conn.execute(
        r#"
        INSERT OR REPLACE INTO latent_vectors
        (event_id, embedding_provider, embedding_model, embedding_dim, embedding_signature, vector_blob, content_hash, source_file, source_line, created_at)
        VALUES (?1, ?2, ?3, ?4, ?5, ?6, ?7, ?8, ?9, ?10)
        "#,
        params![
            event.event_id,
            provider.provider_name(),
            provider.model_name(),
            provider.dimension() as i64,
            embedding_signature(provider),
            vector_blob,
            content_hash,
            event.evidence.file_path,
            event.evidence.line,
            created_at,
        ],
    )
    .map_err(|error| format!("insert latent_vector {}: {error}", event.event_id))?;

    Ok(())
}

fn query_neighbors(
    conn: &Connection,
    query_vector: &[f32],
    limit: usize,
) -> Result<Vec<serde_json::Value>, String> {
    let stored = load_vectors(conn)?;
    let mut scored = stored
        .into_iter()
        .map(|row| {
            let similarity = cosine(query_vector, &row.vector);
            (similarity, row)
        })
        .collect::<Vec<_>>();
    scored.sort_by(|left, right| right.0.total_cmp(&left.0));

    Ok(scored
        .into_iter()
        .take(limit)
        .map(|(similarity, row)| {
            json!({
                "event_id": row.event_id,
                "source": row.source,
                "timestamp": row.timestamp,
                "kind": row.kind,
                "text_preview": row.text.chars().take(160).collect::<String>(),
                "evidence": serde_json::from_str::<serde_json::Value>(&row.evidence_json).unwrap_or_else(|_| json!({})),
                "similarity": similarity,
            })
        })
        .collect())
}

fn load_vectors(conn: &Connection) -> Result<Vec<StoredVector>, String> {
    let mut stmt = conn
        .prepare(
            r#"
            SELECT e.event_id, e.timestamp, e.source, e.kind, e.text, e.evidence_json, v.vector_blob
            FROM latent_events e
            JOIN latent_vectors v ON e.event_id = v.event_id
            "#,
        )
        .map_err(|error| format!("prepare vector query: {error}"))?;
    let rows = stmt
        .query_map([], |row| {
            let vector_blob: Vec<u8> = row.get(6)?;
            Ok(StoredVector {
                event_id: row.get(0)?,
                timestamp: row.get(1)?,
                source: row.get(2)?,
                kind: row.get(3)?,
                text: row.get(4)?,
                evidence_json: row.get(5)?,
                vector: decode_vector(&vector_blob),
            })
        })
        .map_err(|error| format!("query vectors: {error}"))?;

    let mut out = Vec::new();
    for row in rows {
        out.push(row.map_err(|error| format!("read vector row: {error}"))?);
    }
    Ok(out)
}

fn encode_vector(vector: &[f32]) -> Vec<u8> {
    let mut out = Vec::with_capacity(vector.len() * 4);
    for value in vector {
        out.extend_from_slice(&value.to_le_bytes());
    }
    out
}

fn decode_vector(bytes: &[u8]) -> Vec<f32> {
    bytes
        .chunks_exact(4)
        .map(|chunk| f32::from_le_bytes([chunk[0], chunk[1], chunk[2], chunk[3]]))
        .collect()
}

fn cosine(left: &[f32], right: &[f32]) -> f64 {
    let mut dot = 0.0f64;
    let mut left_norm = 0.0f64;
    let mut right_norm = 0.0f64;
    for (a, b) in left.iter().zip(right.iter()) {
        let a = *a as f64;
        let b = *b as f64;
        dot += a * b;
        left_norm += a * a;
        right_norm += b * b;
    }
    if left_norm == 0.0 || right_norm == 0.0 {
        return 0.0;
    }
    dot / (left_norm.sqrt() * right_norm.sqrt())
}

fn embedding_signature(provider: &dyn cozmio_memory::EmbeddingProvider) -> String {
    format!(
        "provider={};model={};dims={}",
        provider.provider_name(),
        provider.model_name(),
        provider.dimension()
    )
}

fn content_hash(event: &EvidenceEvent) -> String {
    let mut hasher = Sha256::new();
    hasher.update(event.event_id.as_bytes());
    hasher.update(event.timestamp.as_bytes());
    hasher.update(event.source.as_bytes());
    hasher.update(event.kind.as_bytes());
    hasher.update(event.text.as_bytes());
    hasher.update(event.evidence.file_path.as_bytes());
    if let Some(line) = event.evidence.line {
        hasher.update(line.to_string().as_bytes());
    }
    hex::encode(hasher.finalize())
}

fn default_data_root() -> PathBuf {
    std::env::var_os("LOCALAPPDATA")
        .map(PathBuf::from)
        .unwrap_or_else(|| PathBuf::from("."))
        .join("cozmio")
}

fn optional_arg_path(args: &[String], name: &str) -> Option<PathBuf> {
    optional_arg_value(args, name).map(PathBuf::from)
}

fn optional_arg_value(args: &[String], name: &str) -> Option<String> {
    let index = args.iter().position(|arg| arg == name)?;
    args.get(index + 1).cloned()
}

fn optional_arg_usize(args: &[String], name: &str) -> Option<usize> {
    optional_arg_value(args, name)?.parse().ok()
}
