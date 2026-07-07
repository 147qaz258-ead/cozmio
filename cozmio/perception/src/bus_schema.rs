//! Bus record schema — versioned, typed, serde-compatible.
//!
//! Bronze-layer wire format for perception bus events.
//! Every field is compile-time typed; no HashMap<String, f64>.

use chrono::{DateTime, Utc};
use serde::{Deserialize, Serialize};

// ---------------------------------------------------------------------------
// Top-level versioned enum
// ---------------------------------------------------------------------------

/// Version-tagged bus record. New versions add enum variants.
#[derive(Debug, Clone, Serialize, Deserialize)]
#[serde(tag = "version", content = "data")]
pub enum BusRecord {
    V1(BusRecordV1),
}

// ---------------------------------------------------------------------------
// BusRecordV1
// ---------------------------------------------------------------------------

/// Complete perception-bus record for version 1.
#[derive(Debug, Clone, Serialize, Deserialize)]
#[serde(rename_all = "camelCase")]
pub struct BusRecordV1 {
    /// Timestamp of this record.
    pub ts: DateTime<Utc>,
    /// Session identifier.
    pub session_id: String,
    /// Perception data captured at this moment.
    pub perception_snapshot: PerceptionSnapshotV1,
    /// Mechanical gate features (may be absent before judgment runs).
    pub gate_features: Option<BusGateFeaturesV1>,
    /// The intervene/hold decision.
    pub judgment: JudgmentV1,
    /// What kind of intervention was produced.
    pub intervention_kind: InterventionKind,
    /// User's response to the intervention.
    pub user_action: UserAction,
    /// Execution result if an action was taken.
    pub exec_result: Option<ExecResultV1>,
    /// Whether this record was during the cold-start period.
    pub cold_start_flag: bool,
    /// Reference to changelog entry if consumed by induction engine.
    pub changelog_ref: Option<String>,
}

// ---------------------------------------------------------------------------
// Supporting structs
// ---------------------------------------------------------------------------

/// Perception snapshot at the moment of the bus event.
#[derive(Debug, Clone, Serialize, Deserialize)]
#[serde(rename_all = "camelCase")]
pub struct PerceptionSnapshotV1 {
    /// UIA tree summary.
    pub uia_summary: String,
    /// Currently focused window title.
    pub focused_window: String,
    /// Window switches in the last 60 seconds.
    pub switch_count_60s: u32,
    /// Text change in bytes (negative for deletions).
    pub text_delta_bytes: i64,
}

/// Local mirror of GateFeaturesV1 from the judgment crate.
///
/// Defined here to avoid a circular dependency (judgment depends on
/// perception, so perception cannot depend on judgment).
#[derive(Debug, Clone, Serialize, Deserialize)]
#[serde(rename_all = "camelCase")]
pub struct BusGateFeaturesV1 {
    pub dwell_seconds: f64,
    pub switch_count_60s: u32,
    pub text_delta_bytes: i64,
    pub scroll_stall_seconds: f64,
    pub idle_after_burst_seconds: f64,
}

/// The intervene/hold decision.
#[derive(Debug, Clone, Serialize, Deserialize, PartialEq)]
#[serde(rename_all = "snake_case")]
pub enum JudgmentV1 {
    Intervene,
    Hold,
}

/// What kind of intervention was produced.
#[derive(Debug, Clone, Serialize, Deserialize, PartialEq)]
#[serde(rename_all = "snake_case")]
pub enum InterventionKind {
    Implicit,
    Foreground,
    None,
}

/// User's response to the intervention.
#[derive(Debug, Clone, Serialize, Deserialize, PartialEq)]
#[serde(rename_all = "snake_case")]
pub enum UserAction {
    Accept,
    Reject,
    Skip,
    Null,
}

/// Execution result when an action was taken.
#[derive(Debug, Clone, Serialize, Deserialize)]
#[serde(rename_all = "camelCase")]
pub struct ExecResultV1 {
    /// Whether execution succeeded.
    pub success: bool,
    /// Brief summary of what happened.
    pub summary: String,
    /// Execution duration in milliseconds.
    pub duration_ms: u64,
}

// ---------------------------------------------------------------------------
// Tests
// ---------------------------------------------------------------------------

#[cfg(test)]
mod tests {
    use super::*;
    use chrono::Utc;

    fn sample_bus_record_v1() -> BusRecordV1 {
        BusRecordV1 {
            ts: "2026-07-02T12:00:00Z".parse().unwrap(),
            session_id: "sess_abc123".to_string(),
            perception_snapshot: PerceptionSnapshotV1 {
                uia_summary: "Desktop > Chrome > Gmail".to_string(),
                focused_window: "Gmail - Inbox".to_string(),
                switch_count_60s: 3,
                text_delta_bytes: 42,
            },
            gate_features: Some(BusGateFeaturesV1 {
                dwell_seconds: 12.5,
                switch_count_60s: 3,
                text_delta_bytes: 42,
                scroll_stall_seconds: 0.0,
                idle_after_burst_seconds: 5.2,
            }),
            judgment: JudgmentV1::Intervene,
            intervention_kind: InterventionKind::Foreground,
            user_action: UserAction::Accept,
            exec_result: Some(ExecResultV1 {
                success: true,
                summary: "Drafted reply".to_string(),
                duration_ms: 1200,
            }),
            cold_start_flag: false,
            changelog_ref: Some("changelog/2026-07-02#entry-5".to_string()),
        }
    }

    #[test]
    fn bus_record_v1_roundtrip() {
        let record = sample_bus_record_v1();
        let wrapped = BusRecord::V1(record);
        let json = serde_json::to_string(&wrapped).unwrap();
        let deserialized: BusRecord = serde_json::from_str(&json).unwrap();

        let BusRecord::V1(inner) = deserialized;

        assert_eq!(inner.session_id, "sess_abc123");
        assert_eq!(inner.perception_snapshot.switch_count_60s, 3);
        assert_eq!(inner.perception_snapshot.text_delta_bytes, 42);
        assert_eq!(inner.judgment, JudgmentV1::Intervene);
        assert_eq!(inner.intervention_kind, InterventionKind::Foreground);
        assert_eq!(inner.user_action, UserAction::Accept);
        assert!(inner.exec_result.is_some());
        assert!(inner.exec_result.unwrap().success);
        assert!(!inner.cold_start_flag);
        assert!(inner.changelog_ref.is_some());
    }

    #[test]
    fn bus_record_v1_all_fields_present_in_json() {
        let record = sample_bus_record_v1();
        let wrapped = BusRecord::V1(record);
        let json = serde_json::to_string(&wrapped).unwrap();
        let obj: serde_json::Value = serde_json::from_str(&json).unwrap();

        // Top-level version tag
        assert_eq!(obj["version"], "V1");

        // All BusRecordV1 fields must appear in camelCase
        let data = &obj["data"];
        assert!(data.get("ts").is_some(), "missing ts");
        assert!(data.get("sessionId").is_some(), "missing sessionId");
        assert!(
            data.get("perceptionSnapshot").is_some(),
            "missing perceptionSnapshot"
        );
        assert!(data.get("gateFeatures").is_some(), "missing gateFeatures");
        assert!(data.get("judgment").is_some(), "missing judgment");
        assert!(
            data.get("interventionKind").is_some(),
            "missing interventionKind"
        );
        assert!(data.get("userAction").is_some(), "missing userAction");
        assert!(data.get("execResult").is_some(), "missing execResult");
        assert!(data.get("coldStartFlag").is_some(), "missing coldStartFlag");
        assert!(data.get("changelogRef").is_some(), "missing changelogRef");

        // PerceptionSnapshotV1 fields
        let snap = &data["perceptionSnapshot"];
        assert!(snap.get("uiaSummary").is_some(), "missing uiaSummary");
        assert!(snap.get("focusedWindow").is_some(), "missing focusedWindow");
        assert!(
            snap.get("switchCount60s").is_some(),
            "missing switchCount60s"
        );
        assert!(
            snap.get("textDeltaBytes").is_some(),
            "missing textDeltaBytes"
        );

        // BusGateFeaturesV1 fields
        let gate = &data["gateFeatures"];
        assert!(gate.get("dwellSeconds").is_some(), "missing dwellSeconds");
        assert!(
            gate.get("switchCount60s").is_some(),
            "missing gate switchCount60s"
        );
        assert!(
            gate.get("textDeltaBytes").is_some(),
            "missing gate textDeltaBytes"
        );
        assert!(
            gate.get("scrollStallSeconds").is_some(),
            "missing scrollStallSeconds"
        );
        assert!(
            gate.get("idleAfterBurstSeconds").is_some(),
            "missing idleAfterBurstSeconds"
        );

        // ExecResultV1 fields
        let exec = &data["execResult"];
        assert!(exec.get("success").is_some(), "missing success");
        assert!(exec.get("summary").is_some(), "missing summary");
        assert!(exec.get("durationMs").is_some(), "missing durationMs");
    }

    #[test]
    fn bus_record_v1_optional_fields_none() {
        let record = BusRecordV1 {
            ts: Utc::now(),
            session_id: "sess_minimal".to_string(),
            perception_snapshot: PerceptionSnapshotV1 {
                uia_summary: "".to_string(),
                focused_window: "".to_string(),
                switch_count_60s: 0,
                text_delta_bytes: 0,
            },
            gate_features: None,
            judgment: JudgmentV1::Hold,
            intervention_kind: InterventionKind::None,
            user_action: UserAction::Null,
            exec_result: None,
            cold_start_flag: true,
            changelog_ref: None,
        };
        let wrapped = BusRecord::V1(record);
        let json = serde_json::to_string(&wrapped).unwrap();
        let deserialized: BusRecord = serde_json::from_str(&json).unwrap();

        let BusRecord::V1(inner) = deserialized;

        assert!(inner.gate_features.is_none());
        assert!(inner.exec_result.is_none());
        assert!(inner.changelog_ref.is_none());
        assert!(inner.cold_start_flag);
        assert_eq!(inner.judgment, JudgmentV1::Hold);
        assert_eq!(inner.intervention_kind, InterventionKind::None);
        assert_eq!(inner.user_action, UserAction::Null);
    }

    #[test]
    fn version_mismatch_returns_err() {
        // JSON with an unknown version tag should fail to deserialize.
        let bad_json = r#"{"version":"V999","data":{}}"#;
        let result: Result<BusRecord, _> = serde_json::from_str(bad_json);
        assert!(
            result.is_err(),
            "Expected deserialize error for unknown version"
        );
    }

    #[test]
    fn judgment_v1_variants_roundtrip() {
        for variant in &[JudgmentV1::Intervene, JudgmentV1::Hold] {
            let json = serde_json::to_string(variant).unwrap();
            let back: JudgmentV1 = serde_json::from_str(&json).unwrap();
            assert_eq!(*variant, back);
        }
    }

    #[test]
    fn intervention_kind_variants_roundtrip() {
        for variant in &[
            InterventionKind::Implicit,
            InterventionKind::Foreground,
            InterventionKind::None,
        ] {
            let json = serde_json::to_string(variant).unwrap();
            let back: InterventionKind = serde_json::from_str(&json).unwrap();
            assert_eq!(*variant, back);
        }
    }

    #[test]
    fn user_action_variants_roundtrip() {
        for variant in &[
            UserAction::Accept,
            UserAction::Reject,
            UserAction::Skip,
            UserAction::Null,
        ] {
            let json = serde_json::to_string(variant).unwrap();
            let back: UserAction = serde_json::from_str(&json).unwrap();
            assert_eq!(*variant, back);
        }
    }

    #[test]
    fn bus_gate_features_v1_roundtrip() {
        let features = BusGateFeaturesV1 {
            dwell_seconds: 10.0,
            switch_count_60s: 5,
            text_delta_bytes: -100,
            scroll_stall_seconds: 2.5,
            idle_after_burst_seconds: 0.0,
        };
        let json = serde_json::to_string(&features).unwrap();
        let back: BusGateFeaturesV1 = serde_json::from_str(&json).unwrap();
        assert_eq!(features.dwell_seconds, back.dwell_seconds);
        assert_eq!(features.switch_count_60s, back.switch_count_60s);
        assert_eq!(features.text_delta_bytes, back.text_delta_bytes);
        assert_eq!(features.scroll_stall_seconds, back.scroll_stall_seconds);
        assert_eq!(
            features.idle_after_burst_seconds,
            back.idle_after_burst_seconds
        );
    }

    #[test]
    fn exec_result_v1_roundtrip() {
        let result = ExecResultV1 {
            success: false,
            summary: "Timed out".to_string(),
            duration_ms: 5000,
        };
        let json = serde_json::to_string(&result).unwrap();
        let back: ExecResultV1 = serde_json::from_str(&json).unwrap();
        assert_eq!(result.success, back.success);
        assert_eq!(result.summary, back.summary);
        assert_eq!(result.duration_ms, back.duration_ms);
    }

    #[test]
    fn perception_snapshot_v1_roundtrip() {
        let snap = PerceptionSnapshotV1 {
            uia_summary: "Desktop > VSCode".to_string(),
            focused_window: "main.rs - Cozmio".to_string(),
            switch_count_60s: 1,
            text_delta_bytes: -50,
        };
        let json = serde_json::to_string(&snap).unwrap();
        let back: PerceptionSnapshotV1 = serde_json::from_str(&json).unwrap();
        assert_eq!(snap.uia_summary, back.uia_summary);
        assert_eq!(snap.focused_window, back.focused_window);
        assert_eq!(snap.switch_count_60s, back.switch_count_60s);
        assert_eq!(snap.text_delta_bytes, back.text_delta_bytes);
    }
}
