//! Schema constants and trigger/ledger types for the Memory Curator.

use serde::{Deserialize, Serialize};

/// The 6 fixed top-level directory names allowed under <memory_root>/.
/// Curator may freely create subdirectories and files within these.
pub const MEMORY_DIR_NAMES: &[&str] = &[
    "decisions",
    "lessons",
    "preferences",
    "procedures",
    "facts",
    "open_questions",
];

/// Curator ReAct step budget per run (vs Recall 8).
pub const CURATOR_MAX_STEPS: u32 = 30;

/// Curator inference temperature (vs Recall 0.2 — curator needs slight creativity).
pub const CURATOR_TEMPERATURE: f32 = 0.3;

/// Curator per-step max output tokens (vs Recall 2048).
pub const CURATOR_NUM_PREDICT: u32 = 4096;

/// Trigger monitor tick interval in seconds.
pub const TRIGGER_TICK_SECS: u64 = 60;

/// Minimum seconds between two curator runs (debounce).
pub const TRIGGER_DEBOUNCE_SECS: u64 = 300;

/// Pending-trace token threshold to fire trigger.
pub const TRIGGER_TRACE_TOKEN_THRESHOLD: u64 = 5000;

/// Single memory md file token threshold to fire trigger.
pub const TRIGGER_MEMORY_FILE_TOKEN_THRESHOLD: u64 = 8000;

/// Idle threshold in seconds before non-emergency triggers fire.
pub const IDLE_THRESHOLD_SECS: u64 = 1800;

/// Hard limit on pending trace tokens — fires regardless of idle state.
pub const TRIGGER_TRACE_HARD_LIMIT: u64 = 50_000;

/// Idle threshold for WorldProjection trigger (10 minutes).
/// User must be inactive for this long before Curator runs.
pub const IDLE_TRIGGER_SECS: u64 = 600;

/// Minimum new world projection events to trigger Curator.
/// Prevents firing when there's nothing new to compress.
pub const WORLD_EVENTS_THRESHOLD: usize = 100;

/// AbstainReason.reason 字段的标准值集合。约定字符串而非 enum 是为了向后兼容
/// 旧 ledger 反序列化（reason 是 String 不是 enum）。
pub const ABSTAIN_REASON_NO_OP_GATE: &str = "no_op_gate";
pub const ABSTAIN_REASON_MODEL_SELF: &str = "model_self_abstain";
pub const ABSTAIN_REASON_MAX_STEPS: &str = "max_steps_exceeded";
pub const ABSTAIN_REASON_ALREADY_RUNNING: &str = "already_running";
pub const ABSTAIN_REASON_MODEL_FAILED: &str = "model_call_failed";
pub const LEDGER_OUTCOME_COMPLETED_WITH_WRITE: &str = "completed_with_write";
pub const LEDGER_OUTCOME_COMPLETED_WITHOUT_WRITE: &str = "completed_without_write";

/// Approximate tokens = chars / TOKEN_CHAR_DIVISOR.
/// Spec §3.1 acknowledges this approximation.
pub const TOKEN_CHAR_DIVISOR: u64 = 4;

/// Placeholder frame_id used by bootstrap.md (system-generated, no real frame).
/// Must be 26 uppercase chars to pass evidence_ref validation.
pub const PLACEHOLDER_FRAME_ID: &str = "00000000000000000000000000";

/// Deep idle threshold: trigger IdleReflection regardless of trace tokens.
/// Default 60 min — longer than IDLE_THRESHOLD_SECS (30 min) so we don't
/// double-trigger normal idle path.
pub const IDLE_DEEP_SECS: u64 = 3600;

/// Local hour at which nightly schedule fires (24h, 0-23). Default 03:00.
/// Configurable via config.json field `curator_nightly_hour` (Option<u32>).
pub const DEFAULT_NIGHTLY_HOUR: u32 = 3;

/// Window during which nightly trigger is eligible to fire (after schedule_hour).
/// Once fired, ledger.last_nightly_run_ts_ms tracks; won't re-fire same day.
pub const NIGHTLY_WINDOW_MINUTES: u32 = 60;

#[derive(Debug, Clone, Serialize, Deserialize, PartialEq, Eq)]
#[serde(tag = "kind")]
pub enum TriggerReason {
    /// First-run bootstrap: all 6 memory dirs empty AND no curator run in ledger.
    /// Fires once per app lifetime (per data_dir). Idempotent via ledger check.
    Bootstrap,
    TraceAccumulated {
        tokens: u64,
    },
    HighPriorityFeedback {
        count: u64,
    },
    MemoryFileOversized {
        path: String,
        tokens: u64,
    },
    TraceAccumulatedAfterIdle {
        tokens: u64,
        idle_secs: u64,
    },
    TraceHardLimit {
        tokens: u64,
    },
    /// User has been idle >= IDLE_DEEP_SECS (default 60min) AND there exists
    /// any unconsumed fact_stream / screen_memory activity worth reflecting.
    /// Fires regardless of trace token count.
    /// (DMN spontaneous thought + Nature 2025 free-flight replay)
    IdleReflection {
        idle_secs: u64,
        fact_stream_pending_rows: u64,
        screen_memory_pending_frames: u64,
    },
    /// Periodic schedule (nightly default 03:00 local time).
    /// Fires once per scheduled window regardless of activity.
    /// (Anthropic Dreaming "scheduled process")
    NightlySchedule {
        schedule_hour: u32,
        scheduled_at_ms: i64,
    },
    /// Future extension slot §12.1 — manual user trigger from frontend.
    Manual,
    /// User has been idle >= IDLE_TRIGGER_SECS AND world projection has
    /// accumulated >= WORLD_EVENTS_THRESHOLD new events since last cursor.
    /// This is the primary trigger for the memory compression flywheel.
    WorldProjection {
        idle_secs: u64,
        new_events: usize,
    },
}

#[derive(Debug, Clone, Serialize, Deserialize)]
pub struct ConsumedTrace {
    pub session_id: String,
    pub consumed_event_count: u64,
    pub consumed_to_event_idx: u64,
}

#[derive(Debug, Clone, Serialize, Deserialize)]
#[serde(tag = "action")]
pub enum CuratorAction {
    #[serde(rename = "generic_write")]
    GenericWrite {
        path: String,
        mode: String,
        audit_path: String,
        old_hash: String,
        new_hash: String,
    },
    #[serde(rename = "write_memory")]
    WriteMemory {
        path: String,
        operation: String, // "create" | "update"
        evidence_refs_count: usize,
    },
    #[serde(rename = "supersede_memory")]
    SupersedeMemory {
        old_path: String,
        new_path: String,
        reason: String,
    },
}

#[derive(Debug, Clone, Serialize, Deserialize)]
pub struct AbstainReason {
    pub reason: String,
    pub detail: Option<String>,
}

#[derive(Debug, Clone, Serialize, Deserialize, Default)]
pub struct TokensUsed {
    pub prompt: u32,
    pub completion: u32,
}

#[derive(Debug, Clone, Serialize, Deserialize)]
pub struct ConsumptionLedgerEntry {
    pub curator_run_id: String,
    pub started_at_ms: i64,
    pub ended_at_ms: i64,
    pub trigger_reason: TriggerReason,
    pub consumed_traces: Vec<ConsumedTrace>,
    pub actions: Vec<CuratorAction>,
    pub abstain: Option<AbstainReason>,
    pub tokens_used: TokensUsed,
    pub total_steps: u32,
    pub model: String,
    pub cozmio_version: String,
}

pub fn classify_ledger_outcome(entry: &ConsumptionLedgerEntry) -> String {
    match &entry.abstain {
        Some(abstain) => abstain.reason.clone(),
        None if entry.actions.is_empty() => LEDGER_OUTCOME_COMPLETED_WITHOUT_WRITE.to_string(),
        None => LEDGER_OUTCOME_COMPLETED_WITH_WRITE.to_string(),
    }
}

// === A-Mem Frontmatter types (RP-3) ===

/// YAML frontmatter at the top of every memory md file.
/// Enforced by `storage::write_md` on create; preserved on update.
#[derive(Debug, Clone, Serialize, Deserialize, PartialEq)]
pub struct MdFrontmatter {
    /// ULID — immutable after creation.
    pub id: String,
    /// ISO 8601 timestamp — immutable after creation.
    pub created: String,
    /// ISO 8601 timestamp — refreshed on every metadata or body change.
    pub updated: String,
    /// Cross-md link network (Zettelkasten edges).
    #[serde(default)]
    pub links: Vec<MdLink>,
    /// Append-only log of metadata changes.
    #[serde(default)]
    pub evolution_history: Vec<EvolutionEntry>,
}

/// A directional link from this md to another md.
#[derive(Debug, Clone, Serialize, Deserialize, PartialEq)]
pub struct MdLink {
    /// Target md's frontmatter id (ULID).
    pub to_id: String,
    /// One of: derived_from / strengthens / contradicts / refines.
    #[serde(rename = "type")]
    pub link_type: String,
    /// Human-readable note explaining the link.
    #[serde(default)]
    pub note: String,
}

/// One entry in the evolution_history append-only log.
#[derive(Debug, Clone, Serialize, Deserialize, PartialEq)]
pub struct EvolutionEntry {
    /// ISO 8601 timestamp of the change.
    pub timestamp: String,
    /// curator-run-id that made the change.
    pub by: String,
    /// What happened: created / body_updated / tags_updated / link_added / context_updated.
    pub action: String,
    /// Optional: previous value for audit trail.
    #[serde(default)]
    pub from: Option<String>,
    /// Optional: new value for audit trail.
    #[serde(default)]
    pub to: Option<String>,
}

/// Valid link types (code validates against this list, model chooses from it).
pub const VALID_LINK_TYPES: &[&str] = &["derived_from", "strengthens", "contradicts", "refines"];

/// Metadata passed to `storage::write_md` when creating or updating an md.
#[derive(Debug, Clone, Default)]
pub struct WriteMetadata {
    /// The curator-run-id performing this write.
    pub by_run_id: String,
    /// New links to add to the frontmatter (merged with existing on update).
    pub links: Vec<MdLink>,
}

/// Describes a metadata-only update to an existing md's frontmatter.
#[derive(Debug, Clone)]
pub struct NeighborMetadataUpdate {
    /// Relative path of the target md (e.g. "decisions/foo.md").
    pub target_path: String,
    /// The curator-run-id performing this update.
    pub by_run_id: String,
    /// What to change.
    pub action: NeighborAction,
}

/// The kind of metadata change to apply to a neighbor md.
#[derive(Debug, Clone)]
pub enum NeighborAction {
    /// Add a reverse link from the neighbor to the new md.
    AddLink {
        to_id: String,
        link_type: String,
        note: String,
    },
    /// Replace the neighbor's tags list.
    UpdateTags {
        from_tags: Vec<String>,
        to_tags: Vec<String>,
    },
    /// Replace the neighbor's context description.
    UpdateContext {
        from_context: String,
        to_context: String,
    },
}

#[cfg(test)]
mod tests {
    use super::*;
    use std::collections::HashSet;

    #[test]
    fn memory_dir_names_are_six_and_unique() {
        assert_eq!(MEMORY_DIR_NAMES.len(), 6);
        let set: HashSet<&&str> = MEMORY_DIR_NAMES.iter().collect();
        assert_eq!(set.len(), 6, "MEMORY_DIR_NAMES must be unique");
    }

    #[test]
    fn trigger_reason_round_trip() {
        let cases = vec![
            TriggerReason::Bootstrap,
            TriggerReason::TraceAccumulated { tokens: 5123 },
            TriggerReason::HighPriorityFeedback { count: 3 },
            TriggerReason::MemoryFileOversized {
                path: "decisions/2026-05-22-foo.md".to_string(),
                tokens: 9001,
            },
            TriggerReason::TraceAccumulatedAfterIdle {
                tokens: 6000,
                idle_secs: 2000,
            },
            TriggerReason::TraceHardLimit { tokens: 51000 },
            TriggerReason::IdleReflection {
                idle_secs: 3600,
                fact_stream_pending_rows: 100,
                screen_memory_pending_frames: 50,
            },
            TriggerReason::NightlySchedule {
                schedule_hour: 3,
                scheduled_at_ms: 1_700_000_000_000,
            },
            TriggerReason::Manual,
            TriggerReason::WorldProjection {
                idle_secs: 600,
                new_events: 150,
            },
        ];
        for case in cases {
            let s = serde_json::to_string(&case).expect("serialize");
            let back: TriggerReason = serde_json::from_str(&s).expect("deserialize");
            assert_eq!(case, back);
        }
    }

    #[test]
    fn consumed_trace_round_trip() {
        let ct = ConsumedTrace {
            session_id: "01HX-test".to_string(),
            consumed_event_count: 42,
            consumed_to_event_idx: 41,
        };
        let s = serde_json::to_string(&ct).expect("serialize");
        let back: ConsumedTrace = serde_json::from_str(&s).expect("deserialize");
        assert_eq!(back.session_id, ct.session_id);
        assert_eq!(back.consumed_event_count, ct.consumed_event_count);
        assert_eq!(back.consumed_to_event_idx, ct.consumed_to_event_idx);
    }

    #[test]
    fn ledger_entry_round_trip() {
        let entry = ConsumptionLedgerEntry {
            curator_run_id: "run-01HX".to_string(),
            started_at_ms: 1_700_000_000_000,
            ended_at_ms: 1_700_000_030_000,
            trigger_reason: TriggerReason::TraceAccumulated { tokens: 5500 },
            consumed_traces: vec![ConsumedTrace {
                session_id: "01HX-a".to_string(),
                consumed_event_count: 10,
                consumed_to_event_idx: 9,
            }],
            actions: vec![
                CuratorAction::WriteMemory {
                    path: "decisions/foo.md".to_string(),
                    operation: "create".to_string(),
                    evidence_refs_count: 3,
                },
                CuratorAction::SupersedeMemory {
                    old_path: "facts/old.md".to_string(),
                    new_path: "facts/new.md".to_string(),
                    reason: "outdated".to_string(),
                },
            ],
            abstain: None,
            tokens_used: TokensUsed {
                prompt: 1024,
                completion: 512,
            },
            total_steps: 7,
            model: "test-model".to_string(),
            cozmio_version: "0.1.0".to_string(),
        };
        let s = serde_json::to_string(&entry).expect("serialize");
        let back: ConsumptionLedgerEntry = serde_json::from_str(&s).expect("deserialize");
        assert_eq!(back.curator_run_id, entry.curator_run_id);
        assert_eq!(back.started_at_ms, entry.started_at_ms);
        assert_eq!(back.ended_at_ms, entry.ended_at_ms);
        assert_eq!(back.trigger_reason, entry.trigger_reason);
        assert_eq!(back.consumed_traces.len(), 1);
        assert_eq!(back.actions.len(), 2);
        assert_eq!(back.total_steps, 7);
        assert_eq!(back.tokens_used.prompt, 1024);
        assert_eq!(back.tokens_used.completion, 512);
        assert_eq!(back.model, "test-model");
        assert_eq!(back.cozmio_version, "0.1.0");
    }

    #[test]
    fn abstain_reason_constants_match_expected_strings() {
        // These exact strings are used in ledger JSONL for backward compatibility.
        // Changing them would break deserialization of old entries.
        assert_eq!(ABSTAIN_REASON_NO_OP_GATE, "no_op_gate");
        assert_eq!(ABSTAIN_REASON_MODEL_SELF, "model_self_abstain");
        assert_eq!(ABSTAIN_REASON_MAX_STEPS, "max_steps_exceeded");
        assert_eq!(ABSTAIN_REASON_ALREADY_RUNNING, "already_running");
        assert_eq!(ABSTAIN_REASON_MODEL_FAILED, "model_call_failed");
        assert_eq!(LEDGER_OUTCOME_COMPLETED_WITH_WRITE, "completed_with_write");
        assert_eq!(
            LEDGER_OUTCOME_COMPLETED_WITHOUT_WRITE,
            "completed_without_write"
        );
    }

    #[test]
    fn classify_ledger_outcome_distinguishes_write_no_write_and_abstain() {
        let with_write = ConsumptionLedgerEntry {
            curator_run_id: "run-write".to_string(),
            started_at_ms: 1,
            ended_at_ms: 2,
            trigger_reason: TriggerReason::Manual,
            consumed_traces: vec![],
            actions: vec![CuratorAction::WriteMemory {
                path: "facts/test.md".to_string(),
                operation: "create".to_string(),
                evidence_refs_count: 1,
            }],
            abstain: None,
            tokens_used: TokensUsed::default(),
            total_steps: 1,
            model: "test-model".to_string(),
            cozmio_version: "0.1.0".to_string(),
        };
        assert_eq!(
            classify_ledger_outcome(&with_write),
            LEDGER_OUTCOME_COMPLETED_WITH_WRITE
        );

        let without_write = ConsumptionLedgerEntry {
            curator_run_id: "run-no-write".to_string(),
            started_at_ms: 1,
            ended_at_ms: 2,
            trigger_reason: TriggerReason::Manual,
            consumed_traces: vec![],
            actions: vec![],
            abstain: None,
            tokens_used: TokensUsed::default(),
            total_steps: 1,
            model: "test-model".to_string(),
            cozmio_version: "0.1.0".to_string(),
        };
        assert_eq!(
            classify_ledger_outcome(&without_write),
            LEDGER_OUTCOME_COMPLETED_WITHOUT_WRITE
        );

        let abstained = ConsumptionLedgerEntry {
            curator_run_id: "run-abstain".to_string(),
            started_at_ms: 1,
            ended_at_ms: 2,
            trigger_reason: TriggerReason::Manual,
            consumed_traces: vec![],
            actions: vec![],
            abstain: Some(AbstainReason {
                reason: ABSTAIN_REASON_MODEL_SELF.to_string(),
                detail: None,
            }),
            tokens_used: TokensUsed::default(),
            total_steps: 1,
            model: "test-model".to_string(),
            cozmio_version: "0.1.0".to_string(),
        };
        assert_eq!(
            classify_ledger_outcome(&abstained),
            ABSTAIN_REASON_MODEL_SELF
        );
    }
}
