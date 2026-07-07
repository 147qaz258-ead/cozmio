use serde::{Deserialize, Serialize};

/// The five data classes defined in the runtime data directory contract spec.
#[derive(Debug, Clone, Serialize, Deserialize, PartialEq, Eq)]
pub enum RuntimeDataClass {
    /// Class A — program digestion input, never default model context.
    ActiveEvidence,
    /// Class B — model-visible memory (spine, branches, chunks).
    ModelVisibleMemory,
    /// Class C — runtime state, never exposed to model.
    RuntimeState,
    /// Class D — debug/audit traces.
    TraceAndAudit,
    /// Class E — quarantine candidates.
    LegacyArtifact,
}

/// Static classification for a top-level runtime directory.
#[derive(Debug, Clone, Serialize, Deserialize)]
pub struct TopLevelClassification {
    pub dir_name: String,
    pub owner: String,
    pub class: RuntimeDataClass,
    pub model_visibility: String,
    pub retention: String,
    pub cleanup_rule: String,
    pub legacy_replacement: Option<String>,
}

/// Returns the static classification table for all known top-level directories
/// under the runtime data root.
pub fn classify_top_level() -> Vec<TopLevelClassification> {
    vec![
        // New agent-native directories
        TopLevelClassification {
            dir_name: "perception".to_string(),
            owner: "screen_capture".to_string(),
            class: RuntimeDataClass::ActiveEvidence,
            model_visibility: "never_default".to_string(),
            retention: "rolling_7d".to_string(),
            cleanup_rule: "vacuum_sqlite_weekly".to_string(),
            legacy_replacement: None,
        },
        TopLevelClassification {
            dir_name: "state".to_string(),
            owner: "world_projector".to_string(),
            class: RuntimeDataClass::ActiveEvidence,
            model_visibility: "evidence_only".to_string(),
            retention: "rolling_30d_days_7d_current".to_string(),
            cleanup_rule: "delete_days_older_than_30d_current_sliding_30min".to_string(),
            legacy_replacement: None,
        },
        TopLevelClassification {
            dir_name: "output".to_string(),
            owner: "logging".to_string(),
            class: RuntimeDataClass::TraceAndAudit,
            model_visibility: "audit_only".to_string(),
            retention: "rolling_30d".to_string(),
            cleanup_rule: "delete_jsonl_older_than_30d".to_string(),
            legacy_replacement: None,
        },
        TopLevelClassification {
            dir_name: "errors".to_string(),
            owner: "error_recorder".to_string(),
            class: RuntimeDataClass::TraceAndAudit,
            model_visibility: "never_default".to_string(),
            retention: "rolling_30d".to_string(),
            cleanup_rule: "delete_jsonl_older_than_30d".to_string(),
            legacy_replacement: None,
        },
        TopLevelClassification {
            dir_name: "cache".to_string(),
            owner: "runtime".to_string(),
            class: RuntimeDataClass::RuntimeState,
            model_visibility: "none".to_string(),
            retention: "current_session".to_string(),
            cleanup_rule: "delete_on_exit".to_string(),
            legacy_replacement: None,
        },
        TopLevelClassification {
            dir_name: "config".to_string(),
            owner: "runtime".to_string(),
            class: RuntimeDataClass::RuntimeState,
            model_visibility: "none".to_string(),
            retention: "keep_all".to_string(),
            cleanup_rule: "manual".to_string(),
            legacy_replacement: None,
        },
        // Retained directories
        TopLevelClassification {
            dir_name: "memory".to_string(),
            owner: "memory_runtime".to_string(),
            class: RuntimeDataClass::ModelVisibleMemory,
            model_visibility: "spine_default_branches_on_demand".to_string(),
            retention: "keep_all".to_string(),
            cleanup_rule: "spine_and_branches_only_active_model_entrance".to_string(),
            legacy_replacement: None,
        },
        TopLevelClassification {
            dir_name: "memory_curator".to_string(),
            owner: "memory_runtime".to_string(),
            class: RuntimeDataClass::TraceAndAudit,
            model_visibility: "audit_only".to_string(),
            retention: "rolling_30d".to_string(),
            cleanup_rule: "delete_jsonl_older_than_30d".to_string(),
            legacy_replacement: None,
        },
        // Legacy directories (pre-migration)
        TopLevelClassification {
            dir_name: "fact_stream".to_string(),
            owner: "legacy_pre_migration".to_string(),
            class: RuntimeDataClass::LegacyArtifact,
            model_visibility: "none".to_string(),
            retention: "quarantine".to_string(),
            cleanup_rule: "migrate_to_perception_events_fact_stream".to_string(),
            legacy_replacement: Some("perception/events/fact_stream".to_string()),
        },
        TopLevelClassification {
            dir_name: "screen_memory".to_string(),
            owner: "legacy_pre_migration".to_string(),
            class: RuntimeDataClass::LegacyArtifact,
            model_visibility: "none".to_string(),
            retention: "quarantine".to_string(),
            cleanup_rule: "migrate_to_perception_screen".to_string(),
            legacy_replacement: Some("perception/screen".to_string()),
        },
        TopLevelClassification {
            dir_name: "world".to_string(),
            owner: "legacy_pre_migration".to_string(),
            class: RuntimeDataClass::LegacyArtifact,
            model_visibility: "none".to_string(),
            retention: "quarantine".to_string(),
            cleanup_rule: "migrate_to_state_world".to_string(),
            legacy_replacement: Some("state/world".to_string()),
        },
        TopLevelClassification {
            dir_name: "recall_agent".to_string(),
            owner: "legacy_pre_migration".to_string(),
            class: RuntimeDataClass::LegacyArtifact,
            model_visibility: "none".to_string(),
            retention: "quarantine".to_string(),
            cleanup_rule: "migrate_to_memory_recall".to_string(),
            legacy_replacement: Some("memory/recall".to_string()),
        },
        TopLevelClassification {
            dir_name: "traces".to_string(),
            owner: "legacy_pre_migration".to_string(),
            class: RuntimeDataClass::LegacyArtifact,
            model_visibility: "none".to_string(),
            retention: "quarantine".to_string(),
            cleanup_rule: "migrate_to_output_logs_trace".to_string(),
            legacy_replacement: Some("output/logs/trace".to_string()),
        },
        // Other legacy directories
        TopLevelClassification {
            dir_name: "memory_compaction".to_string(),
            owner: "legacy_memory_v1".to_string(),
            class: RuntimeDataClass::LegacyArtifact,
            model_visibility: "none".to_string(),
            retention: "quarantine".to_string(),
            cleanup_rule: "move_to_archive_after_verifier_proof".to_string(),
            legacy_replacement: Some("memory/spine.md + memory/branches".to_string()),
        },
        TopLevelClassification {
            dir_name: "memory_protocol".to_string(),
            owner: "legacy_memory_v1".to_string(),
            class: RuntimeDataClass::LegacyArtifact,
            model_visibility: "none".to_string(),
            retention: "quarantine".to_string(),
            cleanup_rule: "move_to_archive_after_verifier_proof".to_string(),
            legacy_replacement: Some("output/logs/trace/model_runs + memory_runtime".to_string()),
        },
        TopLevelClassification {
            dir_name: "docs".to_string(),
            owner: "legacy_context".to_string(),
            class: RuntimeDataClass::LegacyArtifact,
            model_visibility: "none".to_string(),
            retention: "quarantine".to_string(),
            cleanup_rule: "move_to_archive_after_verifier_proof".to_string(),
            legacy_replacement: Some("memory/spine.md".to_string()),
        },
        TopLevelClassification {
            dir_name: "cozmio".to_string(),
            owner: "agent_query_api".to_string(),
            class: RuntimeDataClass::RuntimeState,
            model_visibility: "none".to_string(),
            retention: "current_session".to_string(),
            cleanup_rule: "delete_on_exit".to_string(),
            legacy_replacement: None,
        },
        TopLevelClassification {
            dir_name: "verification".to_string(),
            owner: "verification".to_string(),
            class: RuntimeDataClass::TraceAndAudit,
            model_visibility: "none".to_string(),
            retention: "keep_all".to_string(),
            cleanup_rule: "manual".to_string(),
            legacy_replacement: None,
        },
        TopLevelClassification {
            dir_name: "content-store".to_string(),
            owner: "legacy_content".to_string(),
            class: RuntimeDataClass::LegacyArtifact,
            model_visibility: "none".to_string(),
            retention: "quarantine".to_string(),
            cleanup_rule: "move_to_archive_after_verifier_proof".to_string(),
            legacy_replacement: None,
        },
        TopLevelClassification {
            dir_name: "shadow-mode".to_string(),
            owner: "legacy_decision".to_string(),
            class: RuntimeDataClass::LegacyArtifact,
            model_visibility: "none".to_string(),
            retention: "quarantine".to_string(),
            cleanup_rule: "move_to_archive_after_verifier_proof".to_string(),
            legacy_replacement: None,
        },
    ]
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn classify_has_all_known_dirs() {
        let table = classify_top_level();
        assert!(table.len() >= 14);
        let names: Vec<&str> = table.iter().map(|c| c.dir_name.as_str()).collect();
        assert!(names.contains(&"fact_stream"));
        assert!(names.contains(&"screen_memory"));
        assert!(names.contains(&"world"));
        assert!(names.contains(&"memory"));
        assert!(names.contains(&"memory_compaction"));
        assert!(names.contains(&"memory_protocol"));
    }

    #[test]
    fn legacy_dirs_are_classified_correctly() {
        let table = classify_top_level();
        let legacy: Vec<&TopLevelClassification> = table
            .iter()
            .filter(|c| c.class == RuntimeDataClass::LegacyArtifact)
            .collect();
        let legacy_names: Vec<&str> = legacy.iter().map(|c| c.dir_name.as_str()).collect();
        assert!(legacy_names.contains(&"memory_compaction"));
        assert!(legacy_names.contains(&"memory_protocol"));
        assert!(legacy_names.contains(&"docs"));
    }

    #[test]
    fn evidence_dirs_are_active_evidence() {
        let table = classify_top_level();
        let evidence: Vec<&TopLevelClassification> = table
            .iter()
            .filter(|c| c.class == RuntimeDataClass::ActiveEvidence)
            .collect();
        let names: Vec<&str> = evidence.iter().map(|c| c.dir_name.as_str()).collect();
        assert!(names.contains(&"fact_stream"));
        assert!(names.contains(&"screen_memory"));
        assert!(names.contains(&"world"));
    }

    #[test]
    fn memory_is_model_visible() {
        let table = classify_top_level();
        let memory = table.iter().find(|c| c.dir_name == "memory").unwrap();
        assert_eq!(memory.class, RuntimeDataClass::ModelVisibleMemory);
        assert_eq!(memory.model_visibility, "spine_default_branches_on_demand");
    }
}
