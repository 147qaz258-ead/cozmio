//! Cross-crate integration test: Evaluation Apparatus end-to-end call chain.
//!
//! Validates that the 4 crates (perception → judgment → foreground → induction)
//! can be composed in the real call order:
//!
//!   1. Perception captures snapshot → BusRecordV1
//!   2. Judgment extracts features → rule_judge decides → BusWriter appends
//!   3. Implicit feedback records user action → updates BusRecord
//!   4. Foreground tiers action → generates intent description → confirmation model
//!   5. Cold start gates foreground interventions
//!   6. Induction pulls reject records for weekly review

use std::fs;

use chrono::Utc;
use tempfile::TempDir;

// --- Perception types ---
use cozmio_perception::bus::BusWriter;
use cozmio_perception::bus_schema::{
    BusGateFeaturesV1, BusRecord, BusRecordV1, InterventionKind, JudgmentV1, PerceptionSnapshotV1,
    UserAction,
};
use cozmio_perception::privacy_gate::PrivacyGate;

// --- Judgment types ---
use cozmio_judgment::features::GateFeaturesV1;
use cozmio_judgment::implicit_feedback::ImplicitFeedbackCollector;
use cozmio_judgment::rule_judge::{judge, RuleThresholds};
use cozmio_judgment::vector_judge;

// --- Foreground types ---
use cozmio_foreground::cold_start::{evaluate_cold_start, ColdStartConfig};
use cozmio_foreground::prompt::generate_intent_description;
use cozmio_foreground::tiering::{tier_action, ActionTier, TieringManifest};
use cozmio_foreground::ui::{ConfirmationResult, ForegroundConfirmation, MuteSwitch};

// --- Induction types ---
use cozmio_induction::weekly_review;

/// Full chain: perception capture → judgment → bus append → feedback → induction pull
#[test]
fn full_chain_perception_to_judgment_to_bus_to_induction() {
    let dir = TempDir::new().expect("tempdir");
    let mut writer = BusWriter::new(dir.path());

    // Step 1: Perception captures a snapshot (simulated)
    let snapshot = PerceptionSnapshotV1 {
        uia_summary: "Desktop > VSCode > main.rs".to_string(),
        focused_window: "main.rs - Cozmio".to_string(),
        switch_count_60s: 9,  // above threshold
        text_delta_bytes: 10, // very low output
    };

    // Step 2: Judgment extracts features and decides
    let features = GateFeaturesV1 {
        dwell_seconds: 150.0,
        switch_count_60s: 9,
        text_delta_bytes: 10,
        scroll_stall_seconds: 0.0,
        idle_after_burst_seconds: 0.0,
    };
    let thresholds = RuleThresholds::default();
    let decision = judge(&features, &thresholds);
    assert_eq!(
        decision,
        JudgmentV1::Intervene,
        "high switch + high dwell should trigger Intervene"
    );

    // Step 3: Build BusRecord with features + judgment
    let bus_features: BusGateFeaturesV1 = features.clone().into();
    let record = BusRecord::V1(BusRecordV1 {
        ts: Utc::now(),
        session_id: "sess_integration".to_string(),
        perception_snapshot: snapshot,
        gate_features: Some(bus_features),
        judgment: decision,
        intervention_kind: InterventionKind::Implicit,
        user_action: UserAction::Null,
        exec_result: None,
        cold_start_flag: false,
        changelog_ref: None,
    });

    // Step 4: Append to bus
    let line = writer.append(&record).expect("append should succeed");
    assert!(line >= 1, "at least 1 line written");

    // Step 5: User follows through → implicit feedback
    let mut feedback = ImplicitFeedbackCollector::new();
    let action = feedback.on_user_follow_through("intervention_001");
    assert!(action.is_some(), "first feedback should be recorded");
    assert_eq!(
        feedback.get_action("intervention_001"),
        Some(&UserAction::Accept)
    );

    // Step 6: Append updated record with user_action
    let record_with_feedback = BusRecord::V1(BusRecordV1 {
        ts: Utc::now(),
        session_id: "sess_integration".to_string(),
        perception_snapshot: PerceptionSnapshotV1 {
            uia_summary: "Desktop > VSCode > main.rs".to_string(),
            focused_window: "main.rs - Cozmio".to_string(),
            switch_count_60s: 9,
            text_delta_bytes: 10,
        },
        gate_features: Some(features.clone().into()),
        judgment: JudgmentV1::Intervene,
        intervention_kind: InterventionKind::Implicit,
        user_action: UserAction::Accept,
        exec_result: None,
        cold_start_flag: false,
        changelog_ref: None,
    });
    writer
        .append(&record_with_feedback)
        .expect("append feedback record");

    // Step 7: Induction pulls reject records (none in this case — we only wrote Accept)
    let bus_dir = dir.path().join("bus");
    let rejects = weekly_review::pull_reject_records(&bus_dir, 0);
    assert_eq!(rejects.len(), 0, "no reject records expected");
}

/// Chain: judgment decides Hold → foreground tiers as ReadOnly → no confirmation needed
#[test]
fn chain_hold_readonly_no_foreground() {
    let features = GateFeaturesV1 {
        dwell_seconds: 5.0,
        switch_count_60s: 1,
        text_delta_bytes: 500,
        scroll_stall_seconds: 0.0,
        idle_after_burst_seconds: 0.0,
    };
    let thresholds = RuleThresholds::default();
    let decision = judge(&features, &thresholds);
    assert_eq!(decision, JudgmentV1::Hold, "low values should produce Hold");

    // Action is a search → ReadOnly → no foreground confirmation
    let manifest = TieringManifest::default();
    let tier = tier_action("search", &manifest);
    assert_eq!(tier, ActionTier::ReadOnly);
}

/// Chain: state-changing action → foreground confirmation with intent description
#[test]
fn chain_state_changing_foreground_confirmation() {
    let manifest = TieringManifest::default();
    let tier = tier_action("file_edit", &manifest);
    assert_eq!(tier, ActionTier::StateChanging);

    // Generate intent description
    let desc =
        generate_intent_description("修改", "main.rs 的第 42 行", "重构函数签名以匹配新接口");
    assert!(!desc.is_empty(), "intent description must not be empty");
    assert!(desc.contains("main.rs"), "should mention the target");

    // Build confirmation model
    let confirmation = ForegroundConfirmation::new(desc.clone(), tier);
    assert_eq!(confirmation.intent_description, desc);

    // Timeout → Skip (static method)
    let timeout_result = ConfirmationResult::timeout_result();
    assert_eq!(timeout_result.action, UserAction::Skip);
    assert!(
        timeout_result.mute_switch.is_none(),
        "timeout has no mute switch"
    );
}

/// Chain: cold start gates foreground interventions
#[test]
fn chain_cold_start_limits_foreground() {
    let config = ColdStartConfig::default();
    // Simulate app just started (0 seconds ago → 0 hours)
    let state = evaluate_cold_start(0.0, Some(&config));
    assert!(state.in_cold_start, "should be in cold start period");
    assert_eq!(state.foreground_intervention_limit, 5, "default max is 5");

    // After 25 hours, cold start is over
    let state_after = evaluate_cold_start(25.0, Some(&config));
    assert!(
        !state_after.in_cold_start,
        "should be past cold start after 24h"
    );
}

/// Chain: vector judge stub is compatible with rule judge interface
#[test]
fn chain_vector_judge_compatible_interface() {
    let features = GateFeaturesV1 {
        dwell_seconds: 999.0,
        switch_count_60s: 999,
        text_delta_bytes: 0,
        scroll_stall_seconds: 999.0,
        idle_after_burst_seconds: 999.0,
    };
    // Both functions take &GateFeaturesV1 and return JudgmentV1
    let rule_result: JudgmentV1 = judge(&features, &RuleThresholds::default());
    let vector_result: JudgmentV1 = vector_judge::judge(&features);
    // rule_judge says Intervene, vector_judge stub says Hold
    assert_eq!(rule_result, JudgmentV1::Intervene);
    assert_eq!(
        vector_result,
        JudgmentV1::Hold,
        "v1 stub always returns Hold"
    );
}

/// Chain: privacy gate cleans up old bus files after induction review
#[test]
fn chain_privacy_gate_after_induction() {
    let dir = TempDir::new().expect("tempdir");
    let bus_dir = dir.path().join("bus");
    fs::create_dir_all(&bus_dir).expect("mkdir");

    // Write a record
    let mut writer = BusWriter::new(dir.path());
    let record = BusRecord::V1(BusRecordV1 {
        ts: Utc::now(),
        session_id: "sess_privacy".to_string(),
        perception_snapshot: PerceptionSnapshotV1 {
            uia_summary: "test".to_string(),
            focused_window: "test".to_string(),
            switch_count_60s: 0,
            text_delta_bytes: 0,
        },
        gate_features: None,
        judgment: JudgmentV1::Hold,
        intervention_kind: InterventionKind::None,
        user_action: UserAction::Null,
        exec_result: None,
        cold_start_flag: false,
        changelog_ref: None,
    });
    writer.append(&record).expect("append");

    // Verify file exists
    let bus_path = writer.current_file_path();
    assert!(bus_path.exists(), "bus file should exist after append");

    // Count files before cleanup
    let before_count = fs::read_dir(&bus_dir).unwrap().count();
    assert_eq!(before_count, 1, "one jsonl file should exist");

    // Cleanup (today's file is NOT old enough to delete)
    let deleted = PrivacyGate::cleanup_older_than_90d(&bus_dir).expect("cleanup");
    assert_eq!(deleted, 0, "today's file should NOT be deleted");

    // Clear all
    let cleared = PrivacyGate::clear_all(&bus_dir).expect("clear");
    assert_eq!(cleared, 1, "one file should be cleared");

    // Verify empty
    let after_count = fs::read_dir(&bus_dir).unwrap().count();
    assert_eq!(after_count, 0, "no files should remain after clear");
}

/// Chain: implicit feedback with duplicate protection
#[test]
fn chain_implicit_feedback_duplicate_protection() {
    let mut collector = ImplicitFeedbackCollector::new();

    // First signal: accept
    let first = collector.on_user_follow_through("int_001");
    assert!(first.is_some());

    // Duplicate: should be ignored
    let duplicate = collector.on_user_follow_through("int_001");
    assert!(duplicate.is_none(), "duplicate should be ignored");

    // Verify original action preserved
    assert_eq!(collector.get_action("int_001"), Some(&UserAction::Accept));

    // Different intervention: separate record
    let second = collector.on_user_ignore("int_002");
    assert!(second.is_some());
    assert_eq!(collector.get_action("int_002"), Some(&UserAction::Reject));

    // 100% collection rate for recorded interventions
    assert_eq!(collector.collection_rate(), 1.0);
}

/// Chain: foreground mute switch types serialize correctly for bus
#[test]
fn chain_mute_switch_serializable_for_bus() {
    let mute = MuteSwitch::MuteOneHour;
    let json = serde_json::to_string(&mute).expect("serialize");
    let back: MuteSwitch = serde_json::from_str(&json).expect("deserialize");
    assert_eq!(mute, back);

    // ConfirmationResult with mute switch → can be stored
    let result = ConfirmationResult::reject(Some(MuteSwitch::MuteForever));
    let json = serde_json::to_string(&result).expect("serialize");
    let back: ConfirmationResult = serde_json::from_str(&json).expect("deserialize");
    assert_eq!(back.action, UserAction::Reject);
    assert_eq!(back.mute_switch, Some(MuteSwitch::MuteForever));
}

/// Chain: GateFeaturesV1 → BusGateFeaturesV1 conversion preserves all values
#[test]
fn chain_feature_conversion_preserves_values() {
    let original = GateFeaturesV1 {
        dwell_seconds: 42.5,
        switch_count_60s: 7,
        text_delta_bytes: -100,
        scroll_stall_seconds: 15.3,
        idle_after_burst_seconds: 8.1,
    };
    let bus_version: BusGateFeaturesV1 = original.clone().into();

    assert_eq!(bus_version.dwell_seconds, original.dwell_seconds);
    assert_eq!(bus_version.switch_count_60s, original.switch_count_60s);
    assert_eq!(bus_version.text_delta_bytes, original.text_delta_bytes);
    assert_eq!(
        bus_version.scroll_stall_seconds,
        original.scroll_stall_seconds
    );
    assert_eq!(
        bus_version.idle_after_burst_seconds,
        original.idle_after_burst_seconds
    );

    // Both produce the same JSON (roundtrip via bus)
    let gate_json = serde_json::to_string(&original).expect("serialize gate");
    let bus_json = serde_json::to_string(&bus_version).expect("serialize bus");
    assert_eq!(
        gate_json, bus_json,
        "JSON representation should be identical"
    );
}
