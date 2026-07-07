use axum::{
    extract::{Path as AxumPath, Query, State},
    http::StatusCode,
    response::{IntoResponse, Response},
    Json,
};
use serde::{Deserialize, Serialize};
use std::path::PathBuf;
use std::sync::Arc;

use cozmio_perception::fact_stream::reader::FactStreamReader;
use cozmio_perception::fact_stream::schema::WindowSnapshot;

#[derive(Clone)]
pub struct AppState {
    pub reader: Arc<FactStreamReader>,
    pub data_dir: PathBuf,
}

#[derive(Debug, Deserialize)]
pub struct TimelineQuery {
    pub from: Option<i64>,
    pub to: Option<i64>,
    pub limit: Option<usize>,
}

#[derive(Serialize)]
pub struct TimelineResponse {
    pub snapshots: Vec<WindowSnapshot>,
    pub count: usize,
    pub from_ts: i64,
    pub to_ts: i64,
    pub truncated: bool,
}

#[derive(Serialize)]
pub struct CursorResponse {
    pub latest_id: Option<String>,
    pub latest_timestamp: Option<i64>,
}

#[derive(Serialize)]
pub struct HealthResponse {
    pub ok: bool,
    pub version: String,
}

#[derive(Serialize)]
pub struct ErrorResponse {
    pub error: String,
    #[serde(skip_serializing_if = "Option::is_none")]
    pub detail: Option<String>,
}

pub async fn list_timeline(
    State(state): State<AppState>,
    Query(params): Query<TimelineQuery>,
) -> Response {
    let now_ts = chrono::Local::now().timestamp();
    let from_ts = params.from.unwrap_or(now_ts - 300);
    let to_ts = params.to.unwrap_or(now_ts);
    let limit = params.limit.unwrap_or(1000);

    match state.reader.range(from_ts, to_ts) {
        Ok(mut snapshots) => {
            let original_count = snapshots.len();
            let truncated = original_count > limit;
            if truncated {
                snapshots.truncate(limit);
            }
            let count = snapshots.len();
            (
                StatusCode::OK,
                Json(TimelineResponse {
                    snapshots,
                    count,
                    from_ts,
                    to_ts,
                    truncated,
                }),
            )
                .into_response()
        }
        Err(e) => (
            StatusCode::INTERNAL_SERVER_ERROR,
            Json(ErrorResponse {
                error: "internal".into(),
                detail: Some(e.to_string()),
            }),
        )
            .into_response(),
    }
}

pub async fn cursor(State(state): State<AppState>) -> Response {
    match state.reader.latest() {
        Ok(Some(snap)) => (
            StatusCode::OK,
            Json(CursorResponse {
                latest_id: Some(snap.id),
                latest_timestamp: Some(snap.timestamp),
            }),
        )
            .into_response(),
        Ok(None) => (
            StatusCode::OK,
            Json(CursorResponse {
                latest_id: None,
                latest_timestamp: None,
            }),
        )
            .into_response(),
        Err(e) => (
            StatusCode::INTERNAL_SERVER_ERROR,
            Json(ErrorResponse {
                error: "internal".into(),
                detail: Some(e.to_string()),
            }),
        )
            .into_response(),
    }
}

pub async fn visual(State(state): State<AppState>, AxumPath(id): AxumPath<String>) -> Response {
    let now_ts = chrono::Local::now().timestamp();
    let range = state.reader.range(now_ts - 86400 * 30, now_ts);
    let snapshots = match range {
        Ok(s) => s,
        Err(e) => {
            return (
                StatusCode::INTERNAL_SERVER_ERROR,
                Json(ErrorResponse {
                    error: "internal".into(),
                    detail: Some(e.to_string()),
                }),
            )
                .into_response()
        }
    };

    let snap = match snapshots.iter().find(|s| s.id == id) {
        Some(s) => s,
        None => {
            return (
                StatusCode::NOT_FOUND,
                Json(ErrorResponse {
                    error: "visual_not_found".into(),
                    detail: None,
                }),
            )
                .into_response()
        }
    };

    let vref = match &snap.visual_ref {
        Some(v) => v,
        None => {
            return (
                StatusCode::NOT_FOUND,
                Json(ErrorResponse {
                    error: "visual_not_found".into(),
                    detail: Some("no visual for this snapshot".into()),
                }),
            )
                .into_response()
        }
    };

    match vref {
        cozmio_perception::fact_stream::schema::VisualRef::Png { path } => {
            let date = cozmio_perception::fact_stream::storage::timestamp_to_date(snap.timestamp);
            let full_path = state
                .data_dir
                .join("perception")
                .join("events")
                .join("fact_stream")
                .join(&date)
                .join("screenshots")
                .join(path);

            match std::fs::read(&full_path) {
                Ok(bytes) => {
                    (StatusCode::OK, [("content-type", "image/png")], bytes).into_response()
                }
                Err(_) => (
                    StatusCode::NOT_FOUND,
                    Json(ErrorResponse {
                        error: "visual_not_found".into(),
                        detail: None,
                    }),
                )
                    .into_response(),
            }
        }
        _ => (
            StatusCode::NOT_FOUND,
            Json(ErrorResponse {
                error: "visual_not_found".into(),
                detail: Some("unsupported visual type".into()),
            }),
        )
            .into_response(),
    }
}

pub async fn health() -> Json<HealthResponse> {
    Json(HealthResponse {
        ok: true,
        version: env!("CARGO_PKG_VERSION").to_string(),
    })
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
    pub events: Vec<crate::trace::TraceEventOwned>,
    pub next_idx: usize,
    pub truncated: bool,
}

pub async fn read_trace_handler(Query(q): Query<ReadTraceQuery>) -> Response {
    let recall_paths = crate::paths::default_paths();
    let from_idx = q.from_event_idx.unwrap_or(0);
    let limit = q.limit.unwrap_or(100).min(500);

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
            match crate::trace::read_trace_file(&candidate, from_idx, limit) {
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

#[cfg(test)]
#[cfg(any())] // TODO: re-enable when FactStreamWriter API lands in perception crate
mod api_handlers_tests;
