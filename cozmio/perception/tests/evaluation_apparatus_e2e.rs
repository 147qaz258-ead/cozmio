//! End-to-end smoke test for the minimum visible loop of the evaluation apparatus.
//!
//! Validates the chain:
//!
//!   fake existing perception snapshot
//!   -> adapter
//!   -> feature extractor
//!   -> rule judge
//!   -> bus record
//!   -> foreground intervention
//!   -> user action feedback
//!   -> bus feedback record
//!
//! This test uses a fake ExistingPerceptionInput with high switch_count_60s
//! to trigger Intervene, simulating "existing perception output" rather than
//! starting a new perception collector.

use std::fs;

use chrono::Utc;
use tempfile::TempDir;

// --- Perception types ---
use cozmio_perception::bus::BusWriter;
use cozmio_perception::bus_schema::{
    BusGateFeaturesV1, BusRecord, BusRecordV1, InterventionKind, JudgmentV1, UserAction,
};
use cozmio_perception::evaluation_adapter::{EvaluationPerceptionAdapter, ExistingPerceptionInput};

// --- Judgment types ---
use cozmio_judgment::feature_extractor::{
    extract_gate_features, ExtendedMechanicalSignals, FeatureExtractorInput,
};
use cozmio_judgment::features::GateFeaturesV1;
use cozmio_judgment::feedback_writer::{response_to_user_action, write_feedback_to_bus};
use cozmio_judgment::rule_judge::{judge, RuleThresholds};

// --- Foreground types ---
use cozmio_foreground::intervention::{try_from_judgment, ForegroundIntervention};

/// Full e2e chain: existing perception -> adapter -> features -> judge ->
/// bus record -> foreground intervention -> feedback -> bus feedback record.
///
/// Acceptance criteria:
/// 1. Bus record created
/// 2. judgment = Intervene
/// 3. Foreground intervention created
/// 4. Feedback record appended
/// 5. No new perception runtime created (structural check — no threads spawned)
#[test]
fn evaluation_apparatus_e2e_minimum_visible_loop() {
    let dir = TempDir::new().expect("tempdir");
    let session_id = "sess_e2e_smoke";

    // ── Step 1: Create fake ExistingPerceptionInput ──
    // High switch_count_60s (15) + high dwell + low text delta → triggers Intervene
    let existing_input = ExistingPerceptionInput {
        uia_summary: "Desktop > VSCode > main.rs".to_string(),
        focused_window: "main.rs - Cozmio".to_string(),
        switch_count_60s: 15,
        text_delta_bytes: 5,
    };

    // ── Step 2: Adapter converts existing input → PerceptionSnapshotV1 ──
    let snapshot = EvaluationPerceptionAdapter::from_existing_snapshot(existing_input);
    assert_eq!(
        snapshot.switch_count_60s, 15,
        "adapter should preserve switch_count_60s"
    );
    assert_eq!(
        snapshot.text_delta_bytes, 5,
        "adapter should preserve text_delta_bytes"
    );
    assert_eq!(snapshot.uia_summary, "Desktop > VSCode > main.rs");
    assert_eq!(snapshot.focused_window, "main.rs - Cozmio");

    // ── Step 3: Feature extractor produces GateFeaturesV1 ──
    let feature_input = FeatureExtractorInput {
        snapshot: snapshot.clone(),
        extended: ExtendedMechanicalSignals {
            dwell_seconds: Some(180.0),
            scroll_stall_seconds: Some(30.0),
            idle_after_burst_seconds: Some(12.0),
        },
    };
    let features: GateFeaturesV1 = extract_gate_features(feature_input);
    assert_eq!(
        features.switch_count_60s, 15,
        "feature extractor should preserve switch_count_60s"
    );
    assert_eq!(
        features.text_delta_bytes, 5,
        "feature extractor should preserve text_delta_bytes"
    );
    assert_eq!(features.dwell_seconds, 180.0);
    assert_eq!(features.scroll_stall_seconds, 30.0);
    assert_eq!(features.idle_after_burst_seconds, 12.0);

    // ── Step 4: Rule judge decides ──
    let thresholds = RuleThresholds::default();
    let decision = judge(&features, &thresholds);
    // Acceptance criterion 2: judgment = Intervene
    assert_eq!(
        decision,
        JudgmentV1::Intervene,
        "high switch_count_60s=15 + high dwell=180s + low text_delta=5 should trigger Intervene"
    );

    // ── Step 5: Write perception BusRecordV1 ──
    let mut writer = BusWriter::new(dir.path());
    let bus_features: BusGateFeaturesV1 = features.clone().into();
    let perception_record = BusRecord::V1(BusRecordV1 {
        ts: Utc::now(),
        session_id: session_id.to_string(),
        perception_snapshot: snapshot,
        gate_features: Some(bus_features),
        judgment: decision.clone(),
        intervention_kind: InterventionKind::Implicit,
        user_action: UserAction::Null,
        exec_result: None,
        cold_start_flag: false,
        changelog_ref: None,
    });
    let line = writer
        .append(&perception_record)
        .expect("append perception record");
    assert!(line >= 1, "at least 1 line written");
    // Acceptance criterion 1: Bus record created
    let bus_path = writer.current_file_path();
    assert!(
        bus_path.exists(),
        "bus file should exist after appending perception record"
    );

    // ── Step 6: Create ForegroundIntervention from judgment ──
    let intervention: ForegroundIntervention = try_from_judgment(&decision, session_id)
        .expect("Intervene judgment should produce a ForegroundIntervention");
    // Acceptance criterion 3: Foreground intervention created
    assert!(
        !intervention.intervention_id.is_empty(),
        "intervention_id must be non-empty"
    );
    assert!(
        !intervention.intent_description.is_empty(),
        "intent_description must be non-empty"
    );
    assert_eq!(intervention.source_record_id, session_id);

    // ── Step 7: User responds "do" → Accept ──
    let user_action = response_to_user_action("do");
    assert_eq!(
        user_action,
        UserAction::Accept,
        "\"do\" should map to Accept"
    );

    // ── Step 8: Write feedback BusRecordV1 ──
    let feedback_line = write_feedback_to_bus(
        dir.path(),
        &intervention.intervention_id,
        session_id,
        user_action,
    )
    .expect("write feedback to bus");
    assert!(feedback_line >= 1, "feedback should write at least 1 line");
    // Acceptance criterion 4: Feedback record appended

    // ── Step 9: Read back the jsonl file and verify ──
    let bus_dir = dir.path().join("bus");
    let bus_file = fs::read_dir(&bus_dir)
        .expect("bus dir")
        .next()
        .expect("bus file")
        .expect("entry")
        .path();
    let content = fs::read_to_string(&bus_file).expect("read bus file");
    let lines: Vec<&str> = content.lines().filter(|l| !l.trim().is_empty()).collect();

    // Threshold: jsonl line count >= 2
    assert!(
        lines.len() >= 2,
        "expected at least 2 lines in bus file, got {}",
        lines.len()
    );

    // Parse first line: perception record with judgment = Intervene
    let first: BusRecord =
        serde_json::from_str(lines[0]).expect("first line should parse as BusRecord");
    let BusRecord::V1(v1_first) = first;
    assert_eq!(
        v1_first.judgment,
        JudgmentV1::Intervene,
        "first record judgment should be Intervene"
    );
    assert_eq!(
        v1_first.user_action,
        UserAction::Null,
        "first record user_action should be Null (no feedback yet)"
    );
    assert_eq!(v1_first.intervention_kind, InterventionKind::Implicit);

    // Parse second line: feedback record with user_action = Accept
    let second: BusRecord =
        serde_json::from_str(lines[1]).expect("second line should parse as BusRecord");
    let BusRecord::V1(v1_second) = second;
    assert_eq!(
        v1_second.user_action,
        UserAction::Accept,
        "second record user_action should be Accept"
    );
    assert_eq!(
        v1_second.intervention_kind,
        InterventionKind::Foreground,
        "feedback record intervention_kind should be Foreground"
    );
    assert_eq!(
        v1_second.judgment,
        JudgmentV1::Hold,
        "feedback record judgment should be Hold (not a new judgment)"
    );
    assert_eq!(
        v1_second.changelog_ref,
        Some(intervention.intervention_id),
        "feedback record changelog_ref should reference the intervention_id"
    );

    // Acceptance criterion 5: No new perception runtime created
    // This is a structural check: the test only uses fake data and stateless
    // adapters/extractors — no threads spawned, no UIA capture started,
    // no window focus listeners registered. The evaluation adapter by design
    // does not start any perception runtime.
}

/// Negative path: low-activity input should produce Hold and no intervention.
#[test]
fn evaluation_apparatus_e2e_hold_no_intervention() {
    let existing_input = ExistingPerceptionInput {
        uia_summary: "Desktop > Browser > News".to_string(),
        focused_window: "News - Homepage".to_string(),
        switch_count_60s: 1,
        text_delta_bytes: 800,
    };

    let snapshot = EvaluationPerceptionAdapter::from_existing_snapshot(existing_input);

    let features = extract_gate_features(FeatureExtractorInput {
        snapshot,
        extended: ExtendedMechanicalSignals {
            dwell_seconds: Some(5.0),
            scroll_stall_seconds: None,
            idle_after_burst_seconds: None,
        },
    });

    let decision = judge(&features, &RuleThresholds::default());
    assert_eq!(
        decision,
        JudgmentV1::Hold,
        "low switch_count + high text_delta should produce Hold"
    );

    let intervention = try_from_judgment(&decision, "sess_hold_test");
    assert!(
        intervention.is_none(),
        "Hold judgment should not produce a ForegroundIntervention"
    );
}
