pub const SKILL_METADATA_SCHEMA_VERSION: u32 = 1;
pub const SKILL_INDEX_SCHEMA_VERSION: u32 = 1;
pub const SKILL_USAGE_EVENT_SCHEMA_VERSION: u32 = 1;
pub const SKILL_SNAPSHOT_SCHEMA_VERSION: u32 = 1;
pub const SKILL_AUDIT_SCHEMA_VERSION: u32 = 1;

pub const FORBIDDEN_SCHEMA_KEYS: &[&str] = &[
    "confidence",
    "quality_score",
    "maturity_score",
    "success_rate",
    "fresh",
    "verified",
    "trusted",
    "broken",
    "user_intent",
    "importance",
    "urgency",
    "task_stage",
    "is_focused",
    "stuck",
    "workflow_stage",
];
