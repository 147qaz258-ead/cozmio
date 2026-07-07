//! Unified model run trace — cross-module index ledger.
//!
//! Each model run (recall_agent, memory_curator, subagent, etc.) writes
//! mechanical events to a shared daily JSONL file:
//! `<data_dir>/output/logs/trace/model_runs/YYYY-MM-DD.jsonl`.
//!
//! This is the **index ledger** — it records provider, tokens, finish_reason,
//! step, tool calls, and status for every model invocation across all agents.
//! Detailed per-agent traces remain in their own directories
//! (`memory/recall/traces/`, `memory_curator/`).
//!
//! All fields are mechanical facts. Forbidden semantic fields are enforced
//! by `verification/scan_model_run_trace.ps1`.
//!
//! Anchors:
//! - `docs/superpowers/plans/2026-06-01-stage1-07-unified-model-run-trace-plan.md`

use std::fs::{File, OpenOptions};
use std::io::{self, Write};
use std::path::{Path, PathBuf};

// ---------- Allowed enum values (enforced at compile time + scan script) ----------

/// Allowed `area` values. Each represents a subsystem that calls models.
const ALLOWED_AREAS: &[&str] = &[
    "recall_agent",
    "memory_curator",
    "memory_runtime.sleep_loop",
    "memory_runtime.dream_loop",
    "subagent",
    "context_compactor",
    "daily_dream",
    "self_iteration",
];

/// Allowed `event` values.
const ALLOWED_EVENTS: &[&str] = &[
    "run_start",
    "model_step_end",
    "tool_call",
    "tool_result",
    "final_answer",
    "error",
    "run_end",
];

/// Allowed `status` values — mechanical terminal states only.
const ALLOWED_STATUSES: &[&str] = &[
    "running",
    "tool_calls_requested",
    "complete",
    "length_limit",
    "empty_completion",
    "provider_error",
    "tool_error",
    "max_steps",
    "aborted",
];

/// Allowed `error_layer` values.
const ALLOWED_ERROR_LAYERS: &[&str] = &[
    "http", "provider", "reactor", "tauri", "frontend", "model", "tool", "none",
];

// ---------- Paths ----------

/// Canonical paths for the model run trace subsystem.
/// Now backed by OutputSubPaths (output/logs/trace/).
pub type ModelRunTracePaths = crate::paths::OutputSubPaths;

/// Additional methods for ModelRunTracePaths beyond what OutputSubPaths provides.
impl ModelRunTracePaths {
    /// Path to model_runs/<date>.jsonl
    pub fn date_path(&self, date: &str) -> PathBuf {
        self.trace_model_runs_dir.join(format!("{date}.jsonl"))
    }

    /// Path to model_runs/today.jsonl
    pub fn today_path(&self) -> PathBuf {
        let today = chrono::Utc::now().format("%Y-%m-%d").to_string();
        self.date_path(&today)
    }
}

// ---------- Events ----------

/// A single event in the model run trace. Serialized as one JSONL line.
///
/// Every field is a mechanical fact — no semantic interpretation.
#[derive(Debug, Clone, serde::Serialize, serde::Deserialize)]
#[serde(default)]
pub struct ModelRunEvent {
    /// Schema version for forward compatibility.
    pub schema_version: u32,
    /// Timestamp (epoch millis).
    pub ts_ms: i64,
    /// Subsystem area (e.g. "recall_agent", "memory_curator").
    pub area: String,
    /// Unique run identifier (ULID or similar).
    pub run_id: String,
    /// Session ID (for recall_agent) or empty string.
    #[serde(skip_serializing_if = "String::is_empty")]
    pub session_id: String,
    /// Step index within this run (0-based).
    pub step: u32,
    /// Event type (e.g. "run_start", "model_step_end").
    pub event: String,
    /// Provider type (e.g. "ollama", "openai_compatible").
    #[serde(skip_serializing_if = "String::is_empty")]
    pub provider: String,
    /// Model name (e.g. "qwen3-vl:4b").
    #[serde(skip_serializing_if = "String::is_empty")]
    pub model: String,
    /// Provider finish_reason (e.g. "stop", "length", "tool_calls").
    #[serde(skip_serializing_if = "String::is_empty")]
    pub finish_reason: String,
    /// Prompt tokens consumed.
    #[serde(skip_serializing_if = "Option::is_none")]
    pub prompt_tokens: Option<u64>,
    /// Completion tokens produced.
    #[serde(skip_serializing_if = "Option::is_none")]
    pub completion_tokens: Option<u64>,
    /// Content character count.
    #[serde(skip_serializing_if = "Option::is_none")]
    pub content_chars: Option<u64>,
    /// Thinking character count.
    #[serde(skip_serializing_if = "Option::is_none")]
    pub thinking_chars: Option<u64>,
    /// Number of tool calls in this step.
    #[serde(skip_serializing_if = "Option::is_none")]
    pub tool_call_count: Option<u32>,
    /// Tool names called in this step.
    #[serde(skip_serializing_if = "Vec::is_empty")]
    pub tool_names: Vec<String>,
    /// Tool result size in bytes.
    #[serde(skip_serializing_if = "Option::is_none")]
    pub tool_result_bytes: Option<u64>,
    /// Number of tool calls that returned errors in this step.
    #[serde(skip_serializing_if = "Option::is_none")]
    pub tool_error_count: Option<u32>,
    /// Number of times the same tool name was called in this step.
    #[serde(skip_serializing_if = "Option::is_none")]
    pub repeated_tool_name_count: Option<u32>,
    /// Number of times the same tool was called and failed in this step.
    #[serde(skip_serializing_if = "Option::is_none")]
    pub repeated_tool_error_count: Option<u32>,
    /// Mechanical terminal status (e.g. "complete", "empty_completion").
    #[serde(skip_serializing_if = "String::is_empty")]
    pub status: String,
    /// Error layer (e.g. "model", "provider", "tool").
    #[serde(skip_serializing_if = "String::is_empty")]
    pub error_layer: String,
    /// Error message (verbatim upstream).
    #[serde(skip_serializing_if = "String::is_empty")]
    pub error_message: String,
    /// Path to the detailed per-agent trace file.
    #[serde(skip_serializing_if = "String::is_empty")]
    pub detail_trace_path: String,
}

impl Default for ModelRunEvent {
    fn default() -> Self {
        Self {
            schema_version: 1,
            ts_ms: 0,
            area: String::new(),
            run_id: String::new(),
            session_id: String::new(),
            step: 0,
            event: String::new(),
            provider: String::new(),
            model: String::new(),
            finish_reason: String::new(),
            prompt_tokens: None,
            completion_tokens: None,
            content_chars: None,
            thinking_chars: None,
            tool_call_count: None,
            tool_names: Vec::new(),
            tool_result_bytes: None,
            tool_error_count: None,
            repeated_tool_name_count: None,
            repeated_tool_error_count: None,
            status: String::new(),
            error_layer: String::new(),
            error_message: String::new(),
            detail_trace_path: String::new(),
        }
    }
}

impl ModelRunEvent {
    /// Create a builder for a run_start event.
    pub fn run_start(
        ts_ms: i64,
        area: &str,
        run_id: &str,
        session_id: &str,
        detail_trace_path: &str,
    ) -> Self {
        Self {
            schema_version: 1,
            ts_ms,
            area: area.to_string(),
            run_id: run_id.to_string(),
            session_id: session_id.to_string(),
            step: 0,
            event: "run_start".to_string(),
            provider: String::new(),
            model: String::new(),
            finish_reason: String::new(),
            prompt_tokens: None,
            completion_tokens: None,
            content_chars: None,
            thinking_chars: None,
            tool_call_count: None,
            tool_names: Vec::new(),
            tool_result_bytes: None,
            tool_error_count: None,
            repeated_tool_name_count: None,
            repeated_tool_error_count: None,
            status: "running".to_string(),
            error_layer: String::new(),
            error_message: String::new(),
            detail_trace_path: detail_trace_path.to_string(),
        }
    }

    /// Create a builder for a model_step_end event.
    pub fn model_step_end(
        ts_ms: i64,
        area: &str,
        run_id: &str,
        session_id: &str,
        step: u32,
        provider: &str,
        model: &str,
        finish_reason: &str,
        prompt_tokens: u64,
        completion_tokens: u64,
        content_chars: u64,
        thinking_chars: u64,
    ) -> Self {
        let status = if finish_reason == "length" {
            "length_limit"
        } else if completion_tokens == 0 && content_chars == 0 {
            "empty_completion"
        } else if !finish_reason.is_empty() {
            "complete"
        } else {
            "running"
        };
        Self {
            schema_version: 1,
            ts_ms,
            area: area.to_string(),
            run_id: run_id.to_string(),
            session_id: session_id.to_string(),
            step,
            event: "model_step_end".to_string(),
            provider: provider.to_string(),
            model: model.to_string(),
            finish_reason: finish_reason.to_string(),
            prompt_tokens: Some(prompt_tokens),
            completion_tokens: Some(completion_tokens),
            content_chars: Some(content_chars),
            thinking_chars: Some(thinking_chars),
            tool_call_count: None,
            tool_names: Vec::new(),
            tool_result_bytes: None,
            tool_error_count: None,
            repeated_tool_name_count: None,
            repeated_tool_error_count: None,
            status: status.to_string(),
            error_layer: "none".to_string(),
            error_message: String::new(),
            detail_trace_path: String::new(),
        }
    }

    /// Create a tool_call event.
    pub fn tool_call(
        ts_ms: i64,
        area: &str,
        run_id: &str,
        session_id: &str,
        step: u32,
        tool_name: &str,
    ) -> Self {
        Self {
            schema_version: 1,
            ts_ms,
            area: area.to_string(),
            run_id: run_id.to_string(),
            session_id: session_id.to_string(),
            step,
            event: "tool_call".to_string(),
            provider: String::new(),
            model: String::new(),
            finish_reason: String::new(),
            prompt_tokens: None,
            completion_tokens: None,
            content_chars: None,
            thinking_chars: None,
            tool_call_count: Some(1),
            tool_names: vec![tool_name.to_string()],
            tool_result_bytes: None,
            tool_error_count: None,
            repeated_tool_name_count: None,
            repeated_tool_error_count: None,
            status: "tool_calls_requested".to_string(),
            error_layer: String::new(),
            error_message: String::new(),
            detail_trace_path: String::new(),
        }
    }

    /// Create a tool_result event.
    pub fn tool_result(
        ts_ms: i64,
        area: &str,
        run_id: &str,
        session_id: &str,
        step: u32,
        tool_name: &str,
        ok: bool,
        result_bytes: u64,
    ) -> Self {
        let (status, error_layer, error_message) = if ok {
            (
                "tool_calls_requested".to_string(),
                String::new(),
                String::new(),
            )
        } else {
            (
                "tool_error".to_string(),
                "tool".to_string(),
                format!("{} failed", tool_name),
            )
        };
        Self {
            schema_version: 1,
            ts_ms,
            area: area.to_string(),
            run_id: run_id.to_string(),
            session_id: session_id.to_string(),
            step,
            event: "tool_result".to_string(),
            provider: String::new(),
            model: String::new(),
            finish_reason: String::new(),
            prompt_tokens: None,
            completion_tokens: None,
            content_chars: None,
            thinking_chars: None,
            tool_call_count: None,
            tool_names: vec![tool_name.to_string()],
            tool_result_bytes: Some(result_bytes),
            tool_error_count: None,
            repeated_tool_name_count: None,
            repeated_tool_error_count: None,
            status,
            error_layer,
            error_message,
            detail_trace_path: String::new(),
        }
    }

    /// Create a final_answer event.
    pub fn final_answer(
        ts_ms: i64,
        area: &str,
        run_id: &str,
        session_id: &str,
        step: u32,
        content_chars: u64,
    ) -> Self {
        Self {
            schema_version: 1,
            ts_ms,
            area: area.to_string(),
            run_id: run_id.to_string(),
            session_id: session_id.to_string(),
            step,
            event: "final_answer".to_string(),
            provider: String::new(),
            model: String::new(),
            finish_reason: String::new(),
            prompt_tokens: None,
            completion_tokens: None,
            content_chars: Some(content_chars),
            thinking_chars: None,
            tool_call_count: None,
            tool_names: Vec::new(),
            tool_result_bytes: None,
            tool_error_count: None,
            repeated_tool_name_count: None,
            repeated_tool_error_count: None,
            status: "complete".to_string(),
            error_layer: String::new(),
            error_message: String::new(),
            detail_trace_path: String::new(),
        }
    }

    /// Create an error event.
    pub fn error(
        ts_ms: i64,
        area: &str,
        run_id: &str,
        session_id: &str,
        step: u32,
        status: &str,
        error_layer: &str,
        error_message: &str,
    ) -> Self {
        Self {
            schema_version: 1,
            ts_ms,
            area: area.to_string(),
            run_id: run_id.to_string(),
            session_id: session_id.to_string(),
            step,
            event: "error".to_string(),
            provider: String::new(),
            model: String::new(),
            finish_reason: String::new(),
            prompt_tokens: None,
            completion_tokens: None,
            content_chars: None,
            thinking_chars: None,
            tool_call_count: None,
            tool_names: Vec::new(),
            tool_result_bytes: None,
            tool_error_count: None,
            repeated_tool_name_count: None,
            repeated_tool_error_count: None,
            status: status.to_string(),
            error_layer: error_layer.to_string(),
            error_message: error_message.to_string(),
            detail_trace_path: String::new(),
        }
    }

    /// Create a run_end event.
    pub fn run_end(
        ts_ms: i64,
        area: &str,
        run_id: &str,
        session_id: &str,
        step: u32,
        status: &str,
    ) -> Self {
        Self {
            schema_version: 1,
            ts_ms,
            area: area.to_string(),
            run_id: run_id.to_string(),
            session_id: session_id.to_string(),
            step,
            event: "run_end".to_string(),
            provider: String::new(),
            model: String::new(),
            finish_reason: String::new(),
            prompt_tokens: None,
            completion_tokens: None,
            content_chars: None,
            thinking_chars: None,
            tool_call_count: None,
            tool_names: Vec::new(),
            tool_result_bytes: None,
            tool_error_count: None,
            repeated_tool_name_count: None,
            repeated_tool_error_count: None,
            status: status.to_string(),
            error_layer: String::new(),
            error_message: String::new(),
            detail_trace_path: String::new(),
        }
    }

    /// Validate that all enum values are within allowed sets.
    /// Returns Ok(()) or Err(description).
    pub fn validate(&self) -> Result<(), String> {
        if !ALLOWED_AREAS.contains(&self.area.as_str()) {
            return Err(format!("invalid area: {}", self.area));
        }
        if !ALLOWED_EVENTS.contains(&self.event.as_str()) {
            return Err(format!("invalid event: {}", self.event));
        }
        if !self.status.is_empty() && !ALLOWED_STATUSES.contains(&self.status.as_str()) {
            return Err(format!("invalid status: {}", self.status));
        }
        if !self.error_layer.is_empty()
            && !ALLOWED_ERROR_LAYERS.contains(&self.error_layer.as_str())
        {
            return Err(format!("invalid error_layer: {}", self.error_layer));
        }
        Ok(())
    }
}

// ---------- Writer ----------

/// Append-only JSONL writer for the model run trace.
///
/// Each line is a single `ModelRunEvent` serialized as JSON.
/// Every write is followed by `sync_data()` for durability.
pub struct ModelRunTraceWriter {
    path: PathBuf,
    file: File,
}

impl ModelRunTraceWriter {
    /// Open (or create) today's model run trace file.
    ///
    /// Creates parent directories if needed. Opens in append mode.
    pub fn open_today(paths: &ModelRunTracePaths) -> io::Result<Self> {
        paths.ensure_dirs()?;
        let path = paths.today_path();
        Self::open(path)
    }

    /// Open a specific path. Creates parent directories if needed.
    pub fn open(path: PathBuf) -> io::Result<Self> {
        if let Some(parent) = path.parent() {
            std::fs::create_dir_all(parent)?;
        }
        let file = OpenOptions::new().create(true).append(true).open(&path)?;
        Ok(Self { path, file })
    }

    /// Append a single event. Writes JSON + newline + fsync.
    pub fn append(&mut self, event: &ModelRunEvent) -> io::Result<()> {
        let json = serde_json::to_string(event)
            .map_err(|e| io::Error::new(io::ErrorKind::InvalidData, e))?;
        writeln!(self.file, "{}", json)?;
        self.file.sync_data()?;
        Ok(())
    }

    /// Current timestamp in epoch milliseconds.
    pub fn now_ms() -> i64 {
        chrono::Utc::now().timestamp_millis()
    }

    /// The path this writer is writing to.
    pub fn path(&self) -> &Path {
        &self.path
    }
}

// ---------- Read API ----------

/// Read events from a model run trace file.
///
/// Returns events parsed from the file, starting at `from_line` (0-indexed),
/// up to `limit` lines. Returns `(events, next_line, truncated)`.
pub fn read_model_run_trace(
    path: &Path,
    from_line: usize,
    limit: usize,
) -> io::Result<(Vec<ModelRunEvent>, usize, bool)> {
    let content = std::fs::read_to_string(path)?;
    let all_lines: Vec<&str> = content.lines().collect();
    let total = all_lines.len();

    if from_line >= total {
        return Ok((Vec::new(), from_line, false));
    }

    let end = (from_line + limit).min(total);
    let truncated = end < total;
    let mut events = Vec::with_capacity(end - from_line);

    for line in &all_lines[from_line..end] {
        if let Ok(event) = serde_json::from_str::<ModelRunEvent>(line) {
            events.push(event);
        }
    }

    Ok((events, end, truncated))
}

/// Count events in a model run trace file.
pub fn count_events(path: &Path) -> io::Result<usize> {
    let content = std::fs::read_to_string(path)?;
    Ok(content.lines().count())
}

/// Find the last event with a specific status in the trace file.
pub fn last_event_with_status(path: &Path, status: &str) -> io::Result<Option<ModelRunEvent>> {
    let content = std::fs::read_to_string(path)?;
    let mut last_match = None;
    for line in content.lines() {
        if let Ok(event) = serde_json::from_str::<ModelRunEvent>(line) {
            if event.status == status {
                last_match = Some(event);
            }
        }
    }
    Ok(last_match)
}

/// Find the last terminal `run_end` event in the trace file.
pub fn last_run_end_event(path: &Path) -> io::Result<Option<ModelRunEvent>> {
    let content = std::fs::read_to_string(path)?;
    let mut last_match = None;
    for line in content.lines() {
        if let Ok(event) = serde_json::from_str::<ModelRunEvent>(line) {
            if event.event == "run_end" {
                last_match = Some(event);
            }
        }
    }
    Ok(last_match)
}

// ---------- Tests ----------

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn paths_from_data_dir_correct() {
        let base = PathBuf::from("/tmp/test-cozmio");
        let p = ModelRunTracePaths::from_app_paths(&crate::paths::AppPaths::new(&base));
        assert_eq!(p.trace_dir, base.join("output").join("logs").join("trace"));
        assert_eq!(p.trace_model_runs_dir, base.join("output").join("logs").join("trace").join("model_runs"));
    }

    #[test]
    fn date_path_format() {
        let base = PathBuf::from("/tmp/test-cozmio");
        let p = ModelRunTracePaths::from_app_paths(&crate::paths::AppPaths::new(&base));
        let path = p.date_path("2026-06-01");
        assert!(
            path.to_string_lossy().contains("2026-06-01.jsonl"),
            "date_path should produce YYYY-MM-DD.jsonl"
        );
    }

    #[test]
    fn today_path_uses_utc_date() {
        let base = PathBuf::from("/tmp/test-cozmio");
        let p = ModelRunTracePaths::from_app_paths(&crate::paths::AppPaths::new(&base));
        let today = chrono::Utc::now().format("%Y-%m-%d").to_string();
        let path = p.today_path();
        assert!(
            path.to_string_lossy().contains(&today),
            "today_path should contain today's UTC date"
        );
    }

    #[test]
    fn ensure_dirs_creates_model_runs_dir() {
        let tmp = tempfile::tempdir().unwrap();
        let p = ModelRunTracePaths::from_app_paths(&crate::paths::AppPaths::new(tmp.path()));
        p.ensure_dirs().unwrap();
        assert!(p.trace_model_runs_dir.exists());
    }

    #[test]
    fn writer_append_creates_file() {
        let tmp = tempfile::tempdir().unwrap();
        let p = ModelRunTracePaths::from_app_paths(&crate::paths::AppPaths::new(tmp.path()));
        p.ensure_dirs().unwrap();
        let path = p.today_path();
        let mut writer = ModelRunTraceWriter::open(path.clone()).unwrap();

        let event = ModelRunEvent::run_start(
            ModelRunTraceWriter::now_ms(),
            "recall_agent",
            "run_01",
            "sess_01",
            "/tmp/trace.jsonl",
        );
        writer.append(&event).unwrap();
        assert!(path.exists());

        let content = std::fs::read_to_string(&path).unwrap();
        let lines: Vec<&str> = content.lines().collect();
        assert_eq!(lines.len(), 1);

        let parsed: serde_json::Value = serde_json::from_str(lines[0]).unwrap();
        assert_eq!(parsed["event"], "run_start");
        assert_eq!(parsed["area"], "recall_agent");
        assert_eq!(parsed["schema_version"], 1);
    }

    #[test]
    fn writer_append_multiple_events() {
        let tmp = tempfile::tempdir().unwrap();
        let p = ModelRunTracePaths::from_app_paths(&crate::paths::AppPaths::new(tmp.path()));
        p.ensure_dirs().unwrap();
        let path = p.today_path();
        let mut writer = ModelRunTraceWriter::open(path.clone()).unwrap();

        writer
            .append(&ModelRunEvent::run_start(
                ModelRunTraceWriter::now_ms(),
                "recall_agent",
                "run_01",
                "sess_01",
                "",
            ))
            .unwrap();
        writer
            .append(&ModelRunEvent::model_step_end(
                ModelRunTraceWriter::now_ms(),
                "recall_agent",
                "run_01",
                "sess_01",
                0,
                "ollama",
                "qwen3-vl:4b",
                "stop",
                100,
                50,
                200,
                100,
            ))
            .unwrap();
        writer
            .append(&ModelRunEvent::run_end(
                ModelRunTraceWriter::now_ms(),
                "recall_agent",
                "run_01",
                "sess_01",
                1,
                "complete",
            ))
            .unwrap();

        let content = std::fs::read_to_string(&path).unwrap();
        let lines: Vec<&str> = content.lines().collect();
        assert_eq!(lines.len(), 3);

        // Each line must be valid JSON.
        for line in &lines {
            let _: serde_json::Value = serde_json::from_str(line).unwrap();
        }
    }

    #[test]
    fn read_model_run_trace_basic() {
        let tmp = tempfile::tempdir().unwrap();
        let p = ModelRunTracePaths::from_app_paths(&crate::paths::AppPaths::new(tmp.path()));
        p.ensure_dirs().unwrap();
        let path = p.today_path();
        let mut writer = ModelRunTraceWriter::open(path.clone()).unwrap();

        for i in 0..5 {
            writer
                .append(&ModelRunEvent::run_end(
                    ModelRunTraceWriter::now_ms(),
                    "recall_agent",
                    "run_01",
                    "sess_01",
                    i,
                    "complete",
                ))
                .unwrap();
        }

        let (events, next, truncated) = read_model_run_trace(&path, 0, 10).unwrap();
        assert_eq!(events.len(), 5);
        assert_eq!(next, 5);
        assert!(!truncated);

        let (events2, next2, truncated2) = read_model_run_trace(&path, 0, 3).unwrap();
        assert_eq!(events2.len(), 3);
        assert_eq!(next2, 3);
        assert!(truncated2);
    }

    #[test]
    fn count_events_works() {
        let tmp = tempfile::tempdir().unwrap();
        let p = ModelRunTracePaths::from_app_paths(&crate::paths::AppPaths::new(tmp.path()));
        p.ensure_dirs().unwrap();
        let path = p.today_path();
        let mut writer = ModelRunTraceWriter::open(path.clone()).unwrap();

        assert_eq!(count_events(&path).unwrap(), 0);

        writer
            .append(&ModelRunEvent::run_start(
                ModelRunTraceWriter::now_ms(),
                "recall_agent",
                "run_01",
                "sess_01",
                "",
            ))
            .unwrap();
        assert_eq!(count_events(&path).unwrap(), 1);
    }

    #[test]
    fn validate_accepts_valid_event() {
        let event = ModelRunEvent::run_start(
            ModelRunTraceWriter::now_ms(),
            "recall_agent",
            "run_01",
            "sess_01",
            "",
        );
        assert!(event.validate().is_ok());
    }

    #[test]
    fn validate_rejects_invalid_area() {
        let mut event = ModelRunEvent::run_start(
            ModelRunTraceWriter::now_ms(),
            "recall_agent",
            "run_01",
            "sess_01",
            "",
        );
        event.area = "invalid_area".to_string();
        assert!(event.validate().is_err());
    }

    #[test]
    fn validate_rejects_invalid_status() {
        let mut event = ModelRunEvent::run_end(
            ModelRunTraceWriter::now_ms(),
            "recall_agent",
            "run_01",
            "sess_01",
            0,
            "complete",
        );
        event.status = "invalid_status".to_string();
        assert!(event.validate().is_err());
    }

    #[test]
    fn validate_rejects_invalid_error_layer() {
        let event = ModelRunEvent::error(
            ModelRunTraceWriter::now_ms(),
            "recall_agent",
            "run_01",
            "sess_01",
            0,
            "provider_error",
            "invalid_layer",
            "something failed",
        );
        assert!(event.validate().is_err());
    }

    #[test]
    fn model_step_end_status_derivation() {
        // length → length_limit
        let e = ModelRunEvent::model_step_end(
            0,
            "recall_agent",
            "r",
            "s",
            0,
            "ollama",
            "m",
            "length",
            100,
            50,
            200,
            100,
        );
        assert_eq!(e.status, "length_limit");

        // empty completion (0 tokens + 0 chars)
        let e = ModelRunEvent::model_step_end(
            0,
            "recall_agent",
            "r",
            "s",
            0,
            "ollama",
            "m",
            "stop",
            100,
            0,
            0,
            0,
        );
        assert_eq!(e.status, "empty_completion");

        // normal stop
        let e = ModelRunEvent::model_step_end(
            0,
            "recall_agent",
            "r",
            "s",
            0,
            "ollama",
            "m",
            "stop",
            100,
            50,
            200,
            100,
        );
        assert_eq!(e.status, "complete");
    }

    #[test]
    fn no_forbidden_fields_in_serialized_json() {
        let event = ModelRunEvent::run_start(
            ModelRunTraceWriter::now_ms(),
            "recall_agent",
            "run_01",
            "sess_01",
            "",
        );
        let json = serde_json::to_string(&event).unwrap();
        for forbidden in [
            "is_oscillating",
            "just_arrived",
            "last_switch_direction",
            "stuck",
            "task_stage",
            "user_intent",
            "workspace_hint",
            "urgency",
            "importance",
            "is_focused",
            "auto_remember_model_output",
        ] {
            assert!(
                !json.contains(forbidden),
                "JSON must not contain '{}'",
                forbidden
            );
        }
    }

    #[test]
    fn detail_trace_path_in_run_start() {
        let event = ModelRunEvent::run_start(
            ModelRunTraceWriter::now_ms(),
            "recall_agent",
            "run_01",
            "sess_01",
            "C:\\Users\\test\\traces\\recall_agent\\2026-06-01\\sess_01.jsonl",
        );
        assert!(!event.detail_trace_path.is_empty());
        let json = serde_json::to_string(&event).unwrap();
        assert!(json.contains("detail_trace_path"));
    }

    #[test]
    fn last_event_with_status_works() {
        let tmp = tempfile::tempdir().unwrap();
        let p = ModelRunTracePaths::from_app_paths(&crate::paths::AppPaths::new(tmp.path()));
        p.ensure_dirs().unwrap();
        let path = p.today_path();
        let mut writer = ModelRunTraceWriter::open(path.clone()).unwrap();

        writer
            .append(&ModelRunEvent::run_start(
                ModelRunTraceWriter::now_ms(),
                "recall_agent",
                "run_01",
                "sess_01",
                "",
            ))
            .unwrap();
        writer
            .append(&ModelRunEvent::model_step_end(
                ModelRunTraceWriter::now_ms(),
                "recall_agent",
                "run_01",
                "sess_01",
                0,
                "ollama",
                "qwen3-vl:4b",
                "stop",
                100,
                50,
                200,
                100,
            ))
            .unwrap();
        writer
            .append(&ModelRunEvent::run_end(
                ModelRunTraceWriter::now_ms(),
                "recall_agent",
                "run_01",
                "sess_01",
                1,
                "complete",
            ))
            .unwrap();

        let last = last_event_with_status(&path, "complete").unwrap();
        assert!(last.is_some());
        assert_eq!(last.unwrap().event, "run_end");

        let none = last_event_with_status(&path, "aborted").unwrap();
        assert!(none.is_none());
    }

    #[test]
    fn last_run_end_event_prefers_latest_terminal_truth() {
        let tmp = tempfile::tempdir().unwrap();
        let p = ModelRunTracePaths::from_app_paths(&crate::paths::AppPaths::new(tmp.path()));
        p.ensure_dirs().unwrap();
        let path = p.today_path();
        let mut writer = ModelRunTraceWriter::open(path.clone()).unwrap();

        writer
            .append(&ModelRunEvent::run_start(
                ModelRunTraceWriter::now_ms(),
                "recall_agent",
                "run_01",
                "sess_01",
                "",
            ))
            .unwrap();
        writer
            .append(&ModelRunEvent::run_end(
                ModelRunTraceWriter::now_ms(),
                "recall_agent",
                "run_01",
                "sess_01",
                1,
                "complete",
            ))
            .unwrap();
        writer
            .append(&ModelRunEvent::run_end(
                ModelRunTraceWriter::now_ms(),
                "recall_agent",
                "run_01",
                "sess_01",
                2,
                "provider_error",
            ))
            .unwrap();

        let last = last_run_end_event(&path).unwrap();
        assert!(last.is_some());
        assert_eq!(last.unwrap().status, "provider_error");
    }
}
