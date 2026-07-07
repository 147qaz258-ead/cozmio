// intervention — convert JudgmentV1::Intervene into a ForegroundIntervention
//
// When the judgment engine decides to intervene, this module produces a
// ForegroundIntervention record that bridges the judgment result to the
// frontend / Tauri layer. Hold judgments produce no intervention.

use chrono::{DateTime, Utc};
use cozmio_perception::bus_schema::JudgmentV1;
use serde::{Deserialize, Serialize};
use ulid::Ulid;

use crate::tiering::ActionTier;

/// A foreground intervention event produced from a judgment decision.
///
/// This is the bridge between the judgment engine's Intervene decision
/// and the UI layer (Tauri command / frontend event). It carries enough
/// information for the frontend to display an intervention prompt without
/// needing to re-query the perception bus.
#[derive(Debug, Clone, Serialize, Deserialize)]
#[serde(rename_all = "camelCase")]
pub struct ForegroundIntervention {
    /// Unique identifier for this intervention (ULID string).
    pub intervention_id: String,
    /// Human-readable description of what the agent intends to do.
    pub intent_description: String,
    /// Action tier (ReadOnly or StateChanging) — defaults to ReadOnly for v1.
    pub action_tier: ActionTier,
    /// The session_id or record ID that triggered this intervention.
    pub source_record_id: String,
    /// When this intervention was created.
    pub created_at: DateTime<Utc>,
}

/// Default intent description used when no specific action/target/reason
/// is available. Non-empty by design — the frontend must always have
/// something to display.
const DEFAULT_INTENT_DESCRIPTION: &str = "我注意到你可能需要帮助整理当前任务";

/// Try to convert a judgment into a ForegroundIntervention.
///
/// Returns `Some(ForegroundIntervention)` for `JudgmentV1::Intervene`,
/// and `None` for `JudgmentV1::Hold`.
///
/// The `source_record_id` should be the session_id or bus record ID
/// that produced this judgment.
pub fn try_from_judgment(
    judgment: &JudgmentV1,
    source_record_id: &str,
) -> Option<ForegroundIntervention> {
    match judgment {
        JudgmentV1::Intervene => Some(ForegroundIntervention {
            intervention_id: Ulid::new().to_string(),
            intent_description: DEFAULT_INTENT_DESCRIPTION.to_string(),
            action_tier: ActionTier::ReadOnly,
            source_record_id: source_record_id.to_string(),
            created_at: Utc::now(),
        }),
        JudgmentV1::Hold => None,
    }
}

/// Convert a judgment into a ForegroundIntervention, panicking on Hold.
///
/// Use this when the caller has already verified the judgment is Intervene.
/// For safe usage, prefer `try_from_judgment`.
///
/// # Panics
/// Panics if the judgment is `JudgmentV1::Hold`.
pub fn from_judgment(judgment: &JudgmentV1, source_record_id: &str) -> ForegroundIntervention {
    try_from_judgment(judgment, source_record_id)
        .expect("from_judgment called with JudgmentV1::Hold — use try_from_judgment for conditional conversion")
}

#[cfg(test)]
mod tests {
    use super::*;

    // --- Acceptance criteria tests ---

    #[test]
    fn intervene_generates_foreground_intervention() {
        let judgment = JudgmentV1::Intervene;
        let result = try_from_judgment(&judgment, "sess_test_001");
        assert!(
            result.is_some(),
            "Intervene should generate a ForegroundIntervention"
        );
    }

    #[test]
    fn hold_does_not_generate_foreground_intervention() {
        let judgment = JudgmentV1::Hold;
        let result = try_from_judgment(&judgment, "sess_test_002");
        assert!(
            result.is_none(),
            "Hold should NOT generate a ForegroundIntervention"
        );
    }

    #[test]
    fn intervene_intent_description_is_nonempty() {
        let judgment = JudgmentV1::Intervene;
        let intervention = try_from_judgment(&judgment, "sess_test_003").unwrap();
        assert!(
            !intervention.intent_description.is_empty(),
            "intent_description must be non-empty"
        );
    }

    #[test]
    fn intervene_intervention_id_is_nonempty() {
        let judgment = JudgmentV1::Intervene;
        let intervention = try_from_judgment(&judgment, "sess_test_004").unwrap();
        assert!(
            !intervention.intervention_id.is_empty(),
            "intervention_id must be non-empty"
        );
    }

    // --- Threshold tests ---

    #[test]
    fn intervene_success_rate_100_percent() {
        // Every Intervene judgment must produce a valid intervention.
        for i in 0..50 {
            let judgment = JudgmentV1::Intervene;
            let result = try_from_judgment(&judgment, &format!("sess_stress_{}", i));
            assert!(
                result.is_some(),
                "Intervene #{} should produce intervention",
                i
            );
            let intervention = result.unwrap();
            assert!(!intervention.intervention_id.is_empty());
            assert!(!intervention.intent_description.is_empty());
        }
    }

    #[test]
    fn hold_false_positive_rate_0_percent() {
        // No Hold judgment should ever produce an intervention.
        for i in 0..50 {
            let judgment = JudgmentV1::Hold;
            let result = try_from_judgment(&judgment, &format!("sess_hold_{}", i));
            assert!(
                result.is_none(),
                "Hold #{} should NOT produce intervention (false positive)",
                i
            );
        }
    }

    // --- Structural tests ---

    #[test]
    fn intervention_id_is_valid_ulid() {
        let judgment = JudgmentV1::Intervene;
        let intervention = try_from_judgment(&judgment, "sess_ulid_test").unwrap();
        // ULID strings are 26 characters, Crockford's Base32
        assert_eq!(
            intervention.intervention_id.len(),
            26,
            "ULID string should be 26 characters"
        );
        assert!(
            intervention
                .intervention_id
                .chars()
                .all(|c| c.is_ascii_alphanumeric()),
            "ULID string should be alphanumeric"
        );
    }

    #[test]
    fn intervention_id_is_unique() {
        let judgment = JudgmentV1::Intervene;
        let a = try_from_judgment(&judgment, "sess_unique_a").unwrap();
        let b = try_from_judgment(&judgment, "sess_unique_b").unwrap();
        assert_ne!(
            a.intervention_id, b.intervention_id,
            "Each intervention should have a unique ID"
        );
    }

    #[test]
    fn source_record_id_is_preserved() {
        let judgment = JudgmentV1::Intervene;
        let intervention = try_from_judgment(&judgment, "sess_preserve_123").unwrap();
        assert_eq!(intervention.source_record_id, "sess_preserve_123");
    }

    #[test]
    fn action_tier_defaults_to_readonly() {
        let judgment = JudgmentV1::Intervene;
        let intervention = try_from_judgment(&judgment, "sess_tier_test").unwrap();
        assert_eq!(intervention.action_tier, ActionTier::ReadOnly);
    }

    #[test]
    fn created_at_is_recent() {
        let before = Utc::now();
        let judgment = JudgmentV1::Intervene;
        let intervention = try_from_judgment(&judgment, "sess_time_test").unwrap();
        let after = Utc::now();
        assert!(
            intervention.created_at >= before && intervention.created_at <= after,
            "created_at should be between before and after the call"
        );
    }

    #[test]
    fn from_judgment_panics_on_hold() {
        let judgment = JudgmentV1::Hold;
        let result = std::panic::catch_unwind(|| {
            from_judgment(&judgment, "sess_panic_test");
        });
        assert!(result.is_err(), "from_judgment should panic on Hold");
    }

    #[test]
    fn from_judgment_succeeds_on_intervene() {
        let judgment = JudgmentV1::Intervene;
        let intervention = from_judgment(&judgment, "sess_from_test");
        assert!(!intervention.intervention_id.is_empty());
        assert!(!intervention.intent_description.is_empty());
    }

    #[test]
    fn intervention_serializes_to_json() {
        let judgment = JudgmentV1::Intervene;
        let intervention = try_from_judgment(&judgment, "sess_json_test").unwrap();
        let json = serde_json::to_string(&intervention).unwrap();
        let parsed: serde_json::Value = serde_json::from_str(&json).unwrap();

        // Verify camelCase field names
        assert!(
            parsed.get("interventionId").is_some(),
            "missing interventionId"
        );
        assert!(
            parsed.get("intentDescription").is_some(),
            "missing intentDescription"
        );
        assert!(parsed.get("actionTier").is_some(), "missing actionTier");
        assert!(
            parsed.get("sourceRecordId").is_some(),
            "missing sourceRecordId"
        );
        assert!(parsed.get("createdAt").is_some(), "missing createdAt");
    }

    #[test]
    fn intervention_roundtrip_json() {
        let judgment = JudgmentV1::Intervene;
        let original = try_from_judgment(&judgment, "sess_roundtrip").unwrap();
        let json = serde_json::to_string(&original).unwrap();
        let restored: ForegroundIntervention = serde_json::from_str(&json).unwrap();

        assert_eq!(original.intervention_id, restored.intervention_id);
        assert_eq!(original.intent_description, restored.intent_description);
        assert_eq!(original.action_tier, restored.action_tier);
        assert_eq!(original.source_record_id, restored.source_record_id);
        assert_eq!(original.created_at, restored.created_at);
    }
}
