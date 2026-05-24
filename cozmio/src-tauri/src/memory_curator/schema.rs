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

/// AbstainReason.reason 字段的标准值集合。约定字符串而非 enum 是为了向后兼容
/// 旧 ledger 反序列化（reason 是 String 不是 enum）。
pub const ABSTAIN_REASON_NO_OP_GATE: &str = "no_op_gate";
pub const ABSTAIN_REASON_MODEL_SELF: &str = "model_self_abstain";
pub const ABSTAIN_REASON_MAX_STEPS: &str = "max_steps_exceeded";
pub const ABSTAIN_REASON_ALREADY_RUNNING: &str = "already_running";
pub const ABSTAIN_REASON_MODEL_FAILED: &str = "model_call_failed";

/// Approximate tokens = chars / TOKEN_CHAR_DIVISOR.
/// Spec §3.1 acknowledges this approximation.
pub const TOKEN_CHAR_DIVISOR: u64 = 4;

#[derive(Debug, Clone, Serialize, Deserialize, PartialEq, Eq)]
#[serde(tag = "kind")]
pub enum TriggerReason {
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
    /// Future extension slot §12.1 — manual user trigger from frontend.
    Manual,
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
    }
}
