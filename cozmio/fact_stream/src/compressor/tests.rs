use super::*;
use crate::fact_stream::compressor_io::AUDIT_DIR_NAME;
use crate::fact_stream::schema::{ScreenRect, TriggerReason};

fn make_snapshot_with_png(id: &str, ts: i64, png_filename: &str) -> WindowSnapshot {
    WindowSnapshot {
        id: id.into(),
        timestamp: ts,
        timestamp_ms: ts * 1000,
        trigger_reason: TriggerReason::WindowChange,
        window_title: "Test".into(),
        process_name: "test.exe".into(),
        pid: 1,
        cwd: None,
        screen_rect: ScreenRect {
            x: 0,
            y: 0,
            width: 800,
            height: 600,
        },
        visual_ref: Some(VisualRef::Png {
            path: png_filename.into(),
        }),
    }
}

#[test]
fn compress_day_no_snapshots() {
    let tmp = tempfile::tempdir().unwrap();
    let storage = FactStreamStorage::new(tmp.path());
    let compressor = FactStreamCompressor::new(storage);

    let stats = compressor.compress_day("2026-06-01").unwrap();
    assert_eq!(stats.png_converted, 0);
}

#[test]
fn compress_day_converts_png_updates_json_and_audits() {
    let tmp = tempfile::tempdir().unwrap();
    let storage = FactStreamStorage::new(tmp.path());
    let date = "2026-06-01";
    let screenshots_dir = storage.screenshots_dir(date);
    fs::create_dir_all(&screenshots_dir).unwrap();

    let img = image::RgbaImage::from_fn(64, 64, |x, y| {
        image::Rgba([(x % 255) as u8, (y % 255) as u8, 120, 255])
    });
    let png_path = screenshots_dir.join("test-id.png");
    img.save(&png_path).unwrap();

    let snap = make_snapshot_with_png("test-id", 1716287400, "test-id.png");
    storage.append_snapshot(&snap).unwrap();

    let compressor = FactStreamCompressor::new(storage);
    let stats = compressor.compress_day(date).unwrap();

    assert_eq!(stats.png_converted, 1);
    assert!(stats.bytes_before > 0);
    assert!(stats.bytes_after > 0);
    assert!(!png_path.exists());
    assert!(screenshots_dir.join("test-id.jpg").exists());

    let snapshots = fs::read_to_string(compressor.storage.snapshots_path(date)).unwrap();
    assert!(snapshots.contains("\"kind\":\"Jpeg\""));
    assert!(snapshots.contains("test-id.jpg"));

    let audit = fs::read_to_string(
        compressor
            .storage
            .base_dir()
            .join(AUDIT_DIR_NAME)
            .join("2026-06-01.jsonl"),
    )
    .unwrap();
    assert!(audit.contains("\"status\":\"converted\""));
    assert!(audit.contains("png_sha256"));
}

#[test]
fn compress_day_preserves_malformed_jsonl_lines() {
    let tmp = tempfile::tempdir().unwrap();
    let storage = FactStreamStorage::new(tmp.path());
    let date = "2026-06-01";
    let day_dir = storage.day_path(date);
    fs::create_dir_all(&day_dir).unwrap();
    fs::write(storage.snapshots_path(date), "{not-json}\n").unwrap();

    let compressor = FactStreamCompressor::new(storage);
    let stats = compressor.compress_day(date).unwrap();

    assert_eq!(stats.malformed_lines_preserved, 1);
    assert_eq!(
        fs::read_to_string(compressor.storage.snapshots_path(date)).unwrap(),
        "{not-json}\n"
    );
}

#[test]
fn health_write_is_atomic_and_serialized() {
    let tmp = tempfile::tempdir().unwrap();
    let storage = FactStreamStorage::new(tmp.path());
    let compressor = FactStreamCompressor::new(storage);
    let stats = CompressionStats {
        png_converted: 2,
        ..CompressionStats::default()
    };

    compressor
        .write_health("startup", "ok", &stats, &[])
        .unwrap();

    let health = fs::read_to_string(compressor.compression_health_path()).unwrap();
    assert!(health.contains("\"run_kind\": \"startup\""));
    assert!(health.contains("\"png_converted\": 2"));
    assert!(!compressor
        .compression_health_path()
        .with_extension("json.tmp")
        .exists());
}
