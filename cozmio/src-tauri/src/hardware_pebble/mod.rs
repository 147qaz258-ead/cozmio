pub mod commands;
pub mod import;
pub mod paths;
pub mod types;

#[cfg(test)]
mod tests {
    use super::*;
    use std::io::Write;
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
}
