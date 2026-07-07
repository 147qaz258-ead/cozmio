// cold_start — cold-start detection and warm-up strategies
//
// During the first 24 hours of a new installation, the foreground threshold
// is automatically elevated and foreground interventions are capped at 5 per
// 24-hour period. This prevents the agent from overwhelming a new user who
// hasn't yet calibrated their preferences.
//
// Bus records during cold-start are tagged `cold_start: true` so the
// induction engine v0 can skip them (they don't reflect settled preferences).

use serde::{Deserialize, Serialize};

/// Configuration for the cold-start period.
///
/// Default values:
/// - `elevated_threshold_hours`: 24 (first 24 hours are cold-start)
/// - `max_foreground_interventions_24h`: 5 (cap on foreground prompts per 24h)
/// - `cold_start_flag`: true (whether cold-start mode is active)
#[derive(Debug, Clone, Serialize, Deserialize)]
#[serde(rename_all = "camelCase")]
pub struct ColdStartConfig {
    /// Number of hours after first run where cold-start rules apply.
    pub elevated_threshold_hours: u32,
    /// Maximum number of foreground interventions allowed in a 24-hour period
    /// during cold-start.
    pub max_foreground_interventions_24h: u32,
    /// Whether cold-start mode is enabled at all.
    pub cold_start_flag: bool,
}

impl Default for ColdStartConfig {
    fn default() -> Self {
        Self {
            elevated_threshold_hours: 24,
            max_foreground_interventions_24h: 5,
            cold_start_flag: true,
        }
    }
}

/// The current cold-start state, computed from config and runtime data.
#[derive(Debug, Clone, Serialize, Deserialize)]
#[serde(rename_all = "camelCase")]
pub struct ColdStartState {
    /// Whether the system is currently in the cold-start period.
    pub in_cold_start: bool,
    /// The maximum number of foreground interventions allowed in the current
    /// 24-hour window. Outside cold-start, this is effectively unlimited
    /// (represented as u32::MAX).
    pub foreground_intervention_limit: u32,
}

/// Determine the current cold-start state.
///
/// # Arguments
/// * `uptime_hours` — how many hours the system has been running since first install
/// * `config` — the cold-start configuration (uses defaults if None)
///
/// # Returns
/// A `ColdStartState` indicating whether cold-start is active and the
/// intervention limit.
///
/// If config is None, uses default values. If cold_start_flag is false,
/// cold-start is disabled regardless of uptime.
pub fn evaluate_cold_start(uptime_hours: f64, config: Option<&ColdStartConfig>) -> ColdStartState {
    let cfg = config.cloned().unwrap_or_default();

    if !cfg.cold_start_flag {
        return ColdStartState {
            in_cold_start: false,
            foreground_intervention_limit: u32::MAX,
        };
    }

    let in_cold_start = uptime_hours < f64::from(cfg.elevated_threshold_hours);

    ColdStartState {
        in_cold_start,
        foreground_intervention_limit: if in_cold_start {
            cfg.max_foreground_interventions_24h
        } else {
            u32::MAX
        },
    }
}

/// Check whether a foreground intervention is allowed given the current state
/// and how many interventions have already occurred in this 24-hour window.
///
/// Returns true if the intervention is allowed, false if the cap has been reached.
pub fn is_foreground_intervention_allowed(
    state: &ColdStartState,
    interventions_this_window: u32,
) -> bool {
    if !state.in_cold_start {
        return true;
    }
    interventions_this_window < state.foreground_intervention_limit
}

#[cfg(test)]
mod tests {
    use super::*;

    // --- ColdStartConfig defaults ---

    #[test]
    fn default_config_has_24_hour_threshold() {
        let config = ColdStartConfig::default();
        assert_eq!(config.elevated_threshold_hours, 24);
    }

    #[test]
    fn default_config_max_5_interventions() {
        let config = ColdStartConfig::default();
        assert_eq!(config.max_foreground_interventions_24h, 5);
    }

    #[test]
    fn default_config_cold_start_flag_true() {
        let config = ColdStartConfig::default();
        assert!(config.cold_start_flag);
    }

    // --- evaluate_cold_start ---

    #[test]
    fn uptime_under_24h_is_cold_start() {
        let state = evaluate_cold_start(0.5, None);
        assert!(state.in_cold_start);
    }

    #[test]
    fn uptime_zero_is_cold_start() {
        let state = evaluate_cold_start(0.0, None);
        assert!(state.in_cold_start);
    }

    #[test]
    fn uptime_23_9_is_cold_start() {
        let state = evaluate_cold_start(23.9, None);
        assert!(state.in_cold_start);
    }

    #[test]
    fn uptime_exactly_24_is_not_cold_start() {
        let state = evaluate_cold_start(24.0, None);
        assert!(!state.in_cold_start);
    }

    #[test]
    fn uptime_over_24h_is_not_cold_start() {
        let state = evaluate_cold_start(48.0, None);
        assert!(!state.in_cold_start);
    }

    #[test]
    fn cold_start_limit_is_5() {
        let state = evaluate_cold_start(1.0, None);
        assert!(state.in_cold_start);
        assert_eq!(state.foreground_intervention_limit, 5);
    }

    #[test]
    fn not_cold_start_limit_is_max() {
        let state = evaluate_cold_start(100.0, None);
        assert!(!state.in_cold_start);
        assert_eq!(state.foreground_intervention_limit, u32::MAX);
    }

    #[test]
    fn cold_start_flag_false_disables_cold_start() {
        let config = ColdStartConfig {
            elevated_threshold_hours: 24,
            max_foreground_interventions_24h: 5,
            cold_start_flag: false,
        };
        let state = evaluate_cold_start(0.5, Some(&config));
        assert!(!state.in_cold_start);
        assert_eq!(state.foreground_intervention_limit, u32::MAX);
    }

    #[test]
    fn none_config_uses_defaults() {
        let state = evaluate_cold_start(1.0, None);
        assert!(state.in_cold_start);
        assert_eq!(state.foreground_intervention_limit, 5);
    }

    #[test]
    fn custom_threshold_hours() {
        let config = ColdStartConfig {
            elevated_threshold_hours: 48,
            max_foreground_interventions_24h: 3,
            cold_start_flag: true,
        };
        // 30 hours < 48 → still cold start
        let state = evaluate_cold_start(30.0, Some(&config));
        assert!(state.in_cold_start);
        assert_eq!(state.foreground_intervention_limit, 3);

        // 50 hours > 48 → not cold start
        let state = evaluate_cold_start(50.0, Some(&config));
        assert!(!state.in_cold_start);
    }

    // --- is_foreground_intervention_allowed ---

    #[test]
    fn cold_start_under_limit_allowed() {
        let state = ColdStartState {
            in_cold_start: true,
            foreground_intervention_limit: 5,
        };
        assert!(is_foreground_intervention_allowed(&state, 0));
        assert!(is_foreground_intervention_allowed(&state, 4));
    }

    #[test]
    fn cold_start_at_limit_not_allowed() {
        let state = ColdStartState {
            in_cold_start: true,
            foreground_intervention_limit: 5,
        };
        assert!(!is_foreground_intervention_allowed(&state, 5));
    }

    #[test]
    fn cold_start_over_limit_not_allowed() {
        let state = ColdStartState {
            in_cold_start: true,
            foreground_intervention_limit: 5,
        };
        assert!(!is_foreground_intervention_allowed(&state, 6));
        assert!(!is_foreground_intervention_allowed(&state, 100));
    }

    #[test]
    fn not_cold_start_always_allowed() {
        let state = ColdStartState {
            in_cold_start: false,
            foreground_intervention_limit: u32::MAX,
        };
        assert!(is_foreground_intervention_allowed(&state, 0));
        assert!(is_foreground_intervention_allowed(&state, 100));
        assert!(is_foreground_intervention_allowed(&state, 10000));
    }

    #[test]
    fn cold_start_interventions_le_5() {
        // Verify the core invariant: during cold-start, at most 5 interventions
        let state = evaluate_cold_start(1.0, None);
        assert!(state.in_cold_start);
        for count in 0..=4 {
            assert!(
                is_foreground_intervention_allowed(&state, count),
                "count {} should be allowed",
                count
            );
        }
        assert!(
            !is_foreground_intervention_allowed(&state, 5),
            "count 5 should NOT be allowed"
        );
    }

    // --- Serialization ---

    #[test]
    fn cold_start_config_roundtrip() {
        let config = ColdStartConfig::default();
        let json = serde_json::to_string(&config).unwrap();
        let back: ColdStartConfig = serde_json::from_str(&json).unwrap();
        assert_eq!(back.elevated_threshold_hours, 24);
        assert_eq!(back.max_foreground_interventions_24h, 5);
        assert!(back.cold_start_flag);
    }

    #[test]
    fn cold_start_config_camel_case() {
        let config = ColdStartConfig::default();
        let json = serde_json::to_string(&config).unwrap();
        let obj: serde_json::Value = serde_json::from_str(&json).unwrap();
        assert!(
            obj.get("elevatedThresholdHours").is_some(),
            "should use camelCase"
        );
        assert!(
            obj.get("maxForegroundInterventions24h").is_some(),
            "should use camelCase"
        );
        assert!(obj.get("coldStartFlag").is_some(), "should use camelCase");
    }

    #[test]
    fn cold_start_state_roundtrip() {
        let state = ColdStartState {
            in_cold_start: true,
            foreground_intervention_limit: 5,
        };
        let json = serde_json::to_string(&state).unwrap();
        let back: ColdStartState = serde_json::from_str(&json).unwrap();
        assert!(back.in_cold_start);
        assert_eq!(back.foreground_intervention_limit, 5);
    }
}
