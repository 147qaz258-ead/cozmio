//! Append-only JSONL trace writer for recall_agent sessions.
//!
//! Each session has its own .jsonl file. Events are written one per line and
//! fsync'd immediately. The writer never reads, never summarizes, never scores.

use serde::Serialize;
use std::fs::{File, OpenOptions};
use std::io::Write;
use std::path::PathBuf;
use std::time::{SystemTime, UNIX_EPOCH};

#[derive(Serialize)]
#[serde(tag = "event")]
pub enum TraceEvent<'a> {
    SessionStart {
        ts_ms: i64,
        session_id: &'a str,
        model: &'a str,
        provider: &'a str,
        cozmio_version: &'a str,
    },
    UserMessage {
        ts_ms: i64,
        text: &'a str,
    },
    ModelStreamEnd {
        ts_ms: i64,
        step: u32,
        full_response: &'a str,
        finish_reason: &'a str,
        prompt_tokens: u32,
        completion_tokens: u32,
    },
    ToolCall {
        ts_ms: i64,
        step: u32,
        tool_name: &'a str,
        arguments: &'a serde_json::Value,
    },
    ToolResult {
        ts_ms: i64,
        step: u32,
        tool_name: &'a str,
        ok: bool,
        result: &'a serde_json::Value,
        error: Option<&'a str>,
        duration_ms: u32,
        retry_count: u32,
    },
    AgentResponse {
        ts_ms: i64,
        text: &'a str,
        evidence_refs: &'a [String],
        no_evidence_warning: bool,
    },
    Abstain {
        ts_ms: i64,
        reason: &'a str,
    },
    UserFeedback {
        ts_ms: i64,
        feedback: &'a str,
    },
    SessionEnd {
        ts_ms: i64,
        end_reason: &'a str,
    },
    Error {
        ts_ms: i64,
        layer: &'a str,
        message: &'a str,
    },
    CompactBoundary {
        ts_ms: i64,
        reason: &'a str,
        chat_chars: usize,
        tool_chars: usize,
        total_chars: usize,
    },
    ContextBudgetSnapshot {
        ts_ms: i64,
        session_id: &'a str,
        turn_id: &'a str,
        total_chars: usize,
        estimated_tokens: usize,
        section_count: usize,
        budget_status: &'a str,
    },
    ToolResultPruned {
        ts_ms: i64,
        step: u32,
        tool_name: &'a str,
        original_chars: usize,
        trace_ref: Option<&'a str>,
        full_result_path: Option<&'a str>,
    },
    HandoffWritten {
        ts_ms: i64,
        session_id: &'a str,
        compact_id: &'a str,
        source_count: usize,
        summary_chars: usize,
        model_generated: bool,
    },
    HandoffLoaded {
        ts_ms: i64,
        session_id: &'a str,
        handoff_path: &'a str,
        summary_chars: usize,
    },
}

pub struct TraceWriter {
    file: File,
    pub path: PathBuf,
}

impl TraceWriter {
    pub fn open(path: PathBuf) -> std::io::Result<Self> {
        if let Some(parent) = path.parent() {
            std::fs::create_dir_all(parent)?;
        }
        let file = OpenOptions::new().create(true).append(true).open(&path)?;
        Ok(Self { file, path })
    }

    pub fn append(&mut self, event: &TraceEvent<'_>) -> std::io::Result<()> {
        let line = serde_json::to_string(event)
            .map_err(|e| std::io::Error::new(std::io::ErrorKind::Other, e))?;
        writeln!(self.file, "{}", line)?;
        self.file.sync_data()
    }

    pub fn now_ms() -> i64 {
        SystemTime::now()
            .duration_since(UNIX_EPOCH)
            .unwrap_or_default()
            .as_millis() as i64
    }
}

// ---- Read-only API (read_trace tool uses this) -----------------------------
//
// TraceEvent<'a> is borrowed-only (Serialize only). For consumers that need to
// parse trace lines back into structured form (Curator's `read_trace` tool),
// we expose an owned variant + thin file reader. This keeps the writer path
// zero-copy while letting readers stay independent and lossless.

use serde::Deserialize;

#[derive(Debug, Clone, Deserialize, serde::Serialize)]
#[serde(tag = "event")]
pub enum TraceEventOwned {
    SessionStart {
        ts_ms: i64,
        session_id: String,
        model: String,
        provider: String,
        cozmio_version: String,
    },
    UserMessage {
        ts_ms: i64,
        text: String,
    },
    ModelStreamEnd {
        ts_ms: i64,
        step: u32,
        full_response: String,
        finish_reason: String,
        prompt_tokens: u32,
        completion_tokens: u32,
    },
    ToolCall {
        ts_ms: i64,
        step: u32,
        tool_name: String,
        arguments: serde_json::Value,
    },
    ToolResult {
        ts_ms: i64,
        step: u32,
        tool_name: String,
        ok: bool,
        result: serde_json::Value,
        #[serde(default)]
        error: Option<String>,
        duration_ms: u32,
        retry_count: u32,
    },
    AgentResponse {
        ts_ms: i64,
        text: String,
        #[serde(default)]
        evidence_refs: Vec<String>,
        #[serde(default)]
        no_evidence_warning: bool,
    },
    Abstain {
        ts_ms: i64,
        reason: String,
    },
    UserFeedback {
        ts_ms: i64,
        feedback: String,
    },
    SessionEnd {
        ts_ms: i64,
        end_reason: String,
    },
    Error {
        ts_ms: i64,
        layer: String,
        message: String,
    },
    CompactBoundary {
        ts_ms: i64,
        reason: String,
        chat_chars: usize,
        tool_chars: usize,
        total_chars: usize,
    },
    ContextBudgetSnapshot {
        ts_ms: i64,
        session_id: String,
        turn_id: String,
        total_chars: usize,
        estimated_tokens: usize,
        section_count: usize,
        budget_status: String,
    },
    ToolResultPruned {
        ts_ms: i64,
        step: u32,
        tool_name: String,
        original_chars: usize,
        #[serde(default)]
        trace_ref: Option<String>,
        #[serde(default)]
        full_result_path: Option<String>,
    },
    HandoffWritten {
        ts_ms: i64,
        session_id: String,
        compact_id: String,
        source_count: usize,
        summary_chars: usize,
        model_generated: bool,
    },
    HandoffLoaded {
        ts_ms: i64,
        session_id: String,
        handoff_path: String,
        summary_chars: usize,
    },
}

/// Read events from a session trace file starting at `from_idx` (0-based event index).
/// `limit` clamps the maximum returned (1..=500). Malformed lines abort parsing
/// of subsequent lines (returns what was parsed up to the error) — caller can
/// detect truncation by returned `truncated: bool`.
///
/// Returns (events, next_idx, truncated).
pub fn read_trace_file(
    path: &std::path::Path,
    from_idx: usize,
    limit: usize,
) -> std::io::Result<(Vec<TraceEventOwned>, usize, bool)> {
    use std::io::{BufRead, BufReader};
    if !path.exists() {
        return Ok((vec![], from_idx, false));
    }
    let f = std::fs::File::open(path)?;
    let reader = BufReader::new(f);

    let clamped = limit.clamp(1, 500);
    let mut events = Vec::new();
    let mut truncated = false;
    let mut next_idx = from_idx;

    for (idx, line_res) in reader.lines().enumerate() {
        let line = match line_res {
            Ok(l) => l,
            Err(_) => {
                truncated = true;
                break;
            }
        };
        if idx < from_idx {
            continue;
        }
        if events.len() >= clamped {
            break;
        }
        match serde_json::from_str::<TraceEventOwned>(&line) {
            Ok(ev) => {
                events.push(ev);
                next_idx = idx + 1;
            }
            Err(_) => {
                truncated = true;
                break;
            }
        }
    }

    Ok((events, next_idx, truncated))
}

#[cfg(test)]
mod tests {
    use super::*;

    fn read_lines(p: &PathBuf) -> Vec<String> {
        std::fs::read_to_string(p)
            .unwrap()
            .lines()
            .map(|s| s.to_string())
            .collect()
    }

    #[test]
    fn write_three_events_jsonl_parses_back() {
        let tmp = tempfile::tempdir().unwrap();
        let path = tmp.path().join("session.jsonl");
        let mut w = TraceWriter::open(path.clone()).unwrap();

        w.append(&TraceEvent::SessionStart {
            ts_ms: 1000,
            session_id: "s1",
            model: "qwen3-vl:4b",
            provider: "ollama",
            cozmio_version: "0.1.0",
        })
        .unwrap();

        w.append(&TraceEvent::UserMessage {
            ts_ms: 1100,
            text: "test question",
        })
        .unwrap();

        w.append(&TraceEvent::SessionEnd {
            ts_ms: 1200,
            end_reason: "user_close",
        })
        .unwrap();

        let lines = read_lines(&path);
        assert_eq!(lines.len(), 3);
        for line in &lines {
            let v: serde_json::Value = serde_json::from_str(line).expect("valid JSON");
            assert!(v.get("event").is_some(), "every line has 'event' tag");
        }
        let v0: serde_json::Value = serde_json::from_str(&lines[0]).unwrap();
        assert_eq!(v0["event"], "SessionStart");
        assert_eq!(v0["session_id"], "s1");
        let v1: serde_json::Value = serde_json::from_str(&lines[1]).unwrap();
        assert_eq!(v1["event"], "UserMessage");
        assert_eq!(v1["text"], "test question");
    }

    #[test]
    fn append_after_reopen_preserves_old_events() {
        let tmp = tempfile::tempdir().unwrap();
        let path = tmp.path().join("session.jsonl");
        {
            let mut w = TraceWriter::open(path.clone()).unwrap();
            w.append(&TraceEvent::SessionStart {
                ts_ms: 1,
                session_id: "s1",
                model: "m",
                provider: "p",
                cozmio_version: "v",
            })
            .unwrap();
        }
        {
            let mut w = TraceWriter::open(path.clone()).unwrap();
            w.append(&TraceEvent::SessionEnd {
                ts_ms: 2,
                end_reason: "user_close",
            })
            .unwrap();
        }
        let lines = read_lines(&path);
        assert_eq!(lines.len(), 2);
    }

    #[test]
    fn now_ms_returns_positive_recent_time() {
        let t = TraceWriter::now_ms();
        // Sanity: >= 2026-01-01 (1767225600000)
        assert!(
            t >= 1_767_225_600_000,
            "now_ms must be >= 2026-01-01 ms epoch, got {}",
            t
        );
    }

    #[test]
    fn no_forbidden_fields_in_trace_events() {
        const RA_FORBIDDEN: &[&str] = &[
            "quality_score",
            "intent_label",
            "relevance_score",
            "answer_quality",
            "importance",
            "session_label",
        ];
        // Manually enumerated public field names appearing in TraceEvent variants
        let all_fields = vec![
            "ts_ms",
            "session_id",
            "model",
            "provider",
            "cozmio_version",
            "text",
            "step",
            "full_response",
            "finish_reason",
            "prompt_tokens",
            "completion_tokens",
            "tool_name",
            "arguments",
            "ok",
            "result",
            "error",
            "duration_ms",
            "retry_count",
            "evidence_refs",
            "no_evidence_warning",
            "reason",
            "feedback",
            "end_reason",
            "layer",
            "message",
        ];
        for field in &all_fields {
            assert!(
                !RA_FORBIDDEN.contains(field),
                "Forbidden field '{}' in recall_agent TraceEvent",
                field
            );
        }
    }

    #[test]
    fn tool_call_event_serializes_arguments_as_json_value() {
        let tmp = tempfile::tempdir().unwrap();
        let path = tmp.path().join("session.jsonl");
        let mut w = TraceWriter::open(path.clone()).unwrap();
        let args = serde_json::json!({"query": "7B 量化", "limit": 10});
        w.append(&TraceEvent::ToolCall {
            ts_ms: 1,
            step: 0,
            tool_name: "search_ocr",
            arguments: &args,
        })
        .unwrap();
        let line = std::fs::read_to_string(&path).unwrap();
        let v: serde_json::Value = serde_json::from_str(line.trim()).unwrap();
        assert_eq!(v["event"], "ToolCall");
        assert_eq!(v["tool_name"], "search_ocr");
        assert_eq!(v["arguments"]["query"], "7B 量化");
        assert_eq!(v["arguments"]["limit"], 10);
    }

    #[test]
    fn trace_tool_result_error_not_truncated() {
        // Verify that a ToolResult with a long error string round-trips through
        // the trace JSONL writer without truncation.
        // Regression test for the parse_failed root cause investigation (RP-2):
        // the production trace showed error="parse_failed" (bare), but the code
        // should produce "parse_failed: <serde_err>: body=<excerpt>".
        let tmp = tempfile::tempdir().unwrap();
        let path = tmp.path().join("session.jsonl");
        let mut w = TraceWriter::open(path.clone()).unwrap();

        let long_error = "parse_failed: expected value at line 1 column 1: body=<html>not json</html>...more stuff";
        let result_val =
            serde_json::json!({"error": "parse_failed", "raw_body": "<html>not json</html>"});
        w.append(&TraceEvent::ToolResult {
            ts_ms: 1234567890,
            step: 0,
            tool_name: "list_segments",
            ok: false,
            result: &result_val,
            error: Some(long_error),
            duration_ms: 100,
            retry_count: 0,
        })
        .unwrap();

        // Read back and verify the error string survived serialization intact.
        let content = std::fs::read_to_string(&path).unwrap();
        let line = content.lines().next().unwrap();
        let parsed: serde_json::Value = serde_json::from_str(line).unwrap();
        assert_eq!(
            parsed["error"].as_str().unwrap(),
            long_error,
            "error must not be truncated through trace round-trip"
        );
        assert_eq!(parsed["event"], "ToolResult");
        assert_eq!(parsed["tool_name"], "list_segments");
        assert_eq!(parsed["ok"], false);
    }
}

#[cfg(test)]
mod read_tests {
    use super::*;

    #[test]
    fn read_returns_empty_when_file_missing() {
        let tmp = tempfile::tempdir().unwrap();
        let p = tmp.path().join("missing.jsonl");
        let (ev, next, tr) = read_trace_file(&p, 0, 10).unwrap();
        assert!(ev.is_empty());
        assert_eq!(next, 0);
        assert!(!tr);
    }

    #[test]
    fn round_trip_session_start_user_message_end() {
        let tmp = tempfile::tempdir().unwrap();
        let p = tmp.path().join("s.jsonl");
        let mut w = TraceWriter::open(p.clone()).unwrap();
        w.append(&TraceEvent::SessionStart {
            ts_ms: 1,
            session_id: "s1",
            model: "m",
            provider: "ollama",
            cozmio_version: "0.1.0",
        })
        .unwrap();
        w.append(&TraceEvent::UserMessage {
            ts_ms: 2,
            text: "hello",
        })
        .unwrap();
        w.append(&TraceEvent::SessionEnd {
            ts_ms: 3,
            end_reason: "user_close",
        })
        .unwrap();

        let (ev, next, tr) = read_trace_file(&p, 0, 10).unwrap();
        assert_eq!(ev.len(), 3);
        assert_eq!(next, 3);
        assert!(!tr);
        if let TraceEventOwned::SessionStart { session_id, .. } = &ev[0] {
            assert_eq!(session_id, "s1");
        } else {
            panic!("expected SessionStart");
        }
    }

    #[test]
    fn read_respects_from_idx_and_limit() {
        let tmp = tempfile::tempdir().unwrap();
        let p = tmp.path().join("s.jsonl");
        let mut w = TraceWriter::open(p.clone()).unwrap();
        for i in 0..10u32 {
            w.append(&TraceEvent::ToolCall {
                ts_ms: i as i64,
                step: i,
                tool_name: "x",
                arguments: &serde_json::json!({}),
            })
            .unwrap();
        }
        let (ev, next, _) = read_trace_file(&p, 5, 3).unwrap();
        assert_eq!(ev.len(), 3);
        assert_eq!(next, 8);
    }

    #[test]
    fn malformed_line_marks_truncated() {
        let tmp = tempfile::tempdir().unwrap();
        let p = tmp.path().join("s.jsonl");
        std::fs::write(
            &p,
            "{\"event\":\"UserMessage\",\"ts_ms\":1,\"text\":\"ok\"}\nnot-json\n",
        )
        .unwrap();
        let (ev, _, tr) = read_trace_file(&p, 0, 10).unwrap();
        assert_eq!(ev.len(), 1);
        assert!(tr);
    }
}
