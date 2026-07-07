use super::schema::{VisualRef, WindowSnapshot};
use super::storage::FactStreamStorage;

pub struct FactStreamWriter {
    storage: FactStreamStorage,
}

impl FactStreamWriter {
    pub fn new(storage: FactStreamStorage) -> Self {
        Self { storage }
    }

    pub fn append(&self, snapshot: &WindowSnapshot) -> std::io::Result<()> {
        self.storage.append_snapshot(snapshot)
    }

    pub fn write_visual(
        &self,
        snapshot_timestamp: i64,
        snapshot_id: &str,
        png_bytes: &[u8],
    ) -> std::io::Result<VisualRef> {
        let date = timestamp_to_date(snapshot_timestamp);
        self.storage.write_screenshot(&date, snapshot_id, png_bytes)
    }
}

fn timestamp_to_date(ts: i64) -> String {
    use chrono::TimeZone;
    chrono::Local
        .timestamp_opt(ts, 0)
        .single()
        .map(|dt| dt.format("%Y-%m-%d").to_string())
        .unwrap_or_else(|| "1970-01-01".to_string())
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::fact_stream::schema::{ScreenRect, TriggerReason};

    fn make_snapshot(id: &str, ts: i64, reason: TriggerReason) -> WindowSnapshot {
        WindowSnapshot {
            id: id.into(),
            timestamp: ts,
            timestamp_ms: ts * 1000,
            trigger_reason: reason,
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
            visual_ref: None,
        }
    }

    #[test]
    fn test_writer_reader_roundtrip() {
        let tmp = tempfile::tempdir().unwrap();
        let data_dir = tmp.path();
        let storage_w = crate::fact_stream::storage::FactStreamStorage::new(data_dir);
        let storage_r = crate::fact_stream::storage::FactStreamStorage::new(data_dir);

        let writer = FactStreamWriter::new(storage_w);
        let reader = crate::fact_stream::reader::FactStreamReader::new(storage_r);

        let snaps: Vec<WindowSnapshot> = (0..20)
            .map(|i| {
                make_snapshot(
                    &format!("id-{}", i),
                    1716287400 + i * 30,
                    TriggerReason::Heartbeat,
                )
            })
            .collect();

        for snap in &snaps {
            writer.append(snap).unwrap();
        }

        let read = reader.range(1716287400, 1716287400 + 19 * 30).unwrap();
        assert_eq!(read.len(), 20);
        for (orig, got) in snaps.iter().zip(read.iter()) {
            assert_eq!(orig.id, got.id);
            assert_eq!(orig.timestamp, got.timestamp);
        }
    }

    #[test]
    fn test_writer_with_screenshots() {
        let tmp = tempfile::tempdir().unwrap();
        let data_dir = tmp.path();
        let storage_w = crate::fact_stream::storage::FactStreamStorage::new(data_dir);
        let storage_r = crate::fact_stream::storage::FactStreamStorage::new(data_dir);

        let writer = FactStreamWriter::new(storage_w);
        let reader = crate::fact_stream::reader::FactStreamReader::new(storage_r);

        let wc1 = make_snapshot("wc1", 1716287400, TriggerReason::WindowChange);
        writer.append(&wc1).unwrap();
        let visual = writer.write_visual(1716287400, "wc1", b"png1").unwrap();
        match visual {
            VisualRef::Png { path } => assert!(path.ends_with(".png")),
            other => panic!("unexpected visual ref: {:?}", other),
        }

        let hb = make_snapshot("hb1", 1716287430, TriggerReason::Heartbeat);
        writer.append(&hb).unwrap();

        let wc2 = make_snapshot("wc2", 1716287460, TriggerReason::WindowChange);
        writer.append(&wc2).unwrap();
        writer.write_visual(1716287460, "wc2", b"png2").unwrap();

        let read = reader.range(1716287400, 1716287460).unwrap();
        assert_eq!(read.len(), 3);
        assert_eq!(read[0].trigger_reason, TriggerReason::WindowChange);
        assert_eq!(read[1].trigger_reason, TriggerReason::Heartbeat);
        assert_eq!(read[2].trigger_reason, TriggerReason::WindowChange);
    }
}
