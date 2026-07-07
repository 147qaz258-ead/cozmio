//! Feature extractor — generates GateFeaturesV1 from mechanical perception signals.
//!
//! Pure mechanical pass-through and default-filling. No semantic judgments
//! from app names, text content, or rule results.

use crate::features::GateFeaturesV1;
use cozmio_perception::bus_schema::PerceptionSnapshotV1;

/// Extended mechanical signals that are not yet available in PerceptionSnapshotV1.
///
/// These fields are optional because the perception pipeline may not produce
/// them yet. When absent, `extract_gate_features` fills in explicit defaults.
#[derive(Debug, Clone, Default)]
pub struct ExtendedMechanicalSignals {
    /// Seconds the user has dwelled on the current context.
    pub dwell_seconds: Option<f64>,
    /// Seconds of scroll stall (no scroll activity while content is visible).
    pub scroll_stall_seconds: Option<f64>,
    /// Seconds of idle after a burst of activity.
    pub idle_after_burst_seconds: Option<f64>,
}

/// Input to the feature extractor.
///
/// Combines the perception snapshot (which carries switch_count_60s and
/// text_delta_bytes) with optional extended mechanical signals.
#[derive(Debug, Clone)]
pub struct FeatureExtractorInput {
    /// The perception snapshot from the bus.
    pub snapshot: PerceptionSnapshotV1,
    /// Extended mechanical signals (dwell, scroll stall, idle after burst).
    pub extended: ExtendedMechanicalSignals,
}

/// Default value for missing dwell_seconds.
const DEFAULT_DWELL_SECONDS: f64 = 0.0;
/// Default value for missing scroll_stall_seconds.
const DEFAULT_SCROLL_STALL_SECONDS: f64 = 0.0;
/// Default value for missing idle_after_burst_seconds.
const DEFAULT_IDLE_AFTER_BURST_SECONDS: f64 = 0.0;

/// Extract purely mechanical gate features from perception data.
///
/// - `switch_count_60s` and `text_delta_bytes` pass through directly from
///   the perception snapshot.
/// - `dwell_seconds`, `scroll_stall_seconds`, and `idle_after_burst_seconds`
///   use the provided extended value if present, or an explicit default (0.0)
///   if absent.
///
/// No semantic fields are produced. No app-name-based or text-content-based
/// judgments are made.
pub fn extract_gate_features(input: FeatureExtractorInput) -> GateFeaturesV1 {
    GateFeaturesV1 {
        switch_count_60s: input.snapshot.switch_count_60s,
        text_delta_bytes: input.snapshot.text_delta_bytes,
        dwell_seconds: input
            .extended
            .dwell_seconds
            .unwrap_or(DEFAULT_DWELL_SECONDS),
        scroll_stall_seconds: input
            .extended
            .scroll_stall_seconds
            .unwrap_or(DEFAULT_SCROLL_STALL_SECONDS),
        idle_after_burst_seconds: input
            .extended
            .idle_after_burst_seconds
            .unwrap_or(DEFAULT_IDLE_AFTER_BURST_SECONDS),
    }
}

// ---------------------------------------------------------------------------
// Tests
// ---------------------------------------------------------------------------

#[cfg(test)]
mod tests {
    use super::*;

    fn sample_snapshot() -> PerceptionSnapshotV1 {
        PerceptionSnapshotV1 {
            uia_summary: "window tree".to_string(),
            focused_window: "editor".to_string(),
            switch_count_60s: 5,
            text_delta_bytes: 128,
        }
    }

    // -- Acceptance criterion 1: switch_count_60s passes through --

    #[test]
    fn switch_count_60s_passes_through() {
        let input = FeatureExtractorInput {
            snapshot: sample_snapshot(),
            extended: ExtendedMechanicalSignals::default(),
        };
        let features = extract_gate_features(input);
        assert_eq!(features.switch_count_60s, 5);
    }

    // -- Acceptance criterion 2: text_delta_bytes passes through (incl. negative) --

    #[test]
    fn text_delta_bytes_passes_through() {
        let mut snapshot = sample_snapshot();
        snapshot.text_delta_bytes = -500;
        let input = FeatureExtractorInput {
            snapshot,
            extended: ExtendedMechanicalSignals::default(),
        };
        let features = extract_gate_features(input);
        assert_eq!(features.text_delta_bytes, -500);
    }

    // -- Acceptance criterion 3: missing extended fields use explicit defaults --

    #[test]
    fn missing_extended_fields_default_to_zero() {
        let input = FeatureExtractorInput {
            snapshot: sample_snapshot(),
            extended: ExtendedMechanicalSignals::default(),
        };
        let features = extract_gate_features(input);
        assert_eq!(features.dwell_seconds, 0.0);
        assert_eq!(features.scroll_stall_seconds, 0.0);
        assert_eq!(features.idle_after_burst_seconds, 0.0);
    }

    #[test]
    fn each_missing_field_defaults_independently() {
        // Only dwell is missing; others are provided
        let input = FeatureExtractorInput {
            snapshot: sample_snapshot(),
            extended: ExtendedMechanicalSignals {
                dwell_seconds: None,
                scroll_stall_seconds: Some(2.0),
                idle_after_burst_seconds: Some(3.0),
            },
        };
        let features = extract_gate_features(input);
        assert_eq!(features.dwell_seconds, 0.0);
        assert_eq!(features.scroll_stall_seconds, 2.0);
        assert_eq!(features.idle_after_burst_seconds, 3.0);
    }

    // -- Extended fields pass through when provided --

    #[test]
    fn provided_extended_fields_pass_through() {
        let input = FeatureExtractorInput {
            snapshot: sample_snapshot(),
            extended: ExtendedMechanicalSignals {
                dwell_seconds: Some(45.7),
                scroll_stall_seconds: Some(8.3),
                idle_after_burst_seconds: Some(12.0),
            },
        };
        let features = extract_gate_features(input);
        assert_eq!(features.dwell_seconds, 45.7);
        assert_eq!(features.scroll_stall_seconds, 8.3);
        assert_eq!(features.idle_after_burst_seconds, 12.0);
    }

    // -- Acceptance criterion 4: no semantic fields produced --
    // -- Mechanical field coverage 5/5, semantic field count 0 --

    #[test]
    fn exactly_five_mechanical_fields_zero_semantic() {
        let input = FeatureExtractorInput {
            snapshot: sample_snapshot(),
            extended: ExtendedMechanicalSignals {
                dwell_seconds: Some(10.0),
                scroll_stall_seconds: Some(2.0),
                idle_after_burst_seconds: Some(5.0),
            },
        };
        let features = extract_gate_features(input);
        let json = serde_json::to_string(&features).unwrap();
        let obj: serde_json::Value = serde_json::from_str(&json).unwrap();

        // Exactly 5 keys in output
        let obj_keys: Vec<&str> = obj
            .as_object()
            .unwrap()
            .keys()
            .map(|k| k.as_str())
            .collect();
        assert_eq!(
            obj_keys.len(),
            5,
            "expected exactly 5 fields, got {}",
            obj_keys.len()
        );

        // All 5 mechanical keys present
        for key in &[
            "dwellSeconds",
            "switchCount60s",
            "textDeltaBytes",
            "scrollStallSeconds",
            "idleAfterBurstSeconds",
        ] {
            assert!(obj.get(*key).is_some(), "missing mechanical key '{}'", key);
        }

        // No semantic keys
        let forbidden = [
            "appPingPong",
            "longDwell",
            "isStuck",
            "isOscillating",
            "taskStage",
            "userIntent",
            "urgency",
            "importance",
            "isFocused",
            "appCategory",
            "contentTopic",
        ];
        for key in &forbidden {
            assert!(
                obj.get(*key).is_none(),
                "semantic field '{}' must not exist",
                key
            );
        }
    }

    // -- Snapshot text fields must not leak into features --

    #[test]
    fn snapshot_text_fields_do_not_leak_into_features() {
        let mut snapshot = sample_snapshot();
        snapshot.uia_summary = "complex UIA tree".to_string();
        snapshot.focused_window = "Important App Name".to_string();

        let input = FeatureExtractorInput {
            snapshot,
            extended: ExtendedMechanicalSignals::default(),
        };
        let features = extract_gate_features(input);
        let json = serde_json::to_string(&features).unwrap();

        assert!(!json.contains("uiaSummary"), "uia_summary must not leak");
        assert!(
            !json.contains("focusedWindow"),
            "focused_window must not leak"
        );
        assert!(
            !json.contains("Important App Name"),
            "app name must not leak"
        );
    }
}
