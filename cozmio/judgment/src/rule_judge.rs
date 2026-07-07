//! Rule judge v1 — purely mechanical threshold judgment for gate decisions.
//!
//! No semantic reasoning. Each rule is a single numeric comparison.
//! Input: `GateFeaturesV1` + `RuleThresholds`
//! Output: `JudgmentV1` (Intervene or Hold)

use std::path::Path;

use serde::{Deserialize, Serialize};

use crate::features::GateFeaturesV1;
use cozmio_perception::bus_schema::JudgmentV1;

// ---------------------------------------------------------------------------
// RuleThresholds
// ---------------------------------------------------------------------------

/// Configurable thresholds for rule-based judgment.
///
/// Loaded from `rule_thresholds.json`; falls back to built-in defaults
/// when the file is missing or unparseable.
#[derive(Debug, Clone, Serialize, Deserialize, PartialEq)]
#[serde(rename_all = "camelCase")]
pub struct RuleThresholds {
    /// Window/app switches in 60 s that trigger intervention.
    pub switch_count_threshold: u32,
    /// Seconds of dwell on the same context that trigger intervention.
    pub dwell_seconds_threshold: f64,
    /// Text output below this many bytes is considered "low output".
    pub text_delta_low_threshold: i64,
    /// Seconds of scroll stall that trigger intervention.
    pub scroll_stall_threshold: f64,
    /// Seconds of idle after a burst that trigger intervention.
    pub idle_after_burst_threshold: f64,
}

impl Default for RuleThresholds {
    fn default() -> Self {
        Self {
            switch_count_threshold: 8,
            dwell_seconds_threshold: 120.0,
            text_delta_low_threshold: 50,
            scroll_stall_threshold: 30.0,
            idle_after_burst_threshold: 10.0,
        }
    }
}

// ---------------------------------------------------------------------------
// Judge
// ---------------------------------------------------------------------------

/// Apply deterministic threshold rules to gate features.
///
/// Each rule is a single numeric comparison — no semantic inference.
/// The first matching rule produces `Intervene`; if none match, `Hold`.
pub fn judge(features: &GateFeaturesV1, thresholds: &RuleThresholds) -> JudgmentV1 {
    // Rule 1: excessive switching
    if features.switch_count_60s > thresholds.switch_count_threshold {
        return JudgmentV1::Intervene;
    }

    // Rule 2: prolonged dwell
    if features.dwell_seconds > thresholds.dwell_seconds_threshold {
        return JudgmentV1::Intervene;
    }

    // Rule 3: low output + moderate dwell
    if features.text_delta_bytes < thresholds.text_delta_low_threshold
        && features.dwell_seconds > thresholds.dwell_seconds_threshold / 2.0
    {
        return JudgmentV1::Intervene;
    }

    // Rule 4: scroll stall
    if features.scroll_stall_seconds > thresholds.scroll_stall_threshold {
        return JudgmentV1::Intervene;
    }

    // Rule 5: idle after burst
    if features.idle_after_burst_seconds > thresholds.idle_after_burst_threshold {
        return JudgmentV1::Intervene;
    }

    JudgmentV1::Hold
}

// ---------------------------------------------------------------------------
// Load thresholds
// ---------------------------------------------------------------------------

/// Load `RuleThresholds` from a JSON file.
///
/// If the file does not exist or cannot be parsed, returns
/// `RuleThresholds::default()` and logs a warning.
pub fn load_thresholds(path: &Path) -> RuleThresholds {
    match std::fs::read_to_string(path) {
        Ok(contents) => match serde_json::from_str(&contents) {
            Ok(t) => t,
            Err(e) => {
                log::warn!(
                    "rule_thresholds: failed to parse {}: {}; using defaults",
                    path.display(),
                    e
                );
                RuleThresholds::default()
            }
        },
        Err(e) => {
            log::warn!(
                "rule_thresholds: failed to read {}: {}; using defaults",
                path.display(),
                e
            );
            RuleThresholds::default()
        }
    }
}

// ---------------------------------------------------------------------------
// Tests
// ---------------------------------------------------------------------------

#[cfg(test)]
mod tests {
    use super::*;
    use std::io::Write;

    fn low_features() -> GateFeaturesV1 {
        GateFeaturesV1 {
            dwell_seconds: 10.0,
            switch_count_60s: 1,
            text_delta_bytes: 500,
            scroll_stall_seconds: 2.0,
            idle_after_burst_seconds: 3.0,
        }
    }

    fn default_thresholds() -> RuleThresholds {
        RuleThresholds::default()
    }

    // -- Decision tests --

    #[test]
    fn high_switch_count_intervenes() {
        let features = GateFeaturesV1 {
            switch_count_60s: 20,
            ..low_features()
        };
        assert_eq!(
            judge(&features, &default_thresholds()),
            JudgmentV1::Intervene
        );
    }

    #[test]
    fn high_dwell_intervenes() {
        let features = GateFeaturesV1 {
            dwell_seconds: 200.0,
            ..low_features()
        };
        assert_eq!(
            judge(&features, &default_thresholds()),
            JudgmentV1::Intervene
        );
    }

    #[test]
    fn low_text_delta_with_moderate_dwell_intervenes() {
        let features = GateFeaturesV1 {
            text_delta_bytes: 10,
            dwell_seconds: 70.0, // > 120/2 = 60
            ..low_features()
        };
        assert_eq!(
            judge(&features, &default_thresholds()),
            JudgmentV1::Intervene
        );
    }

    #[test]
    fn low_text_delta_without_dwell_holds() {
        let features = GateFeaturesV1 {
            text_delta_bytes: 10,
            dwell_seconds: 30.0, // < 60
            ..low_features()
        };
        assert_eq!(judge(&features, &default_thresholds()), JudgmentV1::Hold);
    }

    #[test]
    fn high_scroll_stall_intervenes() {
        let features = GateFeaturesV1 {
            scroll_stall_seconds: 60.0,
            ..low_features()
        };
        assert_eq!(
            judge(&features, &default_thresholds()),
            JudgmentV1::Intervene
        );
    }

    #[test]
    fn high_idle_after_burst_intervenes() {
        let features = GateFeaturesV1 {
            idle_after_burst_seconds: 30.0,
            ..low_features()
        };
        assert_eq!(
            judge(&features, &default_thresholds()),
            JudgmentV1::Intervene
        );
    }

    #[test]
    fn all_low_values_hold() {
        assert_eq!(
            judge(&low_features(), &default_thresholds()),
            JudgmentV1::Hold
        );
    }

    // -- Threshold boundary tests --

    #[test]
    fn switch_count_at_threshold_holds() {
        let features = GateFeaturesV1 {
            switch_count_60s: 8, // exactly at threshold, not above
            ..low_features()
        };
        assert_eq!(judge(&features, &default_thresholds()), JudgmentV1::Hold);
    }

    #[test]
    fn switch_count_above_threshold_intervenes() {
        let features = GateFeaturesV1 {
            switch_count_60s: 9,
            ..low_features()
        };
        assert_eq!(
            judge(&features, &default_thresholds()),
            JudgmentV1::Intervene
        );
    }

    #[test]
    fn dwell_at_threshold_holds() {
        let features = GateFeaturesV1 {
            dwell_seconds: 120.0, // exactly at, not above
            ..low_features()
        };
        assert_eq!(judge(&features, &default_thresholds()), JudgmentV1::Hold);
    }

    #[test]
    fn dwell_above_threshold_intervenes() {
        let features = GateFeaturesV1 {
            dwell_seconds: 120.1,
            ..low_features()
        };
        assert_eq!(
            judge(&features, &default_thresholds()),
            JudgmentV1::Intervene
        );
    }

    // -- Default thresholds --

    #[test]
    fn default_thresholds_match_config() {
        let t = RuleThresholds::default();
        assert_eq!(t.switch_count_threshold, 8);
        assert!((t.dwell_seconds_threshold - 120.0).abs() < f64::EPSILON);
        assert_eq!(t.text_delta_low_threshold, 50);
        assert!((t.scroll_stall_threshold - 30.0).abs() < f64::EPSILON);
        assert!((t.idle_after_burst_threshold - 10.0).abs() < f64::EPSILON);
    }

    #[test]
    fn default_thresholds_roundtrip_json() {
        let t = RuleThresholds::default();
        let json = serde_json::to_string(&t).unwrap();
        let back: RuleThresholds = serde_json::from_str(&json).unwrap();
        assert_eq!(t, back);
    }

    // -- Load thresholds from file --

    #[test]
    fn load_from_file() {
        let dir = tempfile::tempdir().unwrap();
        let path = dir.path().join("rule_thresholds.json");
        let mut f = std::fs::File::create(&path).unwrap();
        write!(
            f,
            r#"{{
  "switchCountThreshold": 5,
  "dwellSecondsThreshold": 60.0,
  "textDeltaLowThreshold": 20,
  "scrollStallThreshold": 15.0,
  "idleAfterBurstThreshold": 5.0
}}"#
        )
        .unwrap();
        drop(f);

        let loaded = load_thresholds(&path);
        assert_eq!(loaded.switch_count_threshold, 5);
        assert!((loaded.dwell_seconds_threshold - 60.0).abs() < f64::EPSILON);
        assert_eq!(loaded.text_delta_low_threshold, 20);
        assert!((loaded.scroll_stall_threshold - 15.0).abs() < f64::EPSILON);
        assert!((loaded.idle_after_burst_threshold - 5.0).abs() < f64::EPSILON);
    }

    #[test]
    fn missing_file_returns_defaults() {
        let path = std::path::PathBuf::from("/nonexistent/rule_thresholds.json");
        let loaded = load_thresholds(&path);
        assert_eq!(loaded, RuleThresholds::default());
    }

    #[test]
    fn invalid_json_returns_defaults() {
        let dir = tempfile::tempdir().unwrap();
        let path = dir.path().join("bad_thresholds.json");
        std::fs::write(&path, "not json at all").unwrap();

        let loaded = load_thresholds(&path);
        assert_eq!(loaded, RuleThresholds::default());
    }

    // -- Performance --

    #[test]
    fn single_judge_under_10ms_for_10k_calls() {
        let features = low_features();
        let thresholds = default_thresholds();

        let start = std::time::Instant::now();
        for _ in 0..10_000 {
            let _ = judge(&features, &thresholds);
        }
        let elapsed = start.elapsed();

        assert!(
            elapsed.as_millis() < 10,
            "10k judge calls took {}ms, expected < 10ms",
            elapsed.as_millis()
        );
    }

    // -- Custom thresholds --

    #[test]
    fn custom_thresholds_change_decision() {
        // With default thresholds, low_features() → Hold
        assert_eq!(
            judge(&low_features(), &default_thresholds()),
            JudgmentV1::Hold
        );

        // With very low thresholds, same features → Intervene
        let strict = RuleThresholds {
            switch_count_threshold: 0,
            dwell_seconds_threshold: 0.0,
            text_delta_low_threshold: 1000,
            scroll_stall_threshold: 0.0,
            idle_after_burst_threshold: 0.0,
        };
        assert_eq!(judge(&low_features(), &strict), JudgmentV1::Intervene);
    }

    // -- Serialization uses camelCase --

    #[test]
    fn thresholds_serialize_camel_case() {
        let t = RuleThresholds::default();
        let json = serde_json::to_string(&t).unwrap();

        assert!(json.contains("switchCountThreshold"));
        assert!(json.contains("dwellSecondsThreshold"));
        assert!(json.contains("textDeltaLowThreshold"));
        assert!(json.contains("scrollStallThreshold"));
        assert!(json.contains("idleAfterBurstThreshold"));

        // No snake_case
        assert!(!json.contains("switch_count_threshold"));
        assert!(!json.contains("dwell_seconds_threshold"));
    }
}
