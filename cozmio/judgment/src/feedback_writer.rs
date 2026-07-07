// feedback_writer — write user-action feedback records to the perception bus
//
// When a user responds to a foreground intervention (Do / Don't / Skip /
// timeout), this module writes a feedback BusRecordV1 to the bus. The
// record carries the intervention_id in `changelog_ref` so downstream
// consumers can link feedback to the original intervention.

use std::path::Path;

use chrono::Utc;
use cozmio_perception::bus::BusWriter;
use cozmio_perception::bus_schema::{
    BusRecord, BusRecordV1, InterventionKind, JudgmentV1, PerceptionSnapshotV1, UserAction,
};

/// Write a user-action feedback record to the perception bus.
///
/// Creates a minimal `BusRecordV1` where:
/// - `user_action` reflects the user's response (Accept / Reject / Skip)
/// - `intervention_kind` is `Foreground` (feedback from a foreground intervention)
/// - `judgment` is `Hold` (this is a feedback record, not a new judgment)
/// - `changelog_ref` carries the `intervention_id` so downstream consumers
///   can link this feedback to the original intervention
/// - `perception_snapshot` is empty (no perception data at feedback time)
/// - `gate_features`, `exec_result` are `None`
///
/// For v1, a fresh `BusWriter` is created per call. This avoids thread-safety
/// issues with a shared writer — the cost is acceptable because feedback writes
/// are infrequent (once per intervention).
pub fn write_feedback_to_bus(
    data_dir: &Path,
    intervention_id: &str,
    session_id: &str,
    action: UserAction,
) -> Result<u64, String> {
    let record = BusRecord::V1(BusRecordV1 {
        ts: Utc::now(),
        session_id: session_id.to_string(),
        perception_snapshot: PerceptionSnapshotV1 {
            uia_summary: String::new(),
            focused_window: String::new(),
            switch_count_60s: 0,
            text_delta_bytes: 0,
        },
        gate_features: None,
        judgment: JudgmentV1::Hold,
        intervention_kind: InterventionKind::Foreground,
        user_action: action,
        exec_result: None,
        cold_start_flag: false,
        changelog_ref: Some(intervention_id.to_string()),
    });

    let mut writer = BusWriter::new(data_dir);
    writer
        .append(&record)
        .map_err(|e| format!("write feedback to bus: {e}"))
}

/// Map a frontend response string ("do" / "dont" / "skip") to `UserAction`.
pub fn response_to_user_action(response: &str) -> UserAction {
    match response {
        "do" => UserAction::Accept,
        "dont" => UserAction::Reject,
        "skip" => UserAction::Skip,
        _ => {
            log::warn!(
                "[implicit_feedback] unknown response '{}', defaulting to Skip",
                response
            );
            UserAction::Skip
        }
    }
}

// ---------------------------------------------------------------------------
// Tests
// ---------------------------------------------------------------------------

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn response_do_maps_to_accept() {
        assert_eq!(response_to_user_action("do"), UserAction::Accept);
    }

    #[test]
    fn response_dont_maps_to_reject() {
        assert_eq!(response_to_user_action("dont"), UserAction::Reject);
    }

    #[test]
    fn response_skip_maps_to_skip() {
        assert_eq!(response_to_user_action("skip"), UserAction::Skip);
    }

    #[test]
    fn response_unknown_maps_to_skip() {
        assert_eq!(response_to_user_action("unknown"), UserAction::Skip);
    }

    #[test]
    fn response_empty_maps_to_skip() {
        assert_eq!(response_to_user_action(""), UserAction::Skip);
    }

    #[test]
    fn write_feedback_do_produces_accept_record() {
        let dir = tempfile::tempdir().expect("tempdir");
        let result = write_feedback_to_bus(dir.path(), "int-100", "sess-fb", UserAction::Accept);
        assert!(result.is_ok(), "write should succeed: {:?}", result);

        // Read back the bus file and verify the record
        let bus_dir = dir.path().join("bus");
        let bus_file = std::fs::read_dir(&bus_dir)
            .expect("bus dir")
            .next()
            .expect("bus file")
            .expect("entry")
            .path();
        let content = std::fs::read_to_string(&bus_file).expect("read bus file");
        let record: BusRecord = serde_json::from_str(content.trim()).expect("parse bus record");
        let BusRecord::V1(v1) = record;
        assert_eq!(v1.user_action, UserAction::Accept);
        assert_eq!(v1.intervention_kind, InterventionKind::Foreground);
        assert_eq!(v1.judgment, JudgmentV1::Hold);
        assert_eq!(v1.session_id, "sess-fb");
        assert_eq!(v1.changelog_ref, Some("int-100".to_string()));
        assert!(!v1.cold_start_flag);
        assert!(v1.gate_features.is_none());
        assert!(v1.exec_result.is_none());
    }

    #[test]
    fn write_feedback_dont_produces_reject_record() {
        let dir = tempfile::tempdir().expect("tempdir");
        write_feedback_to_bus(dir.path(), "int-200", "sess-fb", UserAction::Reject).expect("write");

        let bus_dir = dir.path().join("bus");
        let bus_file = std::fs::read_dir(&bus_dir)
            .expect("bus dir")
            .next()
            .expect("bus file")
            .expect("entry")
            .path();
        let content = std::fs::read_to_string(&bus_file).expect("read bus file");
        let record: BusRecord = serde_json::from_str(content.trim()).expect("parse bus record");
        let BusRecord::V1(v1) = record;
        assert_eq!(v1.user_action, UserAction::Reject);
        assert_eq!(v1.changelog_ref, Some("int-200".to_string()));
    }

    #[test]
    fn write_feedback_skip_produces_skip_record() {
        let dir = tempfile::tempdir().expect("tempdir");
        write_feedback_to_bus(dir.path(), "int-300", "sess-fb", UserAction::Skip).expect("write");

        let bus_dir = dir.path().join("bus");
        let bus_file = std::fs::read_dir(&bus_dir)
            .expect("bus dir")
            .next()
            .expect("bus file")
            .expect("entry")
            .path();
        let content = std::fs::read_to_string(&bus_file).expect("read bus file");
        let record: BusRecord = serde_json::from_str(content.trim()).expect("parse bus record");
        let BusRecord::V1(v1) = record;
        assert_eq!(v1.user_action, UserAction::Skip);
        assert_eq!(v1.changelog_ref, Some("int-300".to_string()));
    }

    #[test]
    fn write_feedback_multiple_records_append() {
        let dir = tempfile::tempdir().expect("tempdir");
        write_feedback_to_bus(dir.path(), "int-a", "sess-1", UserAction::Accept).expect("write 1");
        write_feedback_to_bus(dir.path(), "int-b", "sess-1", UserAction::Reject).expect("write 2");
        write_feedback_to_bus(dir.path(), "int-c", "sess-1", UserAction::Skip).expect("write 3");

        let bus_dir = dir.path().join("bus");
        let bus_file = std::fs::read_dir(&bus_dir)
            .expect("bus dir")
            .next()
            .expect("bus file")
            .expect("entry")
            .path();
        let content = std::fs::read_to_string(&bus_file).expect("read bus file");
        let lines: Vec<&str> = content.lines().filter(|l| !l.trim().is_empty()).collect();
        assert_eq!(lines.len(), 3, "should have 3 records");

        // Verify each line parses and has correct user_action
        let actions: Vec<UserAction> = lines
            .iter()
            .map(|line| {
                let record: BusRecord = serde_json::from_str(line).expect("parse");
                let BusRecord::V1(v1) = record;
                v1.user_action
            })
            .collect();
        assert_eq!(actions[0], UserAction::Accept);
        assert_eq!(actions[1], UserAction::Reject);
        assert_eq!(actions[2], UserAction::Skip);
    }

    #[test]
    fn write_feedback_perception_snapshot_is_empty() {
        let dir = tempfile::tempdir().expect("tempdir");
        write_feedback_to_bus(dir.path(), "int-400", "sess-fb", UserAction::Accept).expect("write");

        let bus_dir = dir.path().join("bus");
        let bus_file = std::fs::read_dir(&bus_dir)
            .expect("bus dir")
            .next()
            .expect("bus file")
            .expect("entry")
            .path();
        let content = std::fs::read_to_string(&bus_file).expect("read bus file");
        let record: BusRecord = serde_json::from_str(content.trim()).expect("parse");
        let BusRecord::V1(v1) = record;
        assert!(v1.perception_snapshot.uia_summary.is_empty());
        assert!(v1.perception_snapshot.focused_window.is_empty());
        assert_eq!(v1.perception_snapshot.switch_count_60s, 0);
        assert_eq!(v1.perception_snapshot.text_delta_bytes, 0);
    }
}
