use axum::{
    extract::{Path as AxumPath, Query, State},
    http::StatusCode,
    response::{IntoResponse, Response},
    Json,
};
use serde::{Deserialize, Serialize};
use std::path::PathBuf;
use std::sync::Arc;

use crate::fact_stream::reader::FactStreamReader;
use crate::fact_stream::schema::WindowSnapshot;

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

pub async fn visual(
    State(state): State<AppState>,
    AxumPath(id): AxumPath<String>,
) -> Response {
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
        crate::fact_stream::schema::VisualRef::Png { path } => {
            let date = crate::fact_stream::storage::timestamp_to_date_external(snap.timestamp);
            let full_path = state
                .data_dir
                .join("fact_stream")
                .join(&date)
                .join("screenshots")
                .join(path);

            match std::fs::read(&full_path) {
                Ok(bytes) => (
                    StatusCode::OK,
                    [("content-type", "image/png")],
                    bytes,
                )
                    .into_response(),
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

#[cfg(test)]
mod tests {
    use super::*;
    use crate::fact_stream::schema::{ScreenRect, TriggerReason, VisualRef};
    use crate::fact_stream::storage::FactStreamStorage;
    use crate::fact_stream::writer::FactStreamWriter;

    fn make_state() -> AppState {
        let tmp = tempfile::tempdir().unwrap();
        let data_dir = tmp.into_path();
        let storage = FactStreamStorage::new(&data_dir);
        let writer = FactStreamWriter::new(FactStreamStorage::new(&data_dir));
        let now_ts = chrono::Local::now().timestamp();
        let now_ts_ms = chrono::Local::now().timestamp_millis();

        let snap = WindowSnapshot {
            id: "snap-1".into(),
            timestamp: now_ts,
            timestamp_ms: now_ts_ms,
            trigger_reason: TriggerReason::WindowChange,
            window_title: "Chrome".into(),
            process_name: "chrome.exe".into(),
            pid: 123,
            cwd: None,
            screen_rect: ScreenRect {
                x: 0,
                y: 0,
                width: 1920,
                height: 1080,
            },
            visual_ref: Some(VisualRef::Png {
                path: "snap-1.png".into(),
            }),
        };
        writer.append(&snap).unwrap();
        writer
            .write_visual(snap.timestamp, &snap.id, b"png-bytes")
            .unwrap();

        AppState {
            reader: Arc::new(FactStreamReader::new(storage)),
            data_dir,
        }
    }

    #[tokio::test]
    async fn timeline_range_response() {
        let response = list_timeline(
            State(make_state()),
            Query(TimelineQuery {
                from: Some(1716287300),
                to: Some(1716287500),
                limit: Some(10),
            }),
        )
        .await;
        assert_eq!(response.status(), StatusCode::OK);
    }

    #[tokio::test]
    async fn timeline_empty_range_returns_200() {
        let response = list_timeline(
            State(make_state()),
            Query(TimelineQuery {
                from: Some(1),
                to: Some(2),
                limit: Some(10),
            }),
        )
        .await;
        assert_eq!(response.status(), StatusCode::OK);
    }

    #[tokio::test]
    async fn cursor_response_ok() {
        let response = cursor(State(make_state())).await;
        assert_eq!(response.status(), StatusCode::OK);
    }

    #[tokio::test]
    async fn visual_endpoint_returns_png() {
        let response = visual(State(make_state()), AxumPath("snap-1".to_string())).await;
        assert_eq!(response.status(), StatusCode::OK);
    }

    #[tokio::test]
    async fn visual_not_found_returns_404() {
        let response = visual(State(make_state()), AxumPath("missing".to_string())).await;
        assert_eq!(response.status(), StatusCode::NOT_FOUND);
    }

    #[tokio::test]
    async fn health_no_auth_required() {
        let response = health().await;
        assert!(response.ok);
        assert!(!response.version.is_empty());
    }
}
