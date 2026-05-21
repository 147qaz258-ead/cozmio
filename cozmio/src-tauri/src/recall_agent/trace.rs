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
        }).unwrap();

        w.append(&TraceEvent::UserMessage {
            ts_ms: 1100,
            text: "test question",
        }).unwrap();

        w.append(&TraceEvent::SessionEnd {
            ts_ms: 1200,
            end_reason: "user_close",
        }).unwrap();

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
                ts_ms: 1, session_id: "s1", model: "m", provider: "p", cozmio_version: "v",
            }).unwrap();
        }
        {
            let mut w = TraceWriter::open(path.clone()).unwrap();
            w.append(&TraceEvent::SessionEnd {
                ts_ms: 2, end_reason: "user_close",
            }).unwrap();
        }
        let lines = read_lines(&path);
        assert_eq!(lines.len(), 2);
    }

    #[test]
    fn now_ms_returns_positive_recent_time() {
        let t = TraceWriter::now_ms();
        // Sanity: >= 2026-01-01 (1767225600000)
        assert!(t >= 1_767_225_600_000, "now_ms must be >= 2026-01-01 ms epoch, got {}", t);
    }

    #[test]
    fn no_forbidden_fields_in_trace_events() {
        const RA_FORBIDDEN: &[&str] = &[
            "quality_score", "intent_label", "relevance_score",
            "answer_quality", "importance", "session_label",
        ];
        // Manually enumerated public field names appearing in TraceEvent variants
        let all_fields = vec![
            "ts_ms", "session_id", "model", "provider", "cozmio_version",
            "text", "step", "full_response", "finish_reason",
            "prompt_tokens", "completion_tokens",
            "tool_name", "arguments", "ok", "result", "error",
            "duration_ms", "retry_count",
            "evidence_refs", "no_evidence_warning",
            "reason", "feedback", "end_reason", "layer", "message",
        ];
        for field in &all_fields {
            assert!(!RA_FORBIDDEN.contains(field),
                "Forbidden field '{}' in recall_agent TraceEvent", field);
        }
    }

    #[test]
    fn tool_call_event_serializes_arguments_as_json_value() {
        let tmp = tempfile::tempdir().unwrap();
        let path = tmp.path().join("session.jsonl");
        let mut w = TraceWriter::open(path.clone()).unwrap();
        let args = serde_json::json!({"query": "7B 量化", "limit": 10});
        w.append(&TraceEvent::ToolCall {
            ts_ms: 1, step: 0, tool_name: "search_ocr", arguments: &args,
        }).unwrap();
        let line = std::fs::read_to_string(&path).unwrap();
        let v: serde_json::Value = serde_json::from_str(line.trim()).unwrap();
        assert_eq!(v["event"], "ToolCall");
        assert_eq!(v["tool_name"], "search_ocr");
        assert_eq!(v["arguments"]["query"], "7B 量化");
        assert_eq!(v["arguments"]["limit"], 10);
    }
}
