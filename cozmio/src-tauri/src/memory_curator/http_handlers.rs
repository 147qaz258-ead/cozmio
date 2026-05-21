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

use crate::memory_curator::paths::CuratorPaths;
use crate::memory_curator::storage::{self, GrepHit, StorageError};
use crate::recall_agent::paths::RecallAgentPaths;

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
}

pub async fn read_memory_handler(Query(q): Query<ReadMemoryQuery>) -> Response {
    let paths = CuratorPaths::default_paths();
    match storage::read_md(&paths, &q.path) {
        Ok(content) => (
            StatusCode::OK,
            Json(ReadMemoryResponse {
                path: q.path,
                content,
            }),
        )
            .into_response(),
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
    let paths = CuratorPaths::default_paths();
    let limit = q.limit.unwrap_or(50).min(200);
    match storage::grep_md(&paths, &q.query, q.type_filter.as_deref(), limit) {
        Ok(hits) => {
            let count = hits.len();
            (
                StatusCode::OK,
                Json(GrepMemoryResponse { hits, count }),
            )
                .into_response()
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
    pub events: Vec<crate::recall_agent::trace::TraceEventOwned>,
    pub next_idx: usize,
    pub truncated: bool,
}

pub async fn read_trace_handler(Query(q): Query<ReadTraceQuery>) -> Response {
    let recall_paths = RecallAgentPaths::default_paths();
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
            match crate::recall_agent::trace::read_trace_file(&candidate, from_idx, limit) {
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
        let r = storage_error_response(StorageError::PathInvalid {
            reason: "x".into(),
        });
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
}
