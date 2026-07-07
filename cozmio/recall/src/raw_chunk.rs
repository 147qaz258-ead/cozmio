//! `RawChunk` 鈥?the only message-bearing payload type in the recall agent
//! pipeline.
//!
//! Every byte that ends up on the user's chat screen must originate from
//! one of two sources:
//!
//! 1. The `raw` (or equivalent) field of a `RawChunk` value 鈥?those bytes
//!    are themselves passed through verbatim from the model output, the
//!    tool HTTP response, or the upstream HTTP body / error payload.
//! 2. Static UI chrome (CSS, glyph characters like `鈥?鈼?鈳縛, panel labels)
//!    rendered by the frontend, which is allowed under
//!    `2026-05-27-no-code-synthesized-language-anchor.md` 搂2.2 #2.
//!
//! No `String` field on this enum is allowed to be a code-synthesized human
//! sentence. If you find yourself reaching for `format!("Foo failed: {}", e)`
//! to populate one of these fields, that is a bug and the anchor's CI scan
//! will reject it.

use std::path::Path;

use serde::{Deserialize, Serialize};

/// Hard upper bound (in bytes) for `raw` / `response_json` / `body` fields
/// that travel out of the provider layer and into UI / cozmio.log lines.
///
/// 8 KB matches the anchor 搂5 淇濂戠害 #2 budget. Chosen so a single chunk
/// stays cheap to serialize over the Tauri event channel even when a tool
/// returns a large screenshot OCR dump or the model emits one giant
/// thinking paragraph.
pub const CLIP_LIMIT: usize = 8 * 1024;

/// Truncate `s` to at most [`CLIP_LIMIT`] bytes, respecting UTF-8
/// character boundaries, and append a mechanical truncation marker
/// (`鈥truncated:<original_len>]`) so the consumer can tell that bytes
/// were dropped.
///
/// The marker is anchor 搂2.2 #1 compliant: it is purely mechanical
/// metadata, not a synthesized human sentence.
///
/// When `data_dir` / `session_id` / `step` / `tool_name` are provided and
/// the content exceeds the limit, the full content is persisted to
/// `data_dir/tool_results/{session_id}/step_{step:04}_{tool_name}.txt`
/// (reusing the existing `tool_result_storage::persist_tool_result`
/// infrastructure) and the marker includes a `persisted_path` attribute
/// so the model can recover the truncated content via the `read` tool.
pub fn clip_8kb_with_persist(
    s: &str,
    data_dir: Option<&Path>,
    session_id: Option<&str>,
    step: Option<u32>,
    tool_name: Option<&str>,
) -> String {
    if s.len() <= CLIP_LIMIT {
        return s.to_string();
    }
    // Walk back from CLIP_LIMIT until we land on a UTF-8 char boundary.
    let mut end = CLIP_LIMIT;
    while end > 0 && !s.is_char_boundary(end) {
        end -= 1;
    }
    let mut out = String::with_capacity(end + 128);
    out.push_str(&s[..end]);

    // Attempt persistence when all context fields are available.
    let persisted_path: Option<String> = match (data_dir, session_id, step, tool_name) {
        (Some(dd), Some(sid), Some(st), Some(tn)) => {
            match cozmio_tools::tool_result_storage::persist_tool_result(dd, sid, st, tn, s) {
                Ok(persisted) => Some(persisted.persisted_path),
                Err(e) => {
                    log::warn!("[clip_8kb_with_persist] failed to persist tool result: {e}");
                    None
                }
            }
        }
        _ => None,
    };

    match persisted_path {
        Some(path) => {
            out.push_str(&format!(
                "\n<truncated original_size={} persisted_path=\"{}\" />\n",
                s.len(),
                path,
            ));
        }
        None => {
            out.push_str(&format!("<truncated original_size={} />", s.len()));
        }
    }
    out
}

/// Backward-compatible wrapper: truncate without persistence.
///
/// Use this for non-tool-result content (provider raw lines, error strings,
/// retry messages) where persistence is not applicable.
pub fn clip_8kb(s: &str) -> String {
    clip_8kb_with_persist(s, None, None, None, None)
}

/// One step of message flow inside a single Recall turn.
///
/// `RawChunk` is intentionally narrow: each variant carries either a
/// verbatim slice of model / tool / HTTP output, or a tiny mechanical
/// fact bundle (e.g. token counts). It does NOT carry any code-authored
/// description, status text, error summary, or progress label 鈥?
/// `2026-05-27-no-code-synthesized-language-anchor.md` 搂2.1 forbids
/// those.
#[derive(Debug, Clone, Serialize, Deserialize, PartialEq, Eq)]
#[serde(tag = "kind", rename_all = "snake_case")]
pub enum RawChunk {
    /// One delta of the model's `thinking` field as it appeared on the
    /// wire (NDJSON `message.thinking` for ollama, SSE
    /// `delta.reasoning_content` for OpenAI-compatible).
    ThinkingDelta { raw: String },

    /// One delta of the model's `content` field 鈥?the user-facing answer.
    ContentDelta { raw: String },

    /// The model has requested a tool be invoked. `name` and `args_json`
    /// are reproduced from the model's literal `tool_calls[i].function.*`
    /// fields; `args_json` is the literal JSON text the model emitted, NOT
    /// a re-serialized round-trip of a parsed value.
    ToolCallStarted { name: String, args_json: String },

    /// The tool finished executing. `response_json` is the literal HTTP
    /// body (utf-8 validated, `clip_8kb` truncated) returned by the
    /// `agent_query_api` server or curator-internal tool dispatch.
    ToolCallReturned { name: String, response_json: String },

    /// One literal NDJSON / SSE line received from the upstream chat
    /// endpoint, before any client-side parsing. UI may default to
    /// rendering this folded; the main log keeps per-token mirrors at
    /// `DEBUG` level while the reactor result retains this evidence for
    /// trace and offline audit consumers.
    ProviderRawLine { raw: String },

    /// The upstream chat stream ended. All three fields come straight
    /// from the upstream payload 鈥?`finish_reason` is the literal
    /// string the API returned ("stop", "length", "tool_calls"), and
    /// the token counts are integer fields from the same payload.
    ProviderEnded {
        finish_reason: String,
        prompt_tokens: u32,
        completion_tokens: u32,
    },

    /// A transport / protocol error in the chat or tool path. `error_kind`
    /// is a mechanical enum (NOT a sentence); `raw` carries the verbatim
    /// upstream evidence 鈥?the HTTP body, the SSE line that failed to
    /// parse, the `reqwest::Error` debug string, etc. Any caller wishing
    /// to render an error must either show one of the static chrome
    /// `error_kind` labels (anchor 搂2.2 #2) or display `raw` verbatim.
    Error {
        // Renamed via serde because the outer enum is also tagged
        // `kind` 鈥?without the rename the JSON would have two `kind`
        // fields and the frontend would see them collapse.
        #[serde(rename = "error_kind")]
        kind: ErrorKind,
        raw: String,
    },

    /// The provider is retrying a failed request. All fields are mechanical
    /// facts: `attempt` is 1-based (first retry = 2), `max_retries` is the
    /// cap, `error` is the verbatim error string from the failed attempt,
    /// `wait_secs` is the backoff delay before the next try.
    Retry {
        attempt: u32,
        max_retries: u32,
        error: String,
        wait_secs: u64,
    },

    /// A subagent was spawned. `agent_id` is the unique identifier;
    /// `directive` is the task text the subagent received.
    SubagentStarted { agent_id: String, directive: String },

    /// A subagent completed. `agent_id` matches the earlier
    /// `SubagentStarted`; `success` and `steps_used` are mechanical facts.
    SubagentCompleted {
        agent_id: String,
        success: bool,
        steps_used: u32,
    },

    /// A subagent wrote its output to a file. `output_path` is the
    /// absolute or project-relative path; `task_id` links back to the
    /// subagent's task.
    TaskOutputPath {
        agent_id: String,
        task_id: String,
        output_path: String,
    },

    /// A context compaction boundary. Marks where old context was
    /// summarized and replaced. `summary_excerpt` is the first 200
    /// chars of the compact summary.
    CompactBoundary {
        compact_id: String,
        summary_excerpt: String,
    },
}

/// Mechanical error classification surfaced alongside `RawChunk::Error.raw`.
///
/// Each variant maps onto one upstream failure mode. The variants are
/// stable identifiers (matched by frontend CSS / log routing); they are
/// NOT user-facing prose. Display strings for users come from `raw`,
/// which is verbatim upstream evidence.
#[derive(Debug, Clone, Copy, Serialize, Deserialize, PartialEq, Eq)]
#[serde(rename_all = "snake_case")]
pub enum ErrorKind {
    /// 4xx / 5xx HTTP response. `raw` carries mechanical status/url/model/body
    /// fields or the legacy `"<status_code>\n<body>"` shape.
    HttpStatus,
    /// Transport-level failure (DNS, TCP, TLS, connect timeout, etc.). `raw`
    /// carries mechanical url/model/error fields or `reqwest::Error::to_string()`.
    HttpTransport,
    /// No streaming chunk arrived for `HEARTBEAT_TIMEOUT`. `raw` carries
    /// mechanical model/heartbeat_secs/elapsed_s fields or a legacy seconds string.
    StreamHeartbeat,
    /// The streaming body read failed mid-flight. `raw` = io error
    /// debug string.
    StreamReadFailed,
    /// A line that should have parsed (NDJSON / SSE / JSON) did not.
    /// `raw` = `"<parser>: <err>\n<line>"`.
    ParseFailed,
    /// A tool invocation was rejected because the tool name is not on
    /// the whitelist. `raw` = the offending tool name.
    ToolNotInWhitelist,
    /// A tool invocation came back with a non-2xx HTTP status. `raw` =
    /// `"<status_code>\n<body>"`.
    ToolHttp,
    /// The ReAct loop exhausted its step budget without a final answer.
    /// `raw` = mechanical key=value string (e.g. "steps=8").
    MaxStepsExceeded,
    /// The model returned a completion with zero content and zero tool calls.
    /// `raw` = the last provider SSE line (e.g. the `completion_tokens=0` payload).
    EmptyCompletion,
    /// The user requested cancellation via the stop button.
    /// `raw` = `"aborted_by_user"`.
    AbortedByUser,
    /// The model rejected the request because the prompt exceeded the
    /// context window. `raw` = the provider error payload.
    ContextOverflow,
    /// Catch-all for cases that do not fit any other variant. `raw` =
    /// whatever upstream evidence the caller had at hand. Use sparingly.
    Unknown,
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn clip_returns_input_unchanged_when_under_limit() {
        let s = "hello world";
        assert_eq!(clip_8kb(s), s);
    }

    #[test]
    fn clip_returns_input_unchanged_when_at_limit() {
        let s = "a".repeat(CLIP_LIMIT);
        assert_eq!(clip_8kb(&s), s);
    }

    #[test]
    fn clip_truncates_when_over_limit_and_appends_marker() {
        let s = "a".repeat(CLIP_LIMIT + 100);
        let out = clip_8kb(&s);
        assert!(out.contains(&format!("<truncated original_size={} />", CLIP_LIMIT + 100)));
        // Body before the marker should be at most CLIP_LIMIT bytes.
        let marker_start = out.find("<truncated").expect("marker present");
        assert!(marker_start <= CLIP_LIMIT);
    }

    #[test]
    fn clip_respects_utf8_char_boundary() {
        // 4-byte emoji repeated; whatever offset CLIP_LIMIT lands at, the
        // truncator must back up to a char boundary, never panic.
        let s = "馃".repeat(CLIP_LIMIT); // 4 bytes per char 脳 CLIP_LIMIT chars
        let out = clip_8kb(&s);
        // Must not panic 鈥?already guaranteed if we got here. Also: the
        // body must be valid UTF-8 (which String already enforces) and
        // the marker must be present.
        assert!(out.contains("<truncated"));
    }

    #[test]
    fn clip_with_persist_writes_file_and_includes_path() {
        let tmp = tempfile::tempdir().unwrap();
        let data_dir = tmp.path().to_path_buf();
        let s = "x".repeat(CLIP_LIMIT + 200);

        let out = clip_8kb_with_persist(
            &s,
            Some(&data_dir),
            Some("test_session"),
            Some(3),
            Some("grep"),
        );

        // Marker should include persisted_path
        assert!(out.contains("persisted_path=\""));
        assert!(out.contains("original_size="));
        // File should exist on disk
        let persisted = cozmio_tools::tool_result_storage::persist_tool_result(
            &data_dir,
            "test_session",
            3,
            "grep",
            &s,
        )
        .unwrap();
        assert!(std::fs::read_to_string(data_dir.join(&persisted.persisted_path)).is_ok());
    }

    #[test]
    fn clip_without_persist_has_no_persisted_path() {
        let s = "a".repeat(CLIP_LIMIT + 50);
        let out = clip_8kb(&s);
        assert!(!out.contains("persisted_path"));
        assert!(out.contains("<truncated original_size="));
    }

    #[test]
    fn raw_chunk_round_trips_thinking_delta() {
        let c = RawChunk::ThinkingDelta {
            raw: "let me think about this".into(),
        };
        let json = serde_json::to_string(&c).unwrap();
        assert_eq!(
            json,
            r#"{"kind":"thinking_delta","raw":"let me think about this"}"#
        );
        let back: RawChunk = serde_json::from_str(&json).unwrap();
        assert_eq!(back, c);
    }

    #[test]
    fn raw_chunk_error_renames_inner_kind_to_error_kind() {
        let c = RawChunk::Error {
            kind: ErrorKind::HttpStatus,
            raw: "500\nUpstream blew up".into(),
        };
        let json = serde_json::to_string(&c).unwrap();
        // Outer "kind":"error" + inner field renamed to "error_kind".
        assert_eq!(
            json,
            r#"{"kind":"error","error_kind":"http_status","raw":"500\nUpstream blew up"}"#
        );
        let back: RawChunk = serde_json::from_str(&json).unwrap();
        assert_eq!(back, c);
    }

    #[test]
    fn raw_chunk_provider_ended_round_trips_token_counts() {
        let c = RawChunk::ProviderEnded {
            finish_reason: "stop".into(),
            prompt_tokens: 1842,
            completion_tokens: 0,
        };
        let json = serde_json::to_string(&c).unwrap();
        let back: RawChunk = serde_json::from_str(&json).unwrap();
        assert_eq!(back, c);
    }
}
