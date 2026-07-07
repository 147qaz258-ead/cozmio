//! Compaction policy definitions and trace evidence for recall sessions.
//!
//! CompactionPolicy defines the tunable parameters for each compaction strategy
//! (microcompact, autocompact, snip, context_collapse). CompactionTracer writes
//! per-session JSONL evidence so compaction decisions are auditable.

use serde::{Deserialize, Serialize};
use std::fs::OpenOptions;
use std::io::Write;
use std::path::{Path, PathBuf};
use std::time::{SystemTime, UNIX_EPOCH};

// ---------------------------------------------------------------------------
// Sub-policies
// ---------------------------------------------------------------------------

/// Policy for micro-compact: prune large tool results in-place.
#[derive(Debug, Clone, Serialize, Deserialize)]
pub struct MicrocompactPolicy {
    /// Maximum characters a tool result may have before pruning.
    pub max_tool_result_chars: usize,
    /// Number of most-recent tool results to preserve (never prune).
    pub preserve_recent_count: usize,
    /// Template inserted in place of a pruned result.
    /// `{index}` and `{original_chars}` are substituted at runtime.
    pub replacement_template: String,
}

impl Default for MicrocompactPolicy {
    fn default() -> Self {
        Self {
            max_tool_result_chars: 5000,
            preserve_recent_count: 3,
            replacement_template: "[pruned: tool_result idx={index} chars={original_chars}]"
                .to_string(),
        }
    }
}

/// Policy for auto-compact: model-driven summarization when context fills up.
#[derive(Debug, Clone, Serialize, Deserialize)]
pub struct AutocompactPolicy {
    /// Fraction of context window that triggers compaction (0.0–1.0).
    pub trigger_threshold: f64,
    /// Target ratio after compaction (compress to this fraction of window).
    pub target_ratio: f64,
    /// Whether to preserve the system prompt during compaction.
    pub preserve_system_prompt: bool,
    /// Number of most-recent messages to preserve verbatim.
    pub preserve_recent_n_messages: usize,
    /// Whether to keep tool_use + tool_result pairs together.
    pub preserve_tool_use_result_pairs: bool,
    /// Maximum compaction rounds per session (prevents infinite loops).
    pub max_compaction_rounds: usize,
}

impl Default for AutocompactPolicy {
    fn default() -> Self {
        Self {
            trigger_threshold: 0.8,
            target_ratio: 0.5,
            preserve_system_prompt: true,
            preserve_recent_n_messages: 10,
            preserve_tool_use_result_pairs: true,
            max_compaction_rounds: 3,
        }
    }
}

/// Policy for snip: drop oldest messages when message count exceeds limit.
#[derive(Debug, Clone, Serialize, Deserialize)]
pub struct SnipPolicy {
    /// Whether snip compaction is enabled.
    pub enabled: bool,
    /// Maximum messages before snip triggers.
    pub max_messages: usize,
    /// Number of most-recent messages to preserve.
    pub preserve_recent_count: usize,
}

impl Default for SnipPolicy {
    fn default() -> Self {
        Self {
            enabled: true,
            max_messages: 100,
            preserve_recent_count: 20,
        }
    }
}

/// Policy for context collapse: aggressive compression when context is nearly full.
#[derive(Debug, Clone, Serialize, Deserialize)]
pub struct ContextCollapsePolicy {
    /// Whether context collapse is enabled.
    pub enabled: bool,
    /// Fraction of context window that triggers collapse (0.0–1.0).
    pub trigger_threshold: f64,
    /// Target ratio after collapse.
    pub target_ratio: f64,
}

impl Default for ContextCollapsePolicy {
    fn default() -> Self {
        Self {
            enabled: true,
            trigger_threshold: 0.9,
            target_ratio: 0.6,
        }
    }
}

// ---------------------------------------------------------------------------
// Top-level policy
// ---------------------------------------------------------------------------

/// Aggregated compaction policy loaded from cozmio.json or defaults.
#[derive(Debug, Clone, Serialize, Deserialize)]
pub struct CompactionPolicy {
    pub microcompact: MicrocompactPolicy,
    pub autocompact: AutocompactPolicy,
    pub snip: SnipPolicy,
    pub context_collapse: ContextCollapsePolicy,
}

impl Default for CompactionPolicy {
    fn default() -> Self {
        Self {
            microcompact: MicrocompactPolicy::default(),
            autocompact: AutocompactPolicy::default(),
            snip: SnipPolicy::default(),
            context_collapse: ContextCollapsePolicy::default(),
        }
    }
}

// ---------------------------------------------------------------------------
// Compaction trace
// ---------------------------------------------------------------------------

/// A single compaction step recorded as evidence.
#[derive(Debug, Clone, Serialize)]
pub struct CompactionTraceEntry {
    pub session_id: String,
    /// Which compaction step was applied.
    pub step: String,
    /// Estimated token count before compaction.
    pub before_tokens: usize,
    /// Estimated token count after compaction.
    pub after_tokens: usize,
    /// Message count before compaction.
    pub before_messages: usize,
    /// Message count after compaction.
    pub after_messages: usize,
    /// Epoch milliseconds when this step was applied.
    pub timestamp_ms: i64,
}

/// Append-only JSONL tracer for compaction events.
///
/// Each session gets its own file at `{data_dir}/traces/compaction/{session_id}.jsonl`.
pub struct CompactionTracer {
    trace_dir: PathBuf,
    session_id: String,
}

impl CompactionTracer {
    /// Create a tracer for the given data directory and session.
    pub fn new(data_dir: &Path, session_id: &str) -> Self {
        Self {
            trace_dir: data_dir.join("traces").join("compaction"),
            session_id: session_id.to_string(),
        }
    }

    /// Record a compaction step. Appends one JSON line to the session trace file.
    pub fn record(&self, entry: &CompactionTraceEntry) -> Result<(), String> {
        std::fs::create_dir_all(&self.trace_dir)
            .map_err(|e| format!("create trace dir {:?}: {}", self.trace_dir, e))?;

        let path = self.trace_dir.join(format!("{}.jsonl", self.session_id));
        let file = OpenOptions::new()
            .create(true)
            .append(true)
            .open(&path)
            .map_err(|e| format!("open trace file {:?}: {}", path, e))?;

        let line =
            serde_json::to_string(entry).map_err(|e| format!("serialize trace entry: {}", e))?;

        let mut writer = std::io::BufWriter::new(file);
        writeln!(writer, "{}", line).map_err(|e| format!("write trace line: {}", e))?;
        writer
            .flush()
            .map_err(|e| format!("flush trace file: {}", e))?;

        Ok(())
    }
}

// ---------------------------------------------------------------------------
// Policy loading
// ---------------------------------------------------------------------------

/// Load compaction policy from `{data_dir}/cozmio.json`.
///
/// If the file does not exist or the `compaction` key is missing, returns
/// the default policy. Malformed JSON in the compaction field also falls back
/// to defaults.
pub fn load_compaction_policy(data_dir: &Path) -> CompactionPolicy {
    let config_path = data_dir.join("cozmio.json");
    let content = match std::fs::read_to_string(&config_path) {
        Ok(c) => c,
        Err(_) => return CompactionPolicy::default(),
    };

    let root: serde_json::Value = match serde_json::from_str(&content) {
        Ok(v) => v,
        Err(_) => return CompactionPolicy::default(),
    };

    let compaction_value = match root.get("compaction") {
        Some(v) => v,
        None => return CompactionPolicy::default(),
    };

    serde_json::from_value(compaction_value.clone()).unwrap_or_default()
}

// ---------------------------------------------------------------------------
// Timestamp helper
// ---------------------------------------------------------------------------

#[allow(dead_code)]
fn now_ms() -> i64 {
    SystemTime::now()
        .duration_since(UNIX_EPOCH)
        .unwrap_or_default()
        .as_millis() as i64
}

// ---------------------------------------------------------------------------
// Tests
// ---------------------------------------------------------------------------

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn test_default_policy() {
        let p = CompactionPolicy::default();

        // Microcompact
        assert_eq!(p.microcompact.max_tool_result_chars, 5000);
        assert_eq!(p.microcompact.preserve_recent_count, 3);
        assert!(p.microcompact.replacement_template.contains("{index}"));
        assert!(p
            .microcompact
            .replacement_template
            .contains("{original_chars}"));

        // Autocompact
        assert!((p.autocompact.trigger_threshold - 0.8).abs() < f64::EPSILON);
        assert!((p.autocompact.target_ratio - 0.5).abs() < f64::EPSILON);
        assert!(p.autocompact.preserve_system_prompt);
        assert_eq!(p.autocompact.preserve_recent_n_messages, 10);
        assert!(p.autocompact.preserve_tool_use_result_pairs);
        assert_eq!(p.autocompact.max_compaction_rounds, 3);

        // Snip
        assert!(p.snip.enabled);
        assert_eq!(p.snip.max_messages, 100);
        assert_eq!(p.snip.preserve_recent_count, 20);

        // Context collapse
        assert!(p.context_collapse.enabled);
        assert!((p.context_collapse.trigger_threshold - 0.9).abs() < f64::EPSILON);
        assert!((p.context_collapse.target_ratio - 0.6).abs() < f64::EPSILON);
    }

    #[test]
    fn test_compaction_trace_write() {
        let tmp = tempfile::tempdir().expect("tempdir");
        let tracer = CompactionTracer::new(tmp.path(), "test-session-1");

        let entry = CompactionTraceEntry {
            session_id: "test-session-1".to_string(),
            step: "snip".to_string(),
            before_tokens: 8000,
            after_tokens: 4000,
            before_messages: 50,
            after_messages: 20,
            timestamp_ms: now_ms(),
        };

        tracer.record(&entry).expect("record should succeed");

        let trace_path = tmp
            .path()
            .join("traces")
            .join("compaction")
            .join("test-session-1.jsonl");
        assert!(trace_path.exists(), "trace file should exist");

        let content = std::fs::read_to_string(&trace_path).expect("read trace");
        let parsed: serde_json::Value = serde_json::from_str(content.trim()).expect("parse JSON");
        assert_eq!(parsed["step"], "snip");
        assert_eq!(parsed["before_tokens"], 8000);
        assert_eq!(parsed["after_tokens"], 4000);
        assert_eq!(parsed["before_messages"], 50);
        assert_eq!(parsed["after_messages"], 20);
    }

    #[test]
    fn test_compaction_trace_multiple_entries() {
        let tmp = tempfile::tempdir().expect("tempdir");
        let tracer = CompactionTracer::new(tmp.path(), "multi-session");

        let entries = vec![
            CompactionTraceEntry {
                session_id: "multi-session".to_string(),
                step: "microcompact".to_string(),
                before_tokens: 10000,
                after_tokens: 7000,
                before_messages: 30,
                after_messages: 30,
                timestamp_ms: 1000,
            },
            CompactionTraceEntry {
                session_id: "multi-session".to_string(),
                step: "autocompact".to_string(),
                before_tokens: 7000,
                after_tokens: 3500,
                before_messages: 30,
                after_messages: 15,
                timestamp_ms: 2000,
            },
        ];

        for entry in &entries {
            tracer.record(entry).expect("record should succeed");
        }

        let trace_path = tmp
            .path()
            .join("traces")
            .join("compaction")
            .join("multi-session.jsonl");
        let content = std::fs::read_to_string(&trace_path).expect("read trace");
        let lines: Vec<&str> = content.lines().collect();
        assert_eq!(lines.len(), 2, "should have two trace lines");

        let v0: serde_json::Value = serde_json::from_str(lines[0]).expect("parse line 0");
        assert_eq!(v0["step"], "microcompact");
        let v1: serde_json::Value = serde_json::from_str(lines[1]).expect("parse line 1");
        assert_eq!(v1["step"], "autocompact");
    }

    #[test]
    fn test_load_policy_fallback_no_file() {
        let tmp = tempfile::tempdir().expect("tempdir");
        let policy = load_compaction_policy(tmp.path());
        // Should return defaults when cozmio.json does not exist
        assert_eq!(policy.microcompact.max_tool_result_chars, 5000);
        assert_eq!(policy.snip.max_messages, 100);
    }

    #[test]
    fn test_load_policy_fallback_malformed_json() {
        let tmp = tempfile::tempdir().expect("tempdir");
        let config_path = tmp.path().join("cozmio.json");
        std::fs::write(&config_path, "not valid json{{{").expect("write");
        let policy = load_compaction_policy(tmp.path());
        assert_eq!(policy.autocompact.max_compaction_rounds, 3);
    }

    #[test]
    fn test_load_policy_fallback_missing_compaction_key() {
        let tmp = tempfile::tempdir().expect("tempdir");
        let config_path = tmp.path().join("cozmio.json");
        std::fs::write(&config_path, r#"{"other_setting": true}"#).expect("write");
        let policy = load_compaction_policy(tmp.path());
        assert_eq!(policy.context_collapse.trigger_threshold, 0.9);
    }

    #[test]
    fn test_load_policy_from_valid_config() {
        let tmp = tempfile::tempdir().expect("tempdir");
        let config_path = tmp.path().join("cozmio.json");
        std::fs::write(
            &config_path,
            r#"{
                "compaction": {
                    "microcompact": {
                        "max_tool_result_chars": 2000,
                        "preserve_recent_count": 5,
                        "replacement_template": "[cut idx={index}]"
                    },
                    "snip": {
                        "enabled": false,
                        "max_messages": 50,
                        "preserve_recent_count": 10
                    }
                }
            }"#,
        )
        .expect("write");

        let policy = load_compaction_policy(tmp.path());
        assert_eq!(policy.microcompact.max_tool_result_chars, 2000);
        assert_eq!(policy.microcompact.preserve_recent_count, 5);
        assert_eq!(
            policy.microcompact.replacement_template,
            "[cut idx={index}]"
        );
        assert!(!policy.snip.enabled);
        assert_eq!(policy.snip.max_messages, 50);
        // Unspecified sub-policies should use defaults
        assert!((policy.autocompact.trigger_threshold - 0.8).abs() < f64::EPSILON);
    }

    #[test]
    fn test_load_policy_partial_compaction_key() {
        let tmp = tempfile::tempdir().expect("tempdir");
        let config_path = tmp.path().join("cozmio.json");
        // Only override one sub-policy field; the rest should be defaults
        std::fs::write(
            &config_path,
            r#"{"compaction": {"autocompact": {"max_compaction_rounds": 5}}}"#,
        )
        .expect("write");

        let policy = load_compaction_policy(tmp.path());
        assert_eq!(policy.autocompact.max_compaction_rounds, 5);
        // Other autocompact fields should be default
        assert!((policy.autocompact.trigger_threshold - 0.8).abs() < f64::EPSILON);
        // Other sub-policies should be default
        assert_eq!(policy.microcompact.max_tool_result_chars, 5000);
    }

    #[test]
    fn test_compaction_trace_entry_serializes_step_variants() {
        let steps = vec!["snip", "microcompact", "context_collapse", "autocompact"];
        for step in &steps {
            let entry = CompactionTraceEntry {
                session_id: "s1".to_string(),
                step: step.to_string(),
                before_tokens: 100,
                after_tokens: 50,
                before_messages: 10,
                after_messages: 5,
                timestamp_ms: 0,
            };
            let json = serde_json::to_string(&entry).expect("serialize");
            let parsed: serde_json::Value = serde_json::from_str(&json).expect("parse");
            assert_eq!(parsed["step"], *step);
        }
    }
}
