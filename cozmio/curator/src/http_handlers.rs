//! HTTP handlers for the read-only Curator tools shared by Recall agent
//! (and any future agent). Write paths (write_memory / supersede_memory)
//! intentionally do NOT have HTTP routes — they are in-process only, see
//! plan "一个关键的鉴权决策" section.

use axum::{
    extract::Query,
    http::StatusCode,
    response::{IntoResponse, Response},
    Json,
};
use serde::{Deserialize, Serialize};

use crate::agent_contract::paths::CuratorPaths;
use crate::agent_contract::paths::RecallAgentPaths;
use crate::storage::{self, GrepHit, StorageError};

// ============================================================================
// /tools/read_memory
// ============================================================================

#[derive(Deserialize)]
pub struct ReadMemoryQuery {
    pub path: String,
}

#[derive(Serialize)]
pub struct ReadMemoryResponse {
    pub path: String,
    pub content: String,
    pub age_days: u64,
    pub freshness_reminder: String,
}

pub async fn read_memory_handler(Query(q): Query<ReadMemoryQuery>) -> Response {
    let paths = crate::paths::default_paths();
    match storage::read_md(&paths, &q.path) {
        Ok(content) => {
            let full_path = paths.memory_root.join(&q.path);
            let age_days = std::fs::metadata(&full_path)
                .ok()
                .and_then(|m| m.modified().ok())
                .map(storage::age_days_from_mtime)
                .unwrap_or(0);
            let kind = storage::classify_path(&q.path);
            let reminder = storage::build_freshness_reminder(&q.path, age_days, kind);
            (
                StatusCode::OK,
                Json(ReadMemoryResponse {
                    path: q.path,
                    content,
                    age_days,
                    freshness_reminder: reminder,
                }),
            )
                .into_response()
        }
        Err(e) => storage_error_response(e),
    }
}

// ============================================================================
// /tools/grep_memory
// ============================================================================

#[derive(Deserialize)]
pub struct GrepMemoryQuery {
    pub query: String,
    pub type_filter: Option<String>,
    pub limit: Option<usize>,
}

#[derive(Serialize)]
pub struct GrepMemoryResponse {
    pub hits: Vec<GrepHit>,
    pub count: usize,
}

pub async fn grep_memory_handler(Query(q): Query<GrepMemoryQuery>) -> Response {
    let paths = crate::paths::default_paths();
    let limit = q.limit.unwrap_or(50).min(200);
    match storage::grep_md(&paths, &q.query, q.type_filter.as_deref(), limit) {
        Ok(hits) => {
            let count = hits.len();
            (StatusCode::OK, Json(GrepMemoryResponse { hits, count })).into_response()
        }
        Err(e) => storage_error_response(e),
    }
}

// ============================================================================
// /tools/read_trace
// ============================================================================

#[derive(Deserialize)]
pub struct ReadTraceQuery {
    pub session_id: String,
    pub from_event_idx: Option<usize>,
    pub limit: Option<usize>,
}

#[derive(Serialize)]
pub struct ReadTraceResponse {
    pub session_id: String,
    pub found: bool,
    pub events: Vec<crate::agent_contract::trace::TraceEventOwned>,
    pub next_idx: usize,
    pub truncated: bool,
}

pub async fn read_trace_handler(Query(q): Query<ReadTraceQuery>) -> Response {
    let recall_paths = cozmio_recall::paths::default_paths();
    let from_idx = q.from_event_idx.unwrap_or(0);
    let limit = q.limit.unwrap_or(100).min(500);

    // Search for session_id in date subdirs.
    let traces_dir = &recall_paths.traces_dir;
    if !traces_dir.exists() {
        return (
            StatusCode::OK,
            Json(ReadTraceResponse {
                session_id: q.session_id,
                found: false,
                events: vec![],
                next_idx: from_idx,
                truncated: false,
            }),
        )
            .into_response();
    }

    // Walk date subdirs in descending order (newest dates first).
    let mut date_dirs: Vec<std::path::PathBuf> = match std::fs::read_dir(traces_dir) {
        Ok(rd) => rd
            .filter_map(|e| e.ok().map(|e| e.path()))
            .filter(|p| p.is_dir())
            .collect(),
        Err(_) => vec![],
    };
    date_dirs.sort_by(|a, b| b.file_name().cmp(&a.file_name()));

    let target_filename = format!("{}.jsonl", q.session_id);
    for d in &date_dirs {
        let candidate = d.join(&target_filename);
        if candidate.exists() {
            match crate::agent_contract::trace::read_trace_file(&candidate, from_idx, limit) {
                Ok((events, next_idx, truncated)) => {
                    return (
                        StatusCode::OK,
                        Json(ReadTraceResponse {
                            session_id: q.session_id,
                            found: true,
                            events,
                            next_idx,
                            truncated,
                        }),
                    )
                        .into_response();
                }
                Err(e) => {
                    return (
                        StatusCode::INTERNAL_SERVER_ERROR,
                        Json(serde_json::json!({
                            "error": "io_error",
                            "detail": e.to_string(),
                        })),
                    )
                        .into_response();
                }
            }
        }
    }

    (
        StatusCode::OK,
        Json(ReadTraceResponse {
            session_id: q.session_id,
            found: false,
            events: vec![],
            next_idx: from_idx,
            truncated: false,
        }),
    )
        .into_response()
}

// ============================================================================
// Helpers
// ============================================================================

fn storage_error_response(e: StorageError) -> Response {
    use StorageError::*;
    let (status, code) = match &e {
        PathInvalid { .. } | PathOutsideMemoryDirs { .. } => {
            (StatusCode::BAD_REQUEST, "path_invalid")
        }
        FileNotFound { .. } => (StatusCode::NOT_FOUND, "not_found"),
        FileAlreadyExists { .. } => (StatusCode::CONFLICT, "already_exists"),
        EvidenceRefMissing(_) => (StatusCode::BAD_REQUEST, "evidence_ref_missing"),
        GrepLimitInvalid => (StatusCode::BAD_REQUEST, "grep_limit_invalid"),
        Io { .. } => (StatusCode::INTERNAL_SERVER_ERROR, "io_error"),
        IndexTooLarge { .. } => (StatusCode::OK, "index_too_large"),
    };
    (
        status,
        Json(serde_json::json!({
            "error": code,
            "detail": e.to_string(),
        })),
    )
        .into_response()
}

#[cfg(test)]
mod tests {
    use super::*;

    // Pure handler-level tests: auth/integration is covered by
    // agent_query_api::server tests. We only verify the error-mapping shape
    // here since constructing a full Router is heavyweight without `tower`.

    #[test]
    fn storage_error_response_classifies_paths() {
        let r = storage_error_response(StorageError::PathInvalid { reason: "x".into() });
        assert_eq!(r.status(), StatusCode::BAD_REQUEST);

        let r = storage_error_response(StorageError::PathOutsideMemoryDirs {
            rel_path: "secrets/y.md".into(),
        });
        assert_eq!(r.status(), StatusCode::BAD_REQUEST);

        let r = storage_error_response(StorageError::FileNotFound {
            rel_path: "x".into(),
        });
        assert_eq!(r.status(), StatusCode::NOT_FOUND);

        let r = storage_error_response(StorageError::FileAlreadyExists {
            rel_path: "x".into(),
        });
        assert_eq!(r.status(), StatusCode::CONFLICT);

        let r = storage_error_response(StorageError::EvidenceRefMissing("x".into()));
        assert_eq!(r.status(), StatusCode::BAD_REQUEST);

        let r = storage_error_response(StorageError::GrepLimitInvalid);
        assert_eq!(r.status(), StatusCode::BAD_REQUEST);

        let r = storage_error_response(StorageError::Io {
            reason: "disk full".into(),
        });
        assert_eq!(r.status(), StatusCode::INTERNAL_SERVER_ERROR);
    }

    // Test 11: read_memory_handler response includes age_days and freshness_reminder.
    // NOTE: A full axum testclient round-trip would require `tower` in dev-dependencies
    // (Cargo.toml is in the forbidden-modification list). We test the same logic path
    // by calling the storage function + computing the same fields the handler computes.
    #[test]
    fn read_memory_handler_response_includes_age_and_reminder() {
        use crate::storage::{self, WriteOp};
        let tmp = tempfile::tempdir().expect("tempdir");
        let paths = crate::agent_contract::paths::CuratorPaths::from_app_paths(
            &cozmio_memory::utils::paths::AppPaths::new(tmp.path()),
        );
        paths.ensure_dirs().expect("ensure_dirs");

        let rel = "preferences/theme.md";
        let body = "prefer dark mode [frame_id:01HX7Z3K9P6V8N2Q4R5T6Y7U8W]\n";
        storage::write_md(&paths, rel, body, WriteOp::Create).unwrap();

        // Replicate handler logic: read_md + metadata + classify + build_reminder
        let content = storage::read_md(&paths, rel).unwrap();
        let full_path = paths.memory_root.join(rel);
        let age_days = std::fs::metadata(&full_path)
            .ok()
            .and_then(|m| m.modified().ok())
            .map(storage::age_days_from_mtime)
            .unwrap_or(0);
        let kind = storage::classify_path(rel);
        let reminder = storage::build_freshness_reminder(rel, age_days, kind);

        let resp = ReadMemoryResponse {
            path: rel.to_string(),
            content,
            age_days,
            freshness_reminder: reminder,
        };

        // Verify response shape
        assert_eq!(resp.path, "preferences/theme.md");
        assert_eq!(resp.age_days, 0, "just-created file should be 0 days old");
        assert!(
            resp.freshness_reminder.contains("preferences/theme.md"),
            "reminder must include the path"
        );
        assert!(
            resp.freshness_reminder.contains("Behavioral"),
            "preferences/ should be Behavioral kind"
        );
        assert!(
            resp.freshness_reminder.contains("0 days old"),
            "reminder must include age"
        );

        // Verify JSON serialization has the new fields
        let json = serde_json::to_value(&resp).unwrap();
        assert!(json.get("age_days").is_some(), "JSON must have age_days");
        assert!(
            json.get("freshness_reminder").is_some(),
            "JSON must have freshness_reminder"
        );
        assert_eq!(json["age_days"], 0);
        assert!(json["freshness_reminder"]
            .as_str()
            .unwrap()
            .contains("Behavioral"));
    }
}
