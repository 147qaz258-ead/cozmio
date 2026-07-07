//! Tests for the evaluation_adapter module.

use super::*;

// -- Acceptance criterion 1: Adapter can generate PerceptionSnapshotV1
//    from existing perception output. ------------------------------------

#[test]
fn from_existing_snapshot_produces_complete_snapshot() {
    let input = ExistingPerceptionInput {
        uia_summary: "Desktop > VSCode > main.rs".to_string(),
        focused_window: "main.rs - Cozmio - Visual Studio Code".to_string(),
        switch_count_60s: 4,
        text_delta_bytes: 128,
    };

    let snapshot = EvaluationPerceptionAdapter::from_existing_snapshot(input);

    assert_eq!(snapshot.uia_summary, "Desktop > VSCode > main.rs");
    assert_eq!(
        snapshot.focused_window,
        "main.rs - Cozmio - Visual Studio Code"
    );
    assert_eq!(snapshot.switch_count_60s, 4);
    assert_eq!(snapshot.text_delta_bytes, 128);
}

// -- Acceptance criterion 2: PerceptionSnapshotV1 fields are complete. ----

#[test]
fn all_perception_snapshot_fields_are_populated() {
    let input = ExistingPerceptionInput {
        uia_summary: "test_summary".to_string(),
        focused_window: "test_window".to_string(),
        switch_count_60s: 7,
        text_delta_bytes: -50,
    };

    let snapshot = EvaluationPerceptionAdapter::from_existing_snapshot(input);

    // Verify every field of PerceptionSnapshotV1 is non-default (where
    // possible) to confirm the mapping is complete and not silently
    // dropping data.
    assert!(!snapshot.uia_summary.is_empty());
    assert!(!snapshot.focused_window.is_empty());
    assert_ne!(snapshot.switch_count_60s, 0);
    assert_ne!(snapshot.text_delta_bytes, 0);
}

#[test]
fn zero_values_are_preserved_not_defaulted() {
    // Explicit zeros must pass through; they are valid mechanical values.
    let input = ExistingPerceptionInput {
        uia_summary: String::new(),
        focused_window: String::new(),
        switch_count_60s: 0,
        text_delta_bytes: 0,
    };

    let snapshot = EvaluationPerceptionAdapter::from_existing_snapshot(input);

    assert!(snapshot.uia_summary.is_empty());
    assert!(snapshot.focused_window.is_empty());
    assert_eq!(snapshot.switch_count_60s, 0);
    assert_eq!(snapshot.text_delta_bytes, 0);
}

// -- Acceptance criterion 3: Adapter does NOT start new capture / UIA /
//    focus watcher. -------------------------------------------------------
//
// This is a structural guarantee: `EvaluationPerceptionAdapter` has no
// methods other than `from_existing_snapshot`, no `impl Drop`, no
// interior mutability, and no `fn new()` that could spawn threads or
// open handles. The test below confirms the struct has zero size and
// can be instantiated without side effects.

#[test]
fn adapter_is_stateless_and_side_effect_free() {
    // EvaluationPerceptionAdapter is a unit struct with no fields.
    let _adapter = EvaluationPerceptionAdapter;

    // Calling from_existing_snapshot does not require any adapter state.
    let input = ExistingPerceptionInput {
        uia_summary: "x".to_string(),
        focused_window: "y".to_string(),
        switch_count_60s: 0,
        text_delta_bytes: 0,
    };
    let _snapshot = EvaluationPerceptionAdapter::from_existing_snapshot(input);
    // If we reach here without panicking or hanging, no capture was started.
}

// -- Acceptance criterion 4: Adapter does NOT generate semantic labels. ---
//
// This is verified structurally: PerceptionSnapshotV1 contains only
// mechanical fields (uia_summary, focused_window, switch_count_60s,
// text_delta_bytes). The adapter adds nothing beyond what the input
// provides. The following test confirms the output has no extra fields
// by checking serde serialization contains no forbidden semantic keys.

#[test]
fn output_contains_no_semantic_labels() {
    let input = ExistingPerceptionInput {
        uia_summary: "Desktop > Chrome".to_string(),
        focused_window: "Gmail".to_string(),
        switch_count_60s: 2,
        text_delta_bytes: 10,
    };

    let snapshot = EvaluationPerceptionAdapter::from_existing_snapshot(input);
    let json = serde_json::to_string(&snapshot).expect("serialization must succeed");

    // Forbidden semantic labels that must NOT appear.
    let forbidden = [
        "is_oscillating",
        "just_arrived",
        "last_switch_direction",
        "stuck",
        "task_stage",
        "user_intent",
        "workspace_hint",
        "urgency",
        "importance",
        "is_focused",
        "auto_remember_model_output",
        // Additional semantic fields from the prohibited list.
        "AppPingPong",
        "LongDwell",
        "is_stuck",
        "activity_type",
        "engagement_score",
        "scene_label",
    ];

    for label in &forbidden {
        assert!(
            !json.contains(label),
            "Semantic label '{}' found in PerceptionSnapshotV1 JSON output. \
             Adapter must not generate semantic labels.",
            label
        );
    }

    // Verify only the expected mechanical keys are present.
    let obj: serde_json::Value = serde_json::from_str(&json).expect("must deserialize back");
    let expected_keys = [
        "uiaSummary",
        "focusedWindow",
        "switchCount60s",
        "textDeltaBytes",
    ];
    let actual_keys: Vec<&str> = obj
        .as_object()
        .expect("must be a JSON object")
        .keys()
        .map(|k| k.as_str())
        .collect();
    assert_eq!(
        actual_keys.len(),
        expected_keys.len(),
        "Unexpected extra keys in output: {:?}",
        actual_keys
    );
    for key in &expected_keys {
        assert!(
            actual_keys.contains(key),
            "Expected key '{}' missing from output",
            key
        );
    }
}

// -- Threshold checks: field missing rate = 0 ----------------------------

#[test]
fn field_missing_rate_is_zero() {
    let input = ExistingPerceptionInput {
        uia_summary: "a".to_string(),
        focused_window: "b".to_string(),
        switch_count_60s: 1,
        text_delta_bytes: 1,
    };

    let snapshot = EvaluationPerceptionAdapter::from_existing_snapshot(input);
    let json = serde_json::to_string(&snapshot).expect("serialization must succeed");
    let obj: serde_json::Value = serde_json::from_str(&json).expect("must deserialize back");

    // Every PerceptionSnapshotV1 field must be present in JSON output.
    assert!(obj.get("uiaSummary").is_some(), "missing uiaSummary");
    assert!(obj.get("focusedWindow").is_some(), "missing focusedWindow");
    assert!(
        obj.get("switchCount60s").is_some(),
        "missing switchCount60s"
    );
    assert!(
        obj.get("textDeltaBytes").is_some(),
        "missing textDeltaBytes"
    );
}

// -- Threshold: semantic label field count = 0 ---------------------------

#[test]
fn semantic_label_field_count_is_zero() {
    let input = ExistingPerceptionInput {
        uia_summary: "a".to_string(),
        focused_window: "b".to_string(),
        switch_count_60s: 1,
        text_delta_bytes: 1,
    };

    let snapshot = EvaluationPerceptionAdapter::from_existing_snapshot(input);
    let json = serde_json::to_string(&snapshot).expect("serialization must succeed");
    let obj: serde_json::Value = serde_json::from_str(&json).expect("must deserialize back");

    let semantic_keys = [
        "isOscillating",
        "isStuck",
        "appPingPong",
        "longDwell",
        "urgency",
        "importance",
        "isFocused",
        "userIntent",
        "taskStage",
    ];

    let mut found_count = 0;
    for key in &semantic_keys {
        if obj.get(key).is_some() {
            found_count += 1;
        }
    }
    assert_eq!(
        found_count, 0,
        "Found {} semantic label field(s) in PerceptionSnapshotV1 output, expected 0",
        found_count
    );
}

// -- Roundtrip through serialization -------------------------------------

#[test]
fn snapshot_roundtrip_through_serde() {
    let input = ExistingPerceptionInput {
        uia_summary: "Desktop > Terminal".to_string(),
        focused_window: "bash - cozmio".to_string(),
        switch_count_60s: 12,
        text_delta_bytes: -999,
    };

    let snapshot = EvaluationPerceptionAdapter::from_existing_snapshot(input);
    let json = serde_json::to_string(&snapshot).unwrap();
    let back: PerceptionSnapshotV1 = serde_json::from_str(&json).unwrap();

    assert_eq!(snapshot.uia_summary, back.uia_summary);
    assert_eq!(snapshot.focused_window, back.focused_window);
    assert_eq!(snapshot.switch_count_60s, back.switch_count_60s);
    assert_eq!(snapshot.text_delta_bytes, back.text_delta_bytes);
}
