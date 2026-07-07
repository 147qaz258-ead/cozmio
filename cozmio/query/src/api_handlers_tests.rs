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
