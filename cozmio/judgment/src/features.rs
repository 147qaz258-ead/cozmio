//! GateFeaturesV1 — purely mechanical, quantifiable features for gate decisions.
//!
//! No semantic labels (no AppPingPong, no LongDwell, no is_stuck).
//! Every field is countable or measurable.

use serde::{Deserialize, Serialize};

/// Mechanical gate features extracted from perception data.
///
/// All fields are quantifiable — no semantic labels.
/// This is the judgment crate's own copy; the perception crate
/// mirrors it as `BusGateFeaturesV1` for the bus wire format.
#[derive(Debug, Clone, Serialize, Deserialize, PartialEq)]
#[serde(rename_all = "camelCase")]
pub struct GateFeaturesV1 {
    /// Seconds the user has dwelled on the current context.
    pub dwell_seconds: f64,
    /// Number of window/app switches in the last 60 seconds.
    pub switch_count_60s: u32,
    /// Net text change in bytes (negative for deletions).
    pub text_delta_bytes: i64,
    /// Seconds of scroll stall (no scroll activity while content is visible).
    pub scroll_stall_seconds: f64,
    /// Seconds of idle after a burst of activity.
    pub idle_after_burst_seconds: f64,
}

impl From<GateFeaturesV1> for cozmio_perception::bus_schema::BusGateFeaturesV1 {
    fn from(f: GateFeaturesV1) -> Self {
        Self {
            dwell_seconds: f.dwell_seconds,
            switch_count_60s: f.switch_count_60s,
            text_delta_bytes: f.text_delta_bytes,
            scroll_stall_seconds: f.scroll_stall_seconds,
            idle_after_burst_seconds: f.idle_after_burst_seconds,
        }
    }
}

// ---------------------------------------------------------------------------
// Tests
// ---------------------------------------------------------------------------

#[cfg(test)]
mod tests {
    use super::*;

    fn sample_features() -> GateFeaturesV1 {
        GateFeaturesV1 {
            dwell_seconds: 12.5,
            switch_count_60s: 3,
            text_delta_bytes: -42,
            scroll_stall_seconds: 1.8,
            idle_after_burst_seconds: 5.0,
        }
    }

    // -- Field existence checks --

    #[test]
    fn all_five_fields_exist() {
        let f = sample_features();
        assert!(!f.dwell_seconds.is_nan(), "dwell_seconds missing");
        assert!(f.switch_count_60s <= u32::MAX, "switch_count_60s missing");
        assert!(f.text_delta_bytes <= i64::MAX, "text_delta_bytes missing");
        assert!(
            !f.scroll_stall_seconds.is_nan(),
            "scroll_stall_seconds missing"
        );
        assert!(
            !f.idle_after_burst_seconds.is_nan(),
            "idle_after_burst_seconds missing"
        );
    }

    #[test]
    fn all_fields_present_in_serialized_json() {
        let f = sample_features();
        let json = serde_json::to_string(&f).unwrap();
        let obj: serde_json::Value = serde_json::from_str(&json).unwrap();

        assert!(obj.get("dwellSeconds").is_some(), "missing dwellSeconds");
        assert!(
            obj.get("switchCount60s").is_some(),
            "missing switchCount60s"
        );
        assert!(
            obj.get("textDeltaBytes").is_some(),
            "missing textDeltaBytes"
        );
        assert!(
            obj.get("scrollStallSeconds").is_some(),
            "missing scrollStallSeconds"
        );
        assert!(
            obj.get("idleAfterBurstSeconds").is_some(),
            "missing idleAfterBurstSeconds"
        );
    }

    // -- Roundtrip serialization --

    #[test]
    fn roundtrip_serialization() {
        let f = sample_features();
        let json = serde_json::to_string(&f).unwrap();
        let back: GateFeaturesV1 = serde_json::from_str(&json).unwrap();
        assert_eq!(f, back);
    }

    #[test]
    fn roundtrip_with_zero_values() {
        let f = GateFeaturesV1 {
            dwell_seconds: 0.0,
            switch_count_60s: 0,
            text_delta_bytes: 0,
            scroll_stall_seconds: 0.0,
            idle_after_burst_seconds: 0.0,
        };
        let json = serde_json::to_string(&f).unwrap();
        let back: GateFeaturesV1 = serde_json::from_str(&json).unwrap();
        assert_eq!(f, back);
    }

    #[test]
    fn roundtrip_with_negative_text_delta() {
        let f = GateFeaturesV1 {
            dwell_seconds: 1.0,
            switch_count_60s: 0,
            text_delta_bytes: -999,
            scroll_stall_seconds: 0.0,
            idle_after_burst_seconds: 0.0,
        };
        let json = serde_json::to_string(&f).unwrap();
        let back: GateFeaturesV1 = serde_json::from_str(&json).unwrap();
        assert_eq!(f.text_delta_bytes, back.text_delta_bytes);
        assert!(back.text_delta_bytes < 0);
    }

    // -- No semantic label fields --

    #[test]
    fn no_semantic_label_fields_in_json() {
        let f = sample_features();
        let json = serde_json::to_string(&f).unwrap();
        let obj: serde_json::Value = serde_json::from_str(&json).unwrap();

        // Forbidden semantic labels — none of these should appear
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
        ];
        for key in &forbidden {
            assert!(
                obj.get(*key).is_none(),
                "semantic label field '{}' must not exist",
                key
            );
        }
    }

    // -- Conversion to BusGateFeaturesV1 --

    #[test]
    fn convert_to_bus_gate_features_v1() {
        let f = sample_features();
        let bus: cozmio_perception::bus_schema::BusGateFeaturesV1 = f.clone().into();

        assert_eq!(f.dwell_seconds, bus.dwell_seconds);
        assert_eq!(f.switch_count_60s, bus.switch_count_60s);
        assert_eq!(f.text_delta_bytes, bus.text_delta_bytes);
        assert_eq!(f.scroll_stall_seconds, bus.scroll_stall_seconds);
        assert_eq!(f.idle_after_burst_seconds, bus.idle_after_burst_seconds);
    }

    #[test]
    fn bus_conversion_roundtrip_via_json() {
        let f = sample_features();
        let bus: cozmio_perception::bus_schema::BusGateFeaturesV1 = f.clone().into();
        let bus_json = serde_json::to_string(&bus).unwrap();
        let gate_json = serde_json::to_string(&f).unwrap();

        // Both must produce identical JSON since they have the same fields
        // and both use camelCase
        let bus_obj: serde_json::Value = serde_json::from_str(&bus_json).unwrap();
        let gate_obj: serde_json::Value = serde_json::from_str(&gate_json).unwrap();
        assert_eq!(bus_obj, gate_obj);
    }

    // -- CamelCase serialization check --

    #[test]
    fn fields_use_camel_case() {
        let f = sample_features();
        let json = serde_json::to_string(&f).unwrap();

        // Must contain camelCase keys, not snake_case
        assert!(json.contains("dwellSeconds"), "expected camelCase key");
        assert!(json.contains("switchCount60s"), "expected camelCase key");
        assert!(json.contains("textDeltaBytes"), "expected camelCase key");
        assert!(
            json.contains("scrollStallSeconds"),
            "expected camelCase key"
        );
        assert!(
            json.contains("idleAfterBurstSeconds"),
            "expected camelCase key"
        );

        // Must NOT contain snake_case versions
        assert!(!json.contains("dwell_seconds"), "unexpected snake_case key");
        assert!(
            !json.contains("switch_count_60s"),
            "unexpected snake_case key"
        );
        assert!(
            !json.contains("text_delta_bytes"),
            "unexpected snake_case key"
        );
        assert!(
            !json.contains("scroll_stall_seconds"),
            "unexpected snake_case key"
        );
        assert!(
            !json.contains("idle_after_burst_seconds"),
            "unexpected snake_case key"
        );
    }
}
