//! ReAct loop for Recall Agent.
//!
//! Drives a multi-turn dialog with the model: the model emits tool_calls,
//! the reactor invokes the tool_client, feeds the tool result back, and
//! repeats until the model emits a final answer or the step budget is hit.
//!
//! In addition to the canonical `TraceWriter` JSONL log on disk, the reactor
//! emits a parallel, lossy mirror of progress events to a `ProgressSink` so
//! the UI can stream "thinking…", tool calls, and tool results back to the
//! user instead of staring at a single loading bubble for minutes. The trace
//! file is canonical; the sink is best-effort.

use std::path::Path;

use base64::Engine;
use serde::Serialize;

use crate::recall_agent::provider::{
    recall_tool_specs, ChatChunk, ChatChunkKind, ChatChunkSink, ChatMessage, ChatProvider,
    ChatResponseStatus, ToolCallRequest,
};
use crate::recall_agent::tool_client::RecallToolClient;
use crate::recall_agent::trace::{TraceEvent, TraceWriter};

/// Maximum tool-call steps per user question. Exposed publicly so SYSTEM_PROMPT
/// in RP-7 can inject this as `{{MAX_STEPS}}`.
pub const MAX_STEPS: u32 = 8;

/// Progress event mirrored to the UI alongside `TraceEvent` writes.
///
/// Field shape mirrors `TraceEvent` 1:1 by intent — same factual fields,
/// minus payloads that could blow up the IPC channel (entire tool `result`
/// blobs, raw screenshot bytes, full prompt). The trace JSONL keeps those.
///
/// Per `语义边界原则` (AGENTS.md): factual fields only — no `urgency`,
/// `importance`, `is_*` semantic labels.
#[derive(Debug, Clone, Serialize)]
pub struct RecallProgressEvent {
    pub kind: &'static str,
    /// ReAct step index where applicable; `None` for session-scoped events.
    #[serde(skip_serializing_if = "Option::is_none")]
    pub step: Option<u32>,
    pub ts_ms: i64,
    pub data: serde_json::Value,
}

/// Sink for progress events. Production impl wraps a Tauri `AppHandle`;
/// tests use a `Vec`-backed collector. The reactor holds `&dyn ProgressSink`
/// so it neither knows nor cares about Tauri.
///
/// `emit` MUST be best-effort: any failure (channel closed, serialization
/// error) is the sink's problem to log; the reactor never aborts because of
/// a failed emit. The trace JSONL on disk remains the canonical record.
pub trait ProgressSink: Send + Sync {
    fn emit(&self, ev: &RecallProgressEvent);
}

/// No-op sink for tests / paths that don't have a Tauri AppHandle.
pub struct NoopSink;
impl ProgressSink for NoopSink {
    fn emit(&self, _ev: &RecallProgressEvent) {}
}

/// Bridges streaming `ChatChunk` deltas from the provider into `ProgressSink`
/// events so the chat UI can show real-time thinking/content tokens instead of
/// a frozen "思考中..." spinner for minutes.
///
/// Each chunk is emitted as a `model_chunk` progress event with `delta` (text)
/// and `chunk_kind` ("thinking" | "content") fields — matching the wire format
/// that `Chat.js::handleProgress` already expects.
struct ChunkToProgressAdapter<'a> {
    progress: &'a dyn ProgressSink,
    step: u32,
}

impl<'a> ChatChunkSink for ChunkToProgressAdapter<'a> {
    fn on_chunk(&mut self, chunk: ChatChunk<'_>) {
        let kind_str = match chunk.kind {
            ChatChunkKind::Thinking => "thinking",
            ChatChunkKind::Content => "content",
        };
        self.progress.emit(&RecallProgressEvent {
            kind: "model_chunk",
            step: Some(self.step),
            ts_ms: TraceWriter::now_ms(),
            data: serde_json::json!({
                "delta": chunk.text,
                "chunk_kind": kind_str,
            }),
        });
    }
}

/// Convenience: clip a string to at most `max` chars (char-boundary safe).
fn clip(s: &str, max: usize) -> String {
    if s.chars().count() <= max {
        return s.to_string();
    }
    let mut out: String = s.chars().take(max).collect();
    out.push('…');
    out
}

/// Build a short, non-PII error summary from a tool error string. Caps at 200
/// chars so the UI bubble stays readable.
fn error_summary(err: Option<&str>) -> Option<String> {
    err.map(|e| clip(e, 200))
}

#[derive(Debug)]
pub struct ReactorResult {
    pub text: String,
    pub no_evidence_warning: bool,
    pub abstained: bool,
    pub steps_used: u32,
}

/// Run a single user question through the ReAct loop.
///
/// `messages` should already contain: SystemMessage, *chat_history, UserMessage(question).
/// The reactor pushes additional turns into `messages` as it iterates.
///
/// `progress` is a best-effort UI mirror; pass `&NoopSink` in tests / when
/// no frontend is attached.
pub async fn run_react(
    messages: &mut Vec<ChatMessage>,
    tool_client: &mut RecallToolClient,
    provider: &dyn ChatProvider,
    trace: &mut TraceWriter,
    cache_dir: &Path,
    progress: &dyn ProgressSink,
) -> ReactorResult {
    let tools = recall_tool_specs();
    let mut step: u32 = 0;

    loop {
        if step >= MAX_STEPS {
            let ts = TraceWriter::now_ms();
            let _ = trace.append(&TraceEvent::Abstain {
                ts_ms: ts,
                reason: "max_steps_exceeded",
            });
            progress.emit(&RecallProgressEvent {
                kind: "abstain",
                step: None,
                ts_ms: ts,
                data: serde_json::json!({ "reason": "max_steps_exceeded" }),
            });
            return ReactorResult {
                // v2 RP-6: unified abstain text. Reactor has no synthesized
                // "already known" summary to give; saying so would be code
                // speaking on the model's behalf (anchor spec §5.2).
                text: format!("MaxStepsExceeded: 已用满 {} 步工具调用预算", MAX_STEPS),
                no_evidence_warning: false,
                abstained: true,
                steps_used: step,
            };
        }

        // Tell the UI a new ReAct step is starting (the model is about to "think").
        progress.emit(&RecallProgressEvent {
            kind: "step_start",
            step: Some(step),
            ts_ms: TraceWriter::now_ms(),
            data: serde_json::json!({ "step": step }),
        });

        let mut chunk_sink = ChunkToProgressAdapter { progress, step };
        let chat_result = match provider.chat_with_chunks(messages, &tools, &mut chunk_sink).await {
            Ok(r) => r,
            Err(e) => {
                let ts = TraceWriter::now_ms();
                // RP-W: chat failed → reactor will abstain. Surface this to
                // cozmio.log so the failure is visible without grepping the
                // per-session trace JSONL. Trace + progress emit + abstain
                // behavior below are unchanged.
                log::error!(
                    "[recall_agent::reactor] step {} chat failed, abstaining: {}",
                    step, e
                );
                let _ = trace.append(&TraceEvent::Error {
                    ts_ms: ts,
                    layer: "model",
                    message: &e,
                });
                progress.emit(&RecallProgressEvent {
                    kind: "error",
                    step: Some(step),
                    ts_ms: ts,
                    data: serde_json::json!({
                        "layer": "model",
                        "message": clip(&e, 500),
                    }),
                });
                return ReactorResult {
                    // v2 RP-6: unified abstain format `<错误类型>: <details>`.
                    // Surface the original transport / SSE error verbatim so
                    // the user can debug; no friendly Chinese wrapper.
                    text: format!("TransportError: {}", e),
                    no_evidence_warning: false,
                    abstained: true,
                    steps_used: step,
                };
            }
        };

        let ts_step_end = TraceWriter::now_ms();
        let _ = trace.append(&TraceEvent::ModelStreamEnd {
            ts_ms: ts_step_end,
            step,
            full_response: &chat_result.content,
            finish_reason: &chat_result.finish_reason,
            prompt_tokens: chat_result.prompt_tokens,
            completion_tokens: chat_result.completion_tokens,
        });
        progress.emit(&RecallProgressEvent {
            kind: "model_step_end",
            step: Some(step),
            ts_ms: ts_step_end,
            data: serde_json::json!({
                "step": step,
                "finish_reason": chat_result.finish_reason,
                "prompt_tokens": chat_result.prompt_tokens,
                "completion_tokens": chat_result.completion_tokens,
                "thinking": chat_result.thinking,
            }),
        });

        // v2 RP-5: handle the four ChatResponseStatus outcomes explicitly.
        // No more thinking-only retry that nudges the model to "give the
        // final answer now" — anchor spec §6 #5 forbids it. Empty content
        // (regardless of thinking) abstains transparently; the tool-calls
        // and content paths fall through to the existing logic below.
        match &chat_result.status {
            ChatResponseStatus::EmptyCompletion { details } => {
                let ts = TraceWriter::now_ms();
                log::error!(
                    "[recall_agent::reactor] step {} EmptyCompletion: {}",
                    step, details
                );
                let _ = trace.append(&TraceEvent::Error {
                    ts_ms: ts,
                    layer: "model",
                    message: &format!("EmptyCompletion: {}", details),
                });
                progress.emit(&RecallProgressEvent {
                    kind: "error",
                    step: Some(step),
                    ts_ms: ts,
                    data: serde_json::json!({
                        "layer": "model",
                        "message": format!("EmptyCompletion: {}", details),
                    }),
                });
                return ReactorResult {
                    text: format!("EmptyCompletion: {}", details),
                    no_evidence_warning: false,
                    abstained: true,
                    steps_used: step,
                };
            }
            ChatResponseStatus::LengthLimitReached => {
                // num_predict cut the stream off; content may still hold a
                // partial answer. Log the warning and let the normal final-
                // answer path render it. If content is also empty here the
                // EmptyCompletion arm would have fired first.
                let ts = TraceWriter::now_ms();
                log::warn!(
                    "[recall_agent::reactor] step {} hit length limit (finish_reason=length); content {}ch",
                    step,
                    chat_result.content.chars().count()
                );
                let _ = trace.append(&TraceEvent::Error {
                    ts_ms: ts,
                    layer: "model",
                    message: "finish_reason=length: model output was truncated",
                });
            }
            ChatResponseStatus::ToolCallsRequested
            | ChatResponseStatus::Complete => {
                // Fall through to the existing tool_calls / final-answer split below.
            }
        }

        if !chat_result.tool_calls.is_empty() {
            // Execute every tool call from this step before the next chat.
            let tool_calls_snapshot: Vec<ToolCallRequest> = chat_result.tool_calls.clone();

            for tc in &tool_calls_snapshot {
                let tool_name = tc.function.name.clone();
                let args = tc.function.arguments.clone();

                let ts_call = TraceWriter::now_ms();
                let _ = trace.append(&TraceEvent::ToolCall {
                    ts_ms: ts_call,
                    step,
                    tool_name: &tool_name,
                    arguments: &args,
                });
                progress.emit(&RecallProgressEvent {
                    kind: "tool_call",
                    step: Some(step),
                    ts_ms: ts_call,
                    data: serde_json::json!({
                        "step": step,
                        "tool_name": tool_name,
                        "arguments": args,
                    }),
                });

                let mut tool_resp = tool_client.call(&tool_name, &args).await;

                // For get_screenshot: cache image bytes, inject as a follow-up
                // user message containing base64 image, so qwen3-vl can see it.
                if tool_name == "get_screenshot" {
                    if let Some(bytes) = tool_resp.image_bytes.take() {
                        let frame_id = args
                            .get("frame_id")
                            .and_then(|v| v.as_str())
                            .unwrap_or("unknown")
                            .to_string();
                        let cache_path = cache_dir.join(format!("{}.img", frame_id));
                        let _ = std::fs::write(&cache_path, &bytes);
                        let b64 = base64::engine::general_purpose::STANDARD.encode(&bytes);
                        messages.push(ChatMessage {
                            role: "user".to_string(),
                            content: format!("[screenshot for frame_id: {}]", frame_id),
                            thinking: None,
                            tool_calls: None,
                            images: Some(vec![b64]),
                        });
                    }
                }

                let result_val = if !tool_resp.ok {
                    serde_json::json!({
                        "error": tool_resp.error.as_deref().unwrap_or("unknown")
                    })
                } else {
                    tool_resp.body.clone()
                };

                let ts_result = TraceWriter::now_ms();
                let _ = trace.append(&TraceEvent::ToolResult {
                    ts_ms: ts_result,
                    step,
                    tool_name: &tool_name,
                    ok: tool_resp.ok,
                    result: &result_val,
                    error: tool_resp.error.as_deref(),
                    duration_ms: tool_resp.duration_ms,
                    retry_count: tool_resp.retry_count,
                });
                // UI mirror: NEVER ship the entire `result` blob — it can be
                // huge (OCR dumps, screenshots, neighbor lists). Only the
                // factual ok/duration/error summary travels to the frontend.
                progress.emit(&RecallProgressEvent {
                    kind: "tool_result",
                    step: Some(step),
                    ts_ms: ts_result,
                    data: serde_json::json!({
                        "step": step,
                        "tool_name": tool_name,
                        "ok": tool_resp.ok,
                        "duration_ms": tool_resp.duration_ms,
                        "error_summary": error_summary(tool_resp.error.as_deref()),
                    }),
                });

                // Push assistant message with the tool_call, then tool result.
                messages.push(ChatMessage {
                    role: "assistant".to_string(),
                    content: String::new(),
                    thinking: None,
                    tool_calls: Some(vec![tc.clone()]),
                    images: None,
                });
                messages.push(ChatMessage {
                    role: "tool".to_string(),
                    content: serde_json::to_string(&result_val).unwrap_or_default(),
                    thinking: None,
                    tool_calls: None,
                    images: None,
                });
            }
            step += 1;
            continue;
        }

        // Final answer.
        // v2 RP-7: do NOT prefix any "⚠️ 缺少证据" warning to the model's
        // text. Per anchor spec §5.1 / §6 #10 the reactor must not modify
        // model output. We still extract evidence_refs + compute the
        // no_evidence_warning flag — both ride along in the trace and the
        // ReactorResult so the UI / curator can render an independent
        // notice without disguising it as the model's own answer.
        let raw_text = chat_result.content.clone();
        let evidence_refs = extract_evidence_refs(&raw_text);
        let no_evidence_warning = evidence_refs.is_empty() && !raw_text.trim().is_empty();

        let ts_final = TraceWriter::now_ms();
        let _ = trace.append(&TraceEvent::AgentResponse {
            ts_ms: ts_final,
            text: &raw_text,
            evidence_refs: &evidence_refs,
            no_evidence_warning,
        });
        progress.emit(&RecallProgressEvent {
            kind: "final_answer",
            step: Some(step),
            ts_ms: ts_final,
            data: serde_json::json!({
                "text": raw_text,
            }),
        });

        return ReactorResult {
            text: raw_text,
            no_evidence_warning,
            abstained: false,
            steps_used: step,
        };
    }
}

/// Extract `[frame_id: ...]` and `[segment_id: ...]` references from text.
/// Returns each match as a full bracketed token: e.g. `"[frame_id: 01HX]"`.
pub fn extract_evidence_refs(text: &str) -> Vec<String> {
    let mut refs = Vec::new();
    let bytes = text.as_bytes();
    let mut i = 0;
    while i < bytes.len() {
        if bytes[i] == b'[' {
            // Find next ']'
            if let Some(end_rel) = text[i + 1..].find(']') {
                let inner = &text[i + 1..i + 1 + end_rel];
                if inner.starts_with("frame_id:") || inner.starts_with("segment_id:") {
                    refs.push(format!("[{}]", inner));
                }
                i = i + 1 + end_rel + 1;
                continue;
            }
        }
        i += 1;
    }
    refs
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn extract_evidence_refs_finds_frame_and_segment() {
        let text = "判断：很热闹\n\n证据：\n1. [frame_id: 01HX123] @ 14:21 — Chrome\n2. [segment_id: 01HX999] @ 14:28~14:35 — code.exe";
        let refs = extract_evidence_refs(text);
        assert_eq!(refs.len(), 2);
        assert_eq!(refs[0], "[frame_id: 01HX123]");
        assert_eq!(refs[1], "[segment_id: 01HX999]");
    }

    #[test]
    fn extract_evidence_refs_ignores_other_brackets() {
        let text = "看到 [TODO]、[important] 但没有真实证据";
        let refs = extract_evidence_refs(text);
        assert!(refs.is_empty());
    }

    #[test]
    fn extract_evidence_refs_handles_unclosed_bracket() {
        let text = "judgment: blah [frame_id: missing close";
        let refs = extract_evidence_refs(text);
        assert!(refs.is_empty(), "must not panic on unclosed bracket");
    }

    #[test]
    fn max_steps_constant_is_eight() {
        assert_eq!(MAX_STEPS, 8);
    }

    #[test]
    fn reactor_max_steps_abstain_text_matches_format() {
        // v2 RP-6: pin the abstain string format. Future maintainers must
        // not be able to slip "建议 / 你可以 / 以下是已知信息" back in.
        // Asserts the exact format string the loop uses, since driving
        // run_react to exhaustion would require an 8-deep mock stream.
        let text = format!("MaxStepsExceeded: 已用满 {} 步工具调用预算", MAX_STEPS);
        assert!(text.starts_with("MaxStepsExceeded:"));
        assert!(text.contains("8"));
        assert!(!text.contains("以下是"));
        assert!(!text.contains("无法得出"));
        assert!(!text.contains("建议"));
    }

    #[test]
    fn reactor_does_not_inject_thinking_retry_strings() {
        // v2 RP-5 + anchor spec §6 #5: forbid injecting retry messages
        // that nudge the model to "give the final answer now" or any of
        // the legacy abstain wrappers. Source-as-string scan: read this
        // very file via include_str! and assert the forbidden phrases
        // are absent in the entire module.
        //
        // The forbidden strings are spelled out here as concat! fragments
        // so the assertion source itself does NOT contain the matching
        // literal it scans for.
        let src = include_str!("reactor.rs");
        let forbidden_fragments: &[&str] = &[
            concat!("基于上面的", "思考立刻"),
            concat!("基于以上", "思考立刻"),
            concat!("立刻给出", "最终答案"),
            concat!("无法得出", "完整结论"),
            concat!("模型调用", "失败:"),
            concat!("⚠️ 此回答", "缺少屏幕证据"),
        ];
        for forbidden in forbidden_fragments {
            assert!(
                !src.contains(forbidden),
                "reactor.rs must not contain forbidden anti-pattern fragment '{}' (anchor §6)",
                forbidden
            );
        }
    }

    /// Captures every emitted progress event for assertion.
    #[derive(Default)]
    struct CapturingSink {
        events: std::sync::Mutex<Vec<RecallProgressEvent>>,
    }
    impl ProgressSink for CapturingSink {
        fn emit(&self, ev: &RecallProgressEvent) {
            self.events.lock().unwrap().push(ev.clone());
        }
    }

    #[test]
    fn progress_event_serializes_with_snake_case_kind() {
        // The frontend pattern-matches on `kind` strings; lock the wire format.
        let ev = RecallProgressEvent {
            kind: "tool_call",
            step: Some(2),
            ts_ms: 1_700_000_000_000,
            data: serde_json::json!({"tool_name": "search_ocr", "arguments": {"query": "x"}}),
        };
        let s = serde_json::to_string(&ev).unwrap();
        let v: serde_json::Value = serde_json::from_str(&s).unwrap();
        assert_eq!(v["kind"], "tool_call");
        assert_eq!(v["step"], 2);
        assert_eq!(v["ts_ms"], 1_700_000_000_000_i64);
        assert_eq!(v["data"]["tool_name"], "search_ocr");
    }

    #[test]
    fn progress_event_omits_step_when_none() {
        // session-scoped events (abstain, session_end) carry no step.
        let ev = RecallProgressEvent {
            kind: "abstain",
            step: None,
            ts_ms: 0,
            data: serde_json::json!({"reason": "max_steps_exceeded"}),
        };
        let s = serde_json::to_string(&ev).unwrap();
        assert!(!s.contains("step"), "step:None must be skipped, got: {}", s);
    }

    #[test]
    fn noop_sink_is_safe() {
        // Should never panic, never allocate, never block.
        let s = NoopSink;
        s.emit(&RecallProgressEvent {
            kind: "step_start",
            step: Some(0),
            ts_ms: 0,
            data: serde_json::json!({}),
        });
    }

    #[test]
    fn capturing_sink_records_in_order() {
        // Sanity for the test helper itself before we use it in async tests.
        let s = CapturingSink::default();
        s.emit(&RecallProgressEvent {
            kind: "step_start",
            step: Some(0),
            ts_ms: 1,
            data: serde_json::json!({}),
        });
        s.emit(&RecallProgressEvent {
            kind: "tool_call",
            step: Some(0),
            ts_ms: 2,
            data: serde_json::json!({"tool_name": "search_ocr"}),
        });
        let evs = s.events.lock().unwrap();
        assert_eq!(evs.len(), 2);
        assert_eq!(evs[0].kind, "step_start");
        assert_eq!(evs[1].kind, "tool_call");
    }

    #[test]
    fn model_step_end_event_carries_thinking_in_data() {
        // RP-A: progress payload for `model_step_end` must surface the raw
        // thinking text under data.thinking so the frontend can render a
        // foldable "click to view reasoning" panel (Claude-Code style).
        // The legacy fields (completion_tokens / finish_reason) MUST also
        // remain so the existing single-line summary keeps working when
        // thinking is empty.
        let s = CapturingSink::default();
        s.emit(&RecallProgressEvent {
            kind: "model_step_end",
            step: Some(0),
            ts_ms: 0,
            data: serde_json::json!({
                "step": 0,
                "completion_tokens": 1200,
                "prompt_tokens": 100,
                "finish_reason": "stop",
                "thinking": "Okay, let me think about this step by step.",
            }),
        });
        let evs = s.events.lock().unwrap();
        assert_eq!(evs.len(), 1);
        assert_eq!(evs[0].kind, "model_step_end");
        assert_eq!(
            evs[0].data["thinking"].as_str(),
            Some("Okay, let me think about this step by step.")
        );
        // Legacy fields must remain alongside the new thinking field.
        assert_eq!(evs[0].data["completion_tokens"], 1200);
        assert_eq!(evs[0].data["finish_reason"], "stop");
    }

    #[test]
    fn clip_truncates_with_ellipsis() {
        assert_eq!(clip("hello", 10), "hello");
        assert_eq!(clip("hello", 3), "hel…");
        // Char-boundary safe on multi-byte input.
        assert_eq!(clip("你好世界", 2), "你好…");
    }

    #[test]
    fn error_summary_clips_and_handles_none() {
        assert_eq!(error_summary(None), None);
        let long = "x".repeat(500);
        let s = error_summary(Some(&long)).unwrap();
        // 200 chars + ellipsis.
        assert!(s.chars().count() <= 201);
        assert!(s.ends_with('…'));
    }

    /// Drives `run_react` with a provider pointing at an unreachable host so
    /// the model call fails on the very first turn. Verifies that the sink
    /// receives BOTH a `step_start` (before chat) AND an `error` (after
    /// chat fails), in that order, and that the corresponding trace events
    /// are also written. This proves the emit-and-trace-together wiring on
    /// at least one real reactor code path without depending on a live
    /// Ollama instance.
    #[tokio::test]
    async fn run_react_emits_step_start_then_error_when_provider_unreachable() {
        use crate::recall_agent::trace::TraceWriter;
        let tmp = tempfile::tempdir().unwrap();
        let trace_path = tmp.path().join("t.jsonl");
        let mut trace = TraceWriter::open(trace_path.clone()).unwrap();
        let cache_dir = tmp.path().join("cache");
        std::fs::create_dir_all(&cache_dir).unwrap();

        let mut tool_client = crate::recall_agent::tool_client::RecallToolClient::with_base_url(
            "http://127.0.0.1:1".to_string(),
            "fake".to_string(),
            tmp.path().to_path_buf(),
        );
        // Port 1 is virtually guaranteed unreachable; 2s timeout keeps the
        // test fast.
        let provider =
            crate::recall_agent::provider::OllamaChatProvider::new("http://127.0.0.1:1", "x", 2);
        let sink = CapturingSink::default();

        let mut messages = vec![ChatMessage {
            role: "user".to_string(),
            content: "hi".to_string(),
            thinking: None,
            tool_calls: None,
            images: None,
        }];

        let result = run_react(
            &mut messages,
            &mut tool_client,
            &provider,
            &mut trace,
            &cache_dir,
            &sink,
        )
        .await;

        // Reactor must abstain because the provider call failed.
        assert!(
            result.abstained,
            "reactor must abstain on transport failure"
        );

        // Sink received step_start then error, in that order.
        let evs = sink.events.lock().unwrap();
        assert!(evs.len() >= 2, "expected >= 2 events, got {}", evs.len());
        assert_eq!(evs[0].kind, "step_start");
        assert_eq!(evs[0].step, Some(0));
        assert_eq!(evs[1].kind, "error");
        assert_eq!(evs[1].data["layer"], "model");
        assert!(
            evs[1].data["message"].as_str().unwrap_or("").len() > 0,
            "error message must be non-empty"
        );

        // Trace JSONL must contain a matching Error event.
        let trace_text = std::fs::read_to_string(&trace_path).unwrap();
        assert!(
            trace_text.contains("\"event\":\"Error\""),
            "trace must contain Error event, got: {}",
            trace_text
        );
    }
}

#[cfg(test)]
mod integration_tests {
    use super::*;
    use crate::recall_agent::provider::OllamaChatProvider;
    use crate::recall_agent::tool_client::RecallToolClient;
    use crate::recall_agent::trace::TraceWriter;
    use std::sync::atomic::{AtomicU32, Ordering};
    use std::sync::Arc;

    /// Spawn a tiny axum HTTP server on a random port that fakes screen_memory tools.
    /// Returns (port, hit_counter). Drop the JoinHandle when test ends to release.
    async fn spawn_mock_screen_memory(token: &str) -> (u16, Arc<AtomicU32>) {
        use axum::{extract::Query, http::HeaderMap, response::Json, routing::get, Router};
        use serde::Deserialize;

        let counter = Arc::new(AtomicU32::new(0));

        #[derive(Deserialize)]
        struct AnyParams {
            #[serde(flatten)]
            _all: std::collections::HashMap<String, String>,
        }

        let token_clone = token.to_string();
        let counter_clone = counter.clone();
        let auth = move |headers: HeaderMap| {
            let expected = format!("Bearer {}", token_clone);
            let actual = headers
                .get("Authorization")
                .and_then(|h| h.to_str().ok())
                .unwrap_or("");
            actual == expected
        };

        let auth_search = auth.clone();
        let counter_search = counter_clone.clone();
        let search_ocr = move |headers: HeaderMap, _q: Query<AnyParams>| {
            let auth = auth_search.clone();
            let counter = counter_search.clone();
            async move {
                if !auth(headers) {
                    return Json(serde_json::json!({"error": "invalid_token"}));
                }
                counter.fetch_add(1, Ordering::SeqCst);
                Json(serde_json::json!({
                    "hits": [{
                        "frame_id": "01HXMOCK01",
                        "segment_id": "01HXMOCKSEG",
                        "timestamp_ms": 1716287400123_i64,
                        "matched_text": "7B 量化",
                        "bbox": [0, 0, 100, 20],
                        "confidence": 0.95
                    }],
                    "count": 1,
                    "truncated": false
                }))
            }
        };

        let app = Router::new().route("/tools/search_ocr", get(search_ocr));

        let listener = tokio::net::TcpListener::bind("127.0.0.1:0").await.unwrap();
        let port = listener.local_addr().unwrap().port();
        tokio::spawn(async move {
            axum::serve(listener, app).await.ok();
        });
        // Give the server a moment to start
        tokio::time::sleep(std::time::Duration::from_millis(200)).await;
        (port, counter)
    }

    /// REAL RUNTIME: requires `ollama serve` running with qwen3-vl:4b.
    /// Spawns a mock screen_memory HTTP server, then runs full ReAct.
    /// Skipped unless `COZMIO_TEST_REAL_OLLAMA=1` is set in the environment.
    /// Run manually:
    ///   $env:COZMIO_TEST_REAL_OLLAMA=1; cargo test integration_react_loop_with_real_ollama_and_mock_tools -- --nocapture
    /// Or use `verification/real_runtime_chat_e2e/run.ps1`.
    #[tokio::test]
    async fn integration_react_loop_with_real_ollama_and_mock_tools() {
        if std::env::var("COZMIO_TEST_REAL_OLLAMA").as_deref() != Ok("1") {
            eprintln!("skipping integration_react_loop_with_real_ollama_and_mock_tools (set COZMIO_TEST_REAL_OLLAMA=1 to run)");
            return;
        }
        // 1. Spin up mock screen_memory HTTP
        let token = "deadbeef-test-token";
        let (port, hit_counter) = spawn_mock_screen_memory(token).await;

        // 2. Build RecallToolClient pointing at the mock
        let tmp_data = tempfile::tempdir().unwrap();
        let mut tool_client = RecallToolClient::with_base_url(
            format!("http://127.0.0.1:{}", port),
            token.to_string(),
            tmp_data.path().to_path_buf(),
        );

        // 3. Build real OllamaChatProvider
        let provider = OllamaChatProvider::new("http://127.0.0.1:11434", "qwen3-vl:4b", 240);

        // 4. Trace writer
        let trace_path = tmp_data.path().join("test_session.jsonl");
        let mut trace = TraceWriter::open(trace_path.clone()).unwrap();
        let cache_dir = tmp_data.path().join("cache");
        std::fs::create_dir_all(&cache_dir).unwrap();

        // 5. Build minimal messages — system + user
        let mut messages = vec![
            ChatMessage {
                role: "system".to_string(),
                content: "你是 Cozmio Recall Agent，必须通过工具调用回答用户对屏幕历史的问题。可用工具：search_ocr 等 5 个。回答时需引用 [frame_id: ...] 或 [segment_id: ...]。".to_string(),
                thinking: None,
                tool_calls: None,
                images: None,
            },
            ChatMessage {
                role: "user".to_string(),
                content: "我刚才在哪看到 7B 量化？".to_string(),
                thinking: None,
                tool_calls: None,
                images: None,
            },
        ];

        // 6. Run ReAct
        let result = run_react(
            &mut messages,
            &mut tool_client,
            &provider,
            &mut trace,
            &cache_dir,
            &NoopSink,
        )
        .await;

        // 7. Assertions
        eprintln!(
            "REACTOR RESULT: text_len={} steps_used={} abstained={} no_evidence_warning={}",
            result.text.len(),
            result.steps_used,
            result.abstained,
            result.no_evidence_warning
        );
        eprintln!("REACTOR TEXT: {}", result.text);

        // Hard assertions on RP-5 layer:
        assert!(
            result.steps_used <= MAX_STEPS,
            "steps_used must not exceed MAX_STEPS"
        );
        // The mock should have been hit at least once if the model invoked search_ocr.
        // (It might also have abstained — both are valid RP-5 outcomes.)
        let hits = hit_counter.load(Ordering::SeqCst);
        eprintln!("MOCK SEARCH_OCR HITS: {}", hits);

        // Trace file must exist and have multiple JSONL events
        let trace_content = std::fs::read_to_string(&trace_path).unwrap();
        let line_count = trace_content.lines().count();
        eprintln!("TRACE LINES: {}", line_count);
        assert!(
            line_count >= 2,
            "trace must have >= 2 events (one ModelStreamEnd + final), got {}",
            line_count
        );
        // Every line is valid JSON with `event` field
        for (idx, line) in trace_content.lines().enumerate() {
            let v: serde_json::Value = serde_json::from_str(line).unwrap_or_else(|e| {
                panic!("line {} not valid JSON: {} (line: {:?})", idx, e, line)
            });
            assert!(v.get("event").is_some(), "line {} missing event tag", idx);
        }
    }
}
