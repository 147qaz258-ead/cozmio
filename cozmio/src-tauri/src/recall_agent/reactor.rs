//! ReAct loop for Recall Agent.
//!
//! Drives a multi-turn dialog with the model: the model emits tool_calls,
//! the reactor invokes the tool_client, feeds the tool result back, and
//! repeats until the model emits a final answer or the step budget is hit.

use std::path::Path;

use base64::Engine;

use crate::recall_agent::provider::{
    recall_tool_specs, ChatMessage, OllamaChatProvider, ToolCallRequest,
};
use crate::recall_agent::tool_client::RecallToolClient;
use crate::recall_agent::trace::{TraceEvent, TraceWriter};

/// Maximum tool-call steps per user question. Exposed publicly so SYSTEM_PROMPT
/// in RP-7 can inject this as `{{MAX_STEPS}}`.
pub const MAX_STEPS: u32 = 8;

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
pub async fn run_react(
    messages: &mut Vec<ChatMessage>,
    tool_client: &mut RecallToolClient,
    provider: &OllamaChatProvider,
    trace: &mut TraceWriter,
    cache_dir: &Path,
) -> ReactorResult {
    let tools = recall_tool_specs();
    let mut step: u32 = 0;

    loop {
        if step >= MAX_STEPS {
            let _ = trace.append(&TraceEvent::Abstain {
                ts_ms: TraceWriter::now_ms(),
                reason: "max_steps_exceeded",
            });
            return ReactorResult {
                text: format!(
                    "已达到工具调用上限（{}步），无法得出完整结论。\n以下是目前已知信息……",
                    MAX_STEPS
                ),
                no_evidence_warning: false,
                abstained: true,
                steps_used: step,
            };
        }

        let chat_result = match provider.chat(messages, &tools).await {
            Ok(r) => r,
            Err(e) => {
                let _ = trace.append(&TraceEvent::Error {
                    ts_ms: TraceWriter::now_ms(),
                    layer: "model",
                    message: &e,
                });
                return ReactorResult {
                    text: format!("模型调用失败: {}", e),
                    no_evidence_warning: false,
                    abstained: true,
                    steps_used: step,
                };
            }
        };

        let _ = trace.append(&TraceEvent::ModelStreamEnd {
            ts_ms: TraceWriter::now_ms(),
            step,
            full_response: &chat_result.content,
            finish_reason: &chat_result.finish_reason,
            prompt_tokens: chat_result.prompt_tokens,
            completion_tokens: chat_result.completion_tokens,
        });

        if !chat_result.tool_calls.is_empty() {
            // Execute every tool call from this step before the next chat.
            let tool_calls_snapshot: Vec<ToolCallRequest> = chat_result.tool_calls.clone();

            for tc in &tool_calls_snapshot {
                let tool_name = tc.function.name.clone();
                let args = tc.function.arguments.clone();

                let _ = trace.append(&TraceEvent::ToolCall {
                    ts_ms: TraceWriter::now_ms(),
                    step,
                    tool_name: &tool_name,
                    arguments: &args,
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

                let _ = trace.append(&TraceEvent::ToolResult {
                    ts_ms: TraceWriter::now_ms(),
                    step,
                    tool_name: &tool_name,
                    ok: tool_resp.ok,
                    result: &result_val,
                    error: tool_resp.error.as_deref(),
                    duration_ms: tool_resp.duration_ms,
                    retry_count: tool_resp.retry_count,
                });

                // Push assistant message with the tool_call, then tool result.
                messages.push(ChatMessage {
                    role: "assistant".to_string(),
                    content: String::new(),
                    tool_calls: Some(vec![tc.clone()]),
                    images: None,
                });
                messages.push(ChatMessage {
                    role: "tool".to_string(),
                    content: serde_json::to_string(&result_val).unwrap_or_default(),
                    tool_calls: None,
                    images: None,
                });
            }
            step += 1;
            continue;
        }

        // Final answer.
        let raw_text = chat_result.content.clone();
        let evidence_refs = extract_evidence_refs(&raw_text);
        let no_evidence_warning = evidence_refs.is_empty() && !raw_text.trim().is_empty();
        let final_text = if no_evidence_warning {
            format!("⚠️ 此回答缺少屏幕证据引用，可能不可靠\n\n{}", raw_text)
        } else {
            raw_text
        };

        let _ = trace.append(&TraceEvent::AgentResponse {
            ts_ms: TraceWriter::now_ms(),
            text: &final_text,
            evidence_refs: &evidence_refs,
            no_evidence_warning,
        });

        return ReactorResult {
            text: final_text,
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
        use axum::{
            extract::Query,
            http::HeaderMap,
            response::Json,
            routing::get,
            Router,
        };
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
    #[tokio::test]
    #[ignore]
    async fn integration_react_loop_with_real_ollama_and_mock_tools() {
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
                tool_calls: None,
                images: None,
            },
            ChatMessage {
                role: "user".to_string(),
                content: "我刚才在哪看到 7B 量化？".to_string(),
                tool_calls: None,
                images: None,
            },
        ];

        // 6. Run ReAct
        let result = run_react(&mut messages, &mut tool_client, &provider, &mut trace, &cache_dir).await;

        // 7. Assertions
        eprintln!("REACTOR RESULT: text_len={} steps_used={} abstained={} no_evidence_warning={}",
            result.text.len(), result.steps_used, result.abstained, result.no_evidence_warning);
        eprintln!("REACTOR TEXT: {}", result.text);

        // Hard assertions on RP-5 layer:
        assert!(result.steps_used <= MAX_STEPS, "steps_used must not exceed MAX_STEPS");
        // The mock should have been hit at least once if the model invoked search_ocr.
        // (It might also have abstained — both are valid RP-5 outcomes.)
        let hits = hit_counter.load(Ordering::SeqCst);
        eprintln!("MOCK SEARCH_OCR HITS: {}", hits);

        // Trace file must exist and have multiple JSONL events
        let trace_content = std::fs::read_to_string(&trace_path).unwrap();
        let line_count = trace_content.lines().count();
        eprintln!("TRACE LINES: {}", line_count);
        assert!(line_count >= 2, "trace must have >= 2 events (one ModelStreamEnd + final), got {}", line_count);
        // Every line is valid JSON with `event` field
        for (idx, line) in trace_content.lines().enumerate() {
            let v: serde_json::Value = serde_json::from_str(line)
                .unwrap_or_else(|e| panic!("line {} not valid JSON: {} (line: {:?})", idx, e, line));
            assert!(v.get("event").is_some(), "line {} missing event tag", idx);
        }
    }
}
