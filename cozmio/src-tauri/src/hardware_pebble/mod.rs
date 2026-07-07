pub mod commands;
pub mod device_connection;
pub mod import;
pub mod paths;
pub mod types;

#[cfg(test)]
mod tests {
    use super::*;
    use tempfile::TempDir;

    fn sample_events_jsonl() -> &'static str {
        r#"{"schema":"cozmio.pebble.event.v1","device_id":"pebble-d1-dev-001","session_id":"boot-1234-pebble-d1-dev-001","seq":1,"ts_ms":1000,"event_type":"firmware_ready"}
{"schema":"cozmio.pebble.event.v1","device_id":"pebble-d1-dev-001","session_id":"boot-1234-pebble-d1-dev-001","seq":2,"ts_ms":2000,"event_type":"session_started"}
{"schema":"cozmio.pebble.event.v1","device_id":"pebble-d1-dev-001","session_id":"boot-1234-pebble-d1-dev-001","seq":3,"ts_ms":3000,"event_type":"privacy_audio_enabled"}
{"schema":"cozmio.pebble.event.v1","device_id":"pebble-d1-dev-001","session_id":"boot-1234-pebble-d1-dev-001","seq":4,"ts_ms":4000,"event_type":"mark_pressed"}
{"schema":"cozmio.pebble.event.v1","device_id":"pebble-d1-dev-001","session_id":"boot-1234-pebble-d1-dev-001","seq":5,"ts_ms":5000,"event_type":"privacy_audio_disabled"}
{"schema":"cozmio.pebble.event.v1","device_id":"pebble-d1-dev-001","session_id":"boot-1234-pebble-d1-dev-001","seq":6,"ts_ms":6000,"event_type":"battery_status","adc_raw":2048,"vbat":3.75,"percent_bucket":50,"charging":false,"full":false}
{"schema":"cozmio.pebble.event.v1","device_id":"pebble-d1-dev-001","session_id":"boot-1234-pebble-d1-dev-001","seq":7,"ts_ms":7000,"event_type":"audio_level","frame":42,"peak":1234,"rms":567.8}
"#
    }

    #[test]
    fn parse_events_jsonl_parses_all_events() {
        let tmp = TempDir::new().unwrap();
        let path = tmp.path().join("test.jsonl");
        std::fs::write(&path, sample_events_jsonl()).unwrap();

        let events = import::parse_events_jsonl(&path).unwrap();
        assert_eq!(events.len(), 7);
        assert_eq!(events[0].event_type.as_deref(), Some("firmware_ready"));
        assert_eq!(events[3].event_type.as_deref(), Some("mark_pressed"));
        assert_eq!(events[5].vbat, Some(3.75));
        assert_eq!(events[6].rms, Some(567.8));
    }

    #[test]
    fn import_session_creates_timeline_and_events() {
        let tmp = TempDir::new().unwrap();
        let source = tmp.path().join("source.jsonl");
        std::fs::write(&source, sample_events_jsonl()).unwrap();

        let data_dir = tmp.path().join("data");
        std::fs::create_dir_all(&data_dir).unwrap();

        let result = import::import_session(&data_dir, &source).unwrap();
        assert_eq!(result.device_id, "pebble-d1-dev-001");
        assert_eq!(result.events_count, 7);
        assert!(!result.source_hash.is_empty());

        // Check files exist
        assert!(std::path::Path::new(&result.timeline_path).exists());
        assert!(std::path::Path::new(&result.events_jsonl_path).exists());

        // Check timeline content
        let timeline = std::fs::read_to_string(&result.timeline_path).unwrap();
        assert!(timeline.contains("mark_pressed"));
        assert!(timeline.contains("privacy_audio_disabled"));
        assert!(timeline.contains("battery_status"));
        assert!(timeline.contains("audio_level"));
    }

    #[test]
    fn parse_empty_file_returns_empty_vec() {
        let tmp = TempDir::new().unwrap();
        let path = tmp.path().join("empty.jsonl");
        std::fs::write(&path, "").unwrap();

        let events = import::parse_events_jsonl(&path).unwrap();
        assert!(events.is_empty());
    }

    #[test]
    fn import_session_empty_file_returns_error() {
        let tmp = TempDir::new().unwrap();
        let source = tmp.path().join("empty.jsonl");
        std::fs::write(&source, "").unwrap();

        let data_dir = tmp.path().join("data");
        let result = import::import_session(&data_dir, &source);
        assert!(result.is_err());
    }

    #[test]
    fn import_session_rejects_unsafe_storage_ids() {
        let tmp = TempDir::new().unwrap();
        let source = tmp.path().join("unsafe.jsonl");
        std::fs::write(
            &source,
            r#"{"device_id":"..","session_id":"boot-123","event_type":"mark_pressed"}"#,
        )
        .unwrap();

        let data_dir = tmp.path().join("data");
        let err = import::import_session(&data_dir, &source).unwrap_err();
        assert!(err.contains("device_id"));
        assert!(!data_dir.join("hardware_sessions").join("..").exists());
    }

    #[test]
    fn import_events_for_session_rejects_mismatched_event_session() {
        let tmp = TempDir::new().unwrap();
        let event = types::PebbleEvent {
            schema: None,
            device_id: Some("pebble-d1-dev-001".to_string()),
            session_id: Some("other-session".to_string()),
            seq: None,
            ts_ms: Some(1),
            event_type: Some("mark_pressed".to_string()),
            frame: None,
            peak: None,
            rms: None,
            adc_raw: None,
            vbat: None,
            percent_bucket: None,
            charging: None,
            full: None,
            status: None,
            action: None,
            ..Default::default()
        };

        let err = import::import_events_for_session(
            tmp.path(),
            "pebble-d1-dev-001",
            "boot-123",
            vec![event],
        )
        .unwrap_err();
        assert!(err.contains("event session_id mismatch"));
    }

    #[test]
    fn import_events_for_session_binds_missing_event_ids() {
        let tmp = TempDir::new().unwrap();
        let event = types::PebbleEvent {
            schema: None,
            device_id: None,
            session_id: None,
            seq: None,
            ts_ms: Some(1),
            event_type: Some("mark_pressed".to_string()),
            frame: None,
            peak: None,
            rms: None,
            adc_raw: None,
            vbat: None,
            percent_bucket: None,
            charging: None,
            full: None,
            status: None,
            action: None,
            ..Default::default()
        };

        let result = import::import_events_for_session(
            tmp.path(),
            "pebble-d1-dev-001",
            "boot-123",
            vec![event],
        )
        .unwrap();
        let read_back =
            import::parse_events_jsonl(std::path::Path::new(&result.events_jsonl_path)).unwrap();
        assert_eq!(read_back[0].device_id.as_deref(), Some("pebble-d1-dev-001"));
        assert_eq!(read_back[0].session_id.as_deref(), Some("boot-123"));
    }

    #[test]
    fn import_audio_copies_manifest_and_chunks() {
        let tmp = TempDir::new().unwrap();
        let source_audio = tmp.path().join("audio");
        std::fs::create_dir_all(&source_audio).unwrap();
        std::fs::write(source_audio.join("chunk_0000.raw"), [1_u8, 2, 3, 4]).unwrap();
        std::fs::write(
            source_audio.join("audio_manifest.jsonl"),
            r#"{"chunk_id":0,"file":"chunk_0000.raw","start_frame":0,"end_frame":0,"start_ts_ms":1000,"end_ts_ms":1016,"sample_rate":16000,"bits":32,"channels":1}"#,
        )
        .unwrap();

        let data_dir = tmp.path().join("data");
        let copied =
            import::import_audio(&data_dir, "pebble-d1-dev-001", "boot-123", &source_audio)
                .unwrap();

        assert_eq!(copied, 1);
        assert!(paths::audio_manifest_path(&data_dir, "pebble-d1-dev-001", "boot-123").exists());
        assert!(paths::audio_chunk_path(&data_dir, "pebble-d1-dev-001", "boot-123", 0).exists());
    }

    #[test]
    fn import_audio_rejects_missing_chunk() {
        let tmp = TempDir::new().unwrap();
        let source_audio = tmp.path().join("audio");
        std::fs::create_dir_all(&source_audio).unwrap();
        std::fs::write(
            source_audio.join("audio_manifest.jsonl"),
            r#"{"chunk_id":0,"file":"chunk_0000.raw","start_frame":0,"end_frame":0,"start_ts_ms":1000,"end_ts_ms":1016,"sample_rate":16000,"bits":32,"channels":1}"#,
        )
        .unwrap();

        let result = import::import_audio(
            &tmp.path().join("data"),
            "pebble-d1-dev-001",
            "boot-123",
            &source_audio,
        );
        assert!(result.is_err());
    }

    #[test]
    fn import_audio_rejects_unsafe_storage_ids() {
        let tmp = TempDir::new().unwrap();
        let source_audio = tmp.path().join("audio");
        std::fs::create_dir_all(&source_audio).unwrap();

        let result =
            import::import_audio(&tmp.path().join("data"), "..", "boot-123", &source_audio);
        assert!(result.unwrap_err().contains("device_id"));
    }

    #[test]
    fn write_audio_chunk_from_device_rejects_byte_size_mismatch() {
        let tmp = TempDir::new().unwrap();
        let chunk = types::AudioChunkMeta {
            chunk_id: 0,
            file: "chunk_0000.raw".to_string(),
            start_frame: 0,
            end_frame: 0,
            start_ts_ms: 1000,
            end_ts_ms: 1016,
            sample_rate: 16000,
            bits: 32,
            channels: 1,
            byte_size: Some(8),
            cumulative_bytes: Some(8),
            duration_ms: Some(16),
            crc32: None,
        };

        let err = import::write_audio_chunk_from_device(
            tmp.path(),
            "pebble-d1-dev-001",
            "boot-123",
            &chunk,
            &[1_u8, 2, 3, 4],
        )
        .unwrap_err();

        assert!(err.contains("byte_size mismatch"));
    }

    #[test]
    fn parse_audio_manifest_text_preserves_crc32() {
        let body = r#"{"chunk_id":0,"file":"chunk_0000.raw","start_frame":0,"end_frame":1,"start_ts_ms":1,"end_ts_ms":2,"sample_rate":16000,"bits":32,"channels":1,"byte_size":4,"crc32":"8570e973"}"#;

        let chunks = import::parse_audio_manifest_text(body).unwrap();

        assert_eq!(chunks.len(), 1);
        assert_eq!(chunks[0].crc32.as_deref(), Some("8570e973"));
    }

    #[test]
    fn write_audio_chunk_from_device_rejects_crc32_mismatch() {
        let tmp = TempDir::new().unwrap();
        let chunk = types::AudioChunkMeta {
            chunk_id: 0,
            file: "chunk_0000.raw".to_string(),
            start_frame: 0,
            end_frame: 0,
            start_ts_ms: 1000,
            end_ts_ms: 1016,
            sample_rate: 16000,
            bits: 32,
            channels: 1,
            byte_size: Some(4),
            cumulative_bytes: Some(4),
            duration_ms: Some(16),
            crc32: Some("00000000".to_string()),
        };

        let err = import::write_audio_chunk_from_device(
            tmp.path(),
            "pebble-d1-dev-001",
            "boot-123",
            &chunk,
            b"raw!",
        )
        .unwrap_err();

        assert!(err.contains("crc32 mismatch"));
    }
}
