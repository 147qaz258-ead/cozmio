use serde::{Deserialize, Serialize};

#[derive(Debug, Clone, PartialEq, Eq, Hash, Serialize, Deserialize)]
pub struct SkillId(pub String);

impl SkillId {
    pub fn new(value: impl Into<String>) -> Self {
        Self(value.into())
    }

    pub fn as_str(&self) -> &str {
        &self.0
    }
}

#[derive(Debug, Clone, Copy, PartialEq, Eq, Serialize, Deserialize)]
#[serde(rename_all = "snake_case")]
pub enum SkillRootKind {
    UserRuntime,
}

#[derive(Debug, Clone, Copy, PartialEq, Eq, Serialize, Deserialize)]
#[serde(rename_all = "snake_case")]
pub enum SkillLifecycle {
    Active,
    Stale,
    Archived,
    Superseded,
    Invalid,
}

#[derive(Debug, Clone, Copy, PartialEq, Eq, Serialize, Deserialize)]
#[serde(rename_all = "snake_case")]
pub enum SkillSourceStatus {
    Available,
    Missing,
    Redacted,
    Mixed,
}

#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize)]
pub struct SkillSourceRef {
    pub source_ref: String,
    pub source_kind: String,
    pub display_path: Option<String>,
    pub timestamp_range: Option<String>,
    pub content_hash: Option<String>,
    pub status: SkillSourceStatus,
    pub redaction_ref: Option<String>,
}

#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize)]
pub struct SkillMetadata {
    pub schema_version: u32,
    pub skill_id: SkillId,
    pub root_kind: SkillRootKind,
    pub display_name: String,
    pub description: Option<String>,
    pub relative_path: String,
    pub lifecycle: SkillLifecycle,
    pub pinned: bool,
    pub created_at: String,
    pub updated_at: String,
    pub last_used_at: Option<String>,
    pub use_count: u64,
    pub view_count: u64,
    pub patch_count: u64,
    pub tags: Vec<String>,
    pub source_refs: Vec<SkillSourceRef>,
    pub source_status: SkillSourceStatus,
    pub current_hash: String,
    pub superseded_by: Option<SkillId>,
    pub supersedes: Vec<SkillId>,
}

#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize)]
pub struct SkillIndexEntry {
    pub schema_version: u32,
    pub skill_id: SkillId,
    pub root_kind: SkillRootKind,
    pub display_name: String,
    pub description: Option<String>,
    pub relative_path: String,
    pub size_bytes: u64,
    pub updated_at: String,
    pub lifecycle: SkillLifecycle,
    pub pinned: bool,
    pub last_used_at: Option<String>,
    pub use_count: u64,
    pub view_count: u64,
    pub source_status: SkillSourceStatus,
    pub current_hash: String,
    pub tags: Vec<String>,
}

#[derive(Debug, Clone, Copy, PartialEq, Eq, Serialize, Deserialize)]
#[serde(rename_all = "snake_case")]
pub enum SkillUsageEventKind {
    Matched,
    Viewed,
    Used,
    Completed,
    Errored,
    Corrected,
    UserApproved,
    UserRejected,
    Patched,
    Merged,
    Superseded,
    Archived,
    Restored,
    RolledBack,
    Pinned,
}

#[derive(Debug, Clone, Default, PartialEq, Eq, Serialize, Deserialize)]
pub struct SkillMechanicalDetails {
    pub tool_call_count: Option<u64>,
    pub retry_count: Option<u64>,
    pub duration_ms: Option<u64>,
    pub error_count: Option<u64>,
    pub changed_file_count: Option<u64>,
    pub artifact_refs: Vec<String>,
    pub user_feedback_ref: Option<String>,
    pub correction_ref: Option<String>,
    pub truncation_status: Option<String>,
}

#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize)]
pub struct SkillUsageEvent {
    pub schema_version: u32,
    pub event_id: String,
    pub timestamp: String,
    pub skill_id: SkillId,
    pub event_kind: SkillUsageEventKind,
    pub run_ref: Option<String>,
    pub source_refs: Vec<SkillSourceRef>,
    pub mechanical_details: SkillMechanicalDetails,
    pub note: Option<String>,
}

#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize)]
pub struct SkillSnapshotManifest {
    pub schema_version: u32,
    pub snapshot_id: String,
    pub created_at: String,
    pub root_kind: SkillRootKind,
    pub snapshot_path: String,
    pub skill_file_refs: Vec<String>,
    pub metadata_refs: Vec<String>,
    pub index_ref: Option<String>,
    pub ledger_cursor: Option<String>,
    pub source_refs: Vec<SkillSourceRef>,
}

#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize)]
pub struct SkillAuditEvent {
    pub schema_version: u32,
    pub event_id: String,
    pub timestamp: String,
    pub skill_id: Option<SkillId>,
    pub action: String,
    pub actor: String,
    pub mode: Option<String>,
    pub old_hash: Option<String>,
    pub new_hash: Option<String>,
    pub changed_bytes: Option<i64>,
    pub source_refs: Vec<SkillSourceRef>,
    pub snapshot_id: Option<String>,
    pub audit_ref: Option<String>,
    pub reason: Option<String>,
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::skills::evolution::schemas::{
        FORBIDDEN_SCHEMA_KEYS, SKILL_AUDIT_SCHEMA_VERSION, SKILL_INDEX_SCHEMA_VERSION,
        SKILL_METADATA_SCHEMA_VERSION, SKILL_SNAPSHOT_SCHEMA_VERSION,
        SKILL_USAGE_EVENT_SCHEMA_VERSION,
    };

    fn source_ref() -> SkillSourceRef {
        SkillSourceRef {
            source_ref: "trace:run-1#turn-2".to_string(),
            source_kind: "trace".to_string(),
            display_path: Some("traces/run-1.jsonl".to_string()),
            timestamp_range: Some("2026-06-21T00:00:00Z/2026-06-21T00:01:00Z".to_string()),
            content_hash: Some("sha256:abc123".to_string()),
            status: SkillSourceStatus::Available,
            redaction_ref: None,
        }
    }

    fn metadata() -> SkillMetadata {
        SkillMetadata {
            schema_version: SKILL_METADATA_SCHEMA_VERSION,
            skill_id: SkillId::new("invoice-review"),
            root_kind: SkillRootKind::UserRuntime,
            display_name: "Invoice Review".to_string(),
            description: Some("Review invoice fields against source documents.".to_string()),
            relative_path: "memory/skills/invoice-review/SKILL.md".to_string(),
            lifecycle: SkillLifecycle::Active,
            pinned: true,
            created_at: "2026-06-21T00:00:00Z".to_string(),
            updated_at: "2026-06-21T00:00:00Z".to_string(),
            last_used_at: None,
            use_count: 0,
            view_count: 1,
            patch_count: 0,
            tags: vec!["finance".to_string()],
            source_refs: vec![source_ref()],
            source_status: SkillSourceStatus::Available,
            current_hash: "sha256:def456".to_string(),
            superseded_by: None,
            supersedes: Vec::new(),
        }
    }

    fn index_entry() -> SkillIndexEntry {
        SkillIndexEntry {
            schema_version: SKILL_INDEX_SCHEMA_VERSION,
            skill_id: SkillId::new("invoice-review"),
            root_kind: SkillRootKind::UserRuntime,
            display_name: "Invoice Review".to_string(),
            description: Some("Review invoice fields against source documents.".to_string()),
            relative_path: "memory/skills/invoice-review/SKILL.md".to_string(),
            size_bytes: 2048,
            updated_at: "2026-06-21T00:00:00Z".to_string(),
            lifecycle: SkillLifecycle::Active,
            pinned: true,
            last_used_at: None,
            use_count: 0,
            view_count: 1,
            source_status: SkillSourceStatus::Available,
            current_hash: "sha256:def456".to_string(),
            tags: vec!["finance".to_string()],
        }
    }

    fn usage_event() -> SkillUsageEvent {
        SkillUsageEvent {
            schema_version: SKILL_USAGE_EVENT_SCHEMA_VERSION,
            event_id: "evt-1".to_string(),
            timestamp: "2026-06-21T00:02:00Z".to_string(),
            skill_id: SkillId::new("invoice-review"),
            event_kind: SkillUsageEventKind::Used,
            run_ref: Some("trace:run-1".to_string()),
            source_refs: vec![source_ref()],
            mechanical_details: SkillMechanicalDetails {
                tool_call_count: Some(3),
                retry_count: Some(0),
                duration_ms: Some(1200),
                error_count: Some(0),
                changed_file_count: Some(1),
                artifact_refs: vec!["artifact:patch-1".to_string()],
                user_feedback_ref: None,
                correction_ref: None,
                truncation_status: Some("not_truncated".to_string()),
            },
            note: Some("model-authored note with cited trace refs".to_string()),
        }
    }

    fn snapshot_manifest() -> SkillSnapshotManifest {
        SkillSnapshotManifest {
            schema_version: SKILL_SNAPSHOT_SCHEMA_VERSION,
            snapshot_id: "snap-1".to_string(),
            created_at: "2026-06-21T00:03:00Z".to_string(),
            root_kind: SkillRootKind::UserRuntime,
            snapshot_path: "memory/skills/.snapshots/snap-1".to_string(),
            skill_file_refs: vec!["memory/skills/invoice-review/SKILL.md".to_string()],
            metadata_refs: vec!["memory/skills/invoice-review/metadata.json".to_string()],
            index_ref: Some("memory/skills/index.json".to_string()),
            ledger_cursor: Some("line:12".to_string()),
            source_refs: vec![source_ref()],
        }
    }

    fn audit_event() -> SkillAuditEvent {
        SkillAuditEvent {
            schema_version: SKILL_AUDIT_SCHEMA_VERSION,
            event_id: "audit-1".to_string(),
            timestamp: "2026-06-21T00:04:00Z".to_string(),
            skill_id: Some(SkillId::new("invoice-review")),
            action: "patch".to_string(),
            actor: "skill_evolution".to_string(),
            mode: Some("apply".to_string()),
            old_hash: Some("sha256:def456".to_string()),
            new_hash: Some("sha256:789abc".to_string()),
            changed_bytes: Some(42),
            source_refs: vec![source_ref()],
            snapshot_id: Some("snap-1".to_string()),
            audit_ref: Some("memory/skills/audit.jsonl#line=1".to_string()),
            reason: Some("Patch applied from explicit correction evidence.".to_string()),
        }
    }

    fn assert_roundtrip<T>(value: &T)
    where
        T: Serialize + for<'de> Deserialize<'de> + PartialEq + std::fmt::Debug,
    {
        let json = serde_json::to_string(value).expect("serialize value");
        let decoded: T = serde_json::from_str(&json).expect("deserialize value");
        assert_eq!(&decoded, value);
    }

    fn collect_keys(value: &serde_json::Value, out: &mut Vec<String>) {
        match value {
            serde_json::Value::Object(map) => {
                for (key, nested) in map {
                    out.push(key.to_string());
                    collect_keys(nested, out);
                }
            }
            serde_json::Value::Array(items) => {
                for item in items {
                    collect_keys(item, out);
                }
            }
            _ => {}
        }
    }

    #[test]
    fn domain_types_json_roundtrip() {
        assert_roundtrip(&SkillId::new("invoice-review"));
        assert_roundtrip(&SkillRootKind::UserRuntime);
        assert_roundtrip(&SkillLifecycle::Active);
        assert_roundtrip(&SkillLifecycle::Stale);
        assert_roundtrip(&SkillLifecycle::Archived);
        assert_roundtrip(&SkillLifecycle::Superseded);
        assert_roundtrip(&SkillLifecycle::Invalid);
        assert_roundtrip(&SkillSourceStatus::Available);
        assert_roundtrip(&SkillSourceStatus::Missing);
        assert_roundtrip(&SkillSourceStatus::Redacted);
        assert_roundtrip(&SkillSourceStatus::Mixed);
        assert_roundtrip(&source_ref());
        assert_roundtrip(&metadata());
        assert_roundtrip(&index_entry());
        assert_roundtrip(&SkillUsageEventKind::Matched);
        assert_roundtrip(&SkillUsageEventKind::Viewed);
        assert_roundtrip(&SkillUsageEventKind::Used);
        assert_roundtrip(&SkillUsageEventKind::Completed);
        assert_roundtrip(&SkillUsageEventKind::Errored);
        assert_roundtrip(&SkillUsageEventKind::Corrected);
        assert_roundtrip(&SkillUsageEventKind::UserApproved);
        assert_roundtrip(&SkillUsageEventKind::UserRejected);
        assert_roundtrip(&SkillUsageEventKind::Patched);
        assert_roundtrip(&SkillUsageEventKind::Merged);
        assert_roundtrip(&SkillUsageEventKind::Superseded);
        assert_roundtrip(&SkillUsageEventKind::Archived);
        assert_roundtrip(&SkillUsageEventKind::Restored);
        assert_roundtrip(&SkillUsageEventKind::RolledBack);
        assert_roundtrip(&SkillUsageEventKind::Pinned);
        assert_roundtrip(&usage_event().mechanical_details);
        assert_roundtrip(&usage_event());
        assert_roundtrip(&snapshot_manifest());
        assert_roundtrip(&audit_event());
    }

    #[test]
    fn pinned_is_metadata_overlay_not_lifecycle_state() {
        let value = serde_json::to_value(metadata()).expect("serialize metadata");
        assert_eq!(value["lifecycle"], "active");
        assert_eq!(value["pinned"], true);

        let lifecycle_values = [
            SkillLifecycle::Active,
            SkillLifecycle::Stale,
            SkillLifecycle::Archived,
            SkillLifecycle::Superseded,
            SkillLifecycle::Invalid,
        ]
        .into_iter()
        .map(|state| serde_json::to_value(state).expect("serialize lifecycle"))
        .collect::<Vec<_>>();

        assert!(!lifecycle_values
            .iter()
            .any(|value| value == &serde_json::Value::String("pinned".to_string())));
    }

    #[test]
    fn serialized_domain_keys_exclude_forbidden_schema_keys() {
        let values = vec![
            serde_json::to_value(metadata()).expect("metadata"),
            serde_json::to_value(index_entry()).expect("index entry"),
            serde_json::to_value(usage_event()).expect("usage event"),
            serde_json::to_value(snapshot_manifest()).expect("snapshot"),
            serde_json::to_value(audit_event()).expect("audit"),
        ];

        let mut keys = Vec::new();
        for value in values {
            collect_keys(&value, &mut keys);
        }

        for forbidden in FORBIDDEN_SCHEMA_KEYS {
            assert!(
                !keys.iter().any(|key| key == forbidden),
                "serialized schema key must not include {forbidden}"
            );
        }
    }

    #[test]
    fn enum_values_exclude_forbidden_lifecycle_states() {
        let lifecycle_values = [
            SkillLifecycle::Active,
            SkillLifecycle::Stale,
            SkillLifecycle::Archived,
            SkillLifecycle::Superseded,
            SkillLifecycle::Invalid,
        ]
        .into_iter()
        .map(|state| serde_json::to_value(state).expect("serialize lifecycle"))
        .collect::<Vec<_>>();

        for forbidden in ["fresh", "verified", "trusted", "broken"] {
            assert!(
                !lifecycle_values
                    .iter()
                    .any(|value| value == &serde_json::Value::String(forbidden.to_string())),
                "lifecycle enum must not include {forbidden}"
            );
        }
    }
}
