use std::sync::Arc;

use cozmio::fact_stream::reader::FactStreamReader;
use cozmio::fact_stream::schema::{ScreenRect, TriggerReason, VisualRef, WindowSnapshot};
use cozmio::fact_stream::storage::FactStreamStorage;
use cozmio::fact_stream::writer::FactStreamWriter;
use cozmio::infra::query_api::handlers::{self, AppState, TimelineQuery};

fn setup() -> (tempfile::TempDir, FactStreamWriter, FactStreamReader) {
    let tmp = tempfile::tempdir().unwrap();
    let storage_w = FactStreamStorage::new(tmp.path());
    let storage_r = FactStreamStorage::new(tmp.path());
    let writer = FactStreamWriter::new(storage_w);
    let reader = FactStreamReader::new(storage_r);
    (tmp, writer, reader)
}

fn make_snapshot(
    id: &str,
    ts: i64,
    trigger: TriggerReason,
    title: &str,
    process: &str,
    visual: Option<VisualRef>,
) -> WindowSnapshot {
    WindowSnapshot {
        id: id.into(),
        timestamp: ts,
        timestamp_ms: ts * 1000,
        trigger_reason: trigger,
        window_title: title.into(),
        process_name: process.into(),
        pid: 1000,
        cwd: None,
        screen_rect: ScreenRect {
            x: 0,
            y: 0,
            width: 1920,
            height: 1080,
        },
        visual_ref: visual,
    }
}

fn now_ts() -> i64 {
    chrono::Local::now().timestamp()
}

fn make_state(tmp: &tempfile::TempDir, reader: FactStreamReader) -> axum::extract::State<AppState> {
    axum::extract::State(AppState {
        reader: Arc::new(reader),
        data_dir: tmp.path().to_path_buf(),
    })
}

#[tokio::test]
async fn integration_timeline_returns_correct_snapshots() {
    let (tmp, writer, reader) = setup();
    let t0 = now_ts();

    // T+0: Bootstrap, window=A
    let snap1 = make_snapshot(
        "snap-001",
        t0,
        TriggerReason::Bootstrap,
        "Window A",
        "app_a.exe",
        Some(VisualRef::Png {
            path: "snap-001.png".into(),
        }),
    );
    writer.append(&snap1).unwrap();
    writer
        .write_visual(snap1.timestamp, &snap1.id, b"fake-png-data-1")
        .unwrap();

    // T+5: WindowChange to B
    let snap2 = make_snapshot(
        "snap-002",
        t0 + 5,
        TriggerReason::WindowChange,
        "Window B",
        "app_b.exe",
        Some(VisualRef::Png {
            path: "snap-002.png".into(),
        }),
    );
    writer.append(&snap2).unwrap();
    writer
        .write_visual(snap2.timestamp, &snap2.id, b"fake-png-data-2")
        .unwrap();

    // T+35: Heartbeat (still B)
    let snap3 = make_snapshot(
        "snap-003",
        t0 + 35,
        TriggerReason::Heartbeat,
        "Window B",
        "app_b.exe",
        None,
    );
    writer.append(&snap3).unwrap();

    // T+40: WindowChange to C
    let snap4 = make_snapshot(
        "snap-004",
        t0 + 40,
        TriggerReason::WindowChange,
        "Window C",
        "app_c.exe",
        Some(VisualRef::Png {
            path: "snap-004.png".into(),
        }),
    );
    writer.append(&snap4).unwrap();
    writer
        .write_visual(snap4.timestamp, &snap4.id, b"fake-png-data-4")
        .unwrap();

    // Query timeline via handler
    let response = handlers::list_timeline(
        make_state(&tmp, reader),
        axum::extract::Query(TimelineQuery {
            from: Some(t0 - 10),
            to: Some(t0 + 50),
            limit: Some(1000),
        }),
    )
    .await;

    assert_eq!(response.status(), axum::http::StatusCode::OK);

    let body = axum::body::to_bytes(response.into_body(), usize::MAX)
        .await
        .unwrap();
    let resp: serde_json::Value = serde_json::from_slice(&body).unwrap();
    assert_eq!(resp["count"], 4);
    assert_eq!(resp["truncated"], false);

    let snapshots = resp["snapshots"].as_array().unwrap();
    assert_eq!(snapshots.len(), 4);

    // Verify trigger_reason sequence
    assert_eq!(snapshots[0]["trigger_reason"], "Bootstrap");
    assert_eq!(snapshots[1]["trigger_reason"], "WindowChange");
    assert_eq!(snapshots[2]["trigger_reason"], "Heartbeat");
    assert_eq!(snapshots[3]["trigger_reason"], "WindowChange");

    // Verify visual_ref: 1st/2nd/4th have Png, 3rd has None
    assert_eq!(snapshots[0]["visual_ref"]["kind"], "Png");
    assert_eq!(snapshots[1]["visual_ref"]["kind"], "Png");
    assert!(snapshots[2]["visual_ref"].is_null());
    assert_eq!(snapshots[3]["visual_ref"]["kind"], "Png");
}

#[tokio::test]
async fn integration_cursor_returns_latest() {
    let (tmp, writer, reader) = setup();
    let t0 = now_ts();

    let snap = make_snapshot(
        "snap-cursor",
        t0,
        TriggerReason::Bootstrap,
        "Desktop",
        "explorer.exe",
        None,
    );
    writer.append(&snap).unwrap();

    let response = handlers::cursor(make_state(&tmp, reader)).await;
    assert_eq!(response.status(), axum::http::StatusCode::OK);

    let body = axum::body::to_bytes(response.into_body(), usize::MAX)
        .await
        .unwrap();
    let resp: serde_json::Value = serde_json::from_slice(&body).unwrap();
    assert_eq!(resp["latest_id"], "snap-cursor");
    assert_eq!(resp["latest_timestamp"], t0);
}

#[tokio::test]
async fn integration_visual_endpoint_returns_png() {
    let (tmp, writer, reader) = setup();
    let t0 = now_ts();

    let snap = make_snapshot(
        "snap-visual",
        t0,
        TriggerReason::WindowChange,
        "Browser",
        "chrome.exe",
        Some(VisualRef::Png {
            path: "snap-visual.png".into(),
        }),
    );
    writer.append(&snap).unwrap();
    writer
        .write_visual(snap.timestamp, &snap.id, b"real-png-bytes")
        .unwrap();

    let response = handlers::visual(
        make_state(&tmp, reader),
        axum::extract::Path("snap-visual".to_string()),
    )
    .await;
    assert_eq!(response.status(), axum::http::StatusCode::OK);

    let body = axum::body::to_bytes(response.into_body(), usize::MAX)
        .await
        .unwrap();
    assert_eq!(&body[..], b"real-png-bytes");
}

#[tokio::test]
async fn integration_visual_not_found_returns_404() {
    let (tmp, _writer, reader) = setup();

    let response = handlers::visual(
        make_state(&tmp, reader),
        axum::extract::Path("nonexistent".to_string()),
    )
    .await;
    assert_eq!(response.status(), axum::http::StatusCode::NOT_FOUND);
}

#[tokio::test]
async fn integration_health_returns_ok() {
    let response = handlers::health().await;
    assert!(response.0.ok);
    assert!(!response.0.version.is_empty());
}
