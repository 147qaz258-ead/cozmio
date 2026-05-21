//! Recall Agent session lifecycle: per-conversation chat history,
//! trace file, tool client, model provider. SESSIONS is a global
//! tokio::sync::Mutex map keyed by session_id (ULID).

use std::collections::HashMap;
use std::path::Path;
use std::sync::OnceLock;

use chrono::Utc;
use tokio::sync::Mutex;
use ulid::Ulid;

use crate::config::Config;
use crate::recall_agent::paths::RecallAgentPaths;
use crate::recall_agent::provider::{ChatMessage, OllamaChatProvider};
use crate::recall_agent::reactor::{run_react, MAX_STEPS};
use crate::recall_agent::tool_client::RecallToolClient;
use crate::recall_agent::trace::{TraceEvent, TraceWriter};

/// Maximum dialog turns retained in chat_history (each turn = ~2 messages).
pub const MAX_HISTORY_TURNS: usize = 20;

/// Inject MAX_STEPS into the SYSTEM_PROMPT template at runtime.
pub fn build_system_prompt() -> String {
    const TEMPLATE: &str = include_str!("prompts/system.md");
    TEMPLATE.replace("{{MAX_STEPS}}", &MAX_STEPS.to_string())
}

pub struct RecallSession {
    pub session_id: String,
    pub model: String,
    history: Vec<ChatMessage>,
    system_prompt: String,
    tool_client: RecallToolClient,
    provider: OllamaChatProvider,
    pub trace: TraceWriter,
    paths: RecallAgentPaths,
}

impl RecallSession {
    /// Create a new session. Performs an Ollama health check before returning.
    pub async fn new(config: &Config, data_dir: &Path) -> Result<Self, String> {
        let paths = RecallAgentPaths::from_data_dir(data_dir);
        paths.ensure_dirs().map_err(|e| e.to_string())?;

        let session_id = Ulid::new().to_string();
        let today = Utc::now().format("%Y-%m-%d").to_string();
        let trace_path = paths.session_trace_path(&today, &session_id);

        let tool_client = RecallToolClient::new(data_dir)?;
        // 240s: qwen3-vl:4b's thinking phase can exceed 60s; matches RP-4 integration timeout.
        // We deliberately do NOT use config.model_timeout_secs — that value is owned by the
        // main_loop /api/generate path and is independent from the recall agent's /api/chat path.
        let provider = OllamaChatProvider::new(&config.ollama_url, &config.model_name, 240);

        // Health check — fail fast (spec §3.4)
        provider.health_check().await?;

        let system_prompt = build_system_prompt();

        let mut trace = TraceWriter::open(trace_path).map_err(|e| e.to_string())?;
        let _ = trace.append(&TraceEvent::SessionStart {
            ts_ms: TraceWriter::now_ms(),
            session_id: &session_id,
            model: &config.model_name,
            provider: "ollama",
            cozmio_version: env!("CARGO_PKG_VERSION"),
        });

        Ok(Self {
            session_id,
            model: config.model_name.clone(),
            history: Vec::new(),
            system_prompt,
            tool_client,
            provider,
            trace,
            paths,
        })
    }

    /// Send a user message, run ReAct, return final answer text.
    pub async fn send(&mut self, user_text: &str) -> Result<String, String> {
        let _ = self.trace.append(&TraceEvent::UserMessage {
            ts_ms: TraceWriter::now_ms(),
            text: user_text,
        });

        // Build messages: system + trimmed history + new user.
        let mut messages: Vec<ChatMessage> = Vec::with_capacity(self.history.len() + 2);
        messages.push(ChatMessage {
            role: "system".to_string(),
            content: self.system_prompt.clone(),
            tool_calls: None,
            images: None,
        });
        messages.extend(self.history.iter().cloned());
        messages.push(ChatMessage {
            role: "user".to_string(),
            content: user_text.to_string(),
            tool_calls: None,
            images: None,
        });

        let result = run_react(
            &mut messages,
            &mut self.tool_client,
            &self.provider,
            &mut self.trace,
            &self.paths.cache_dir,
        )
        .await;

        // Update history: drop the system message at index 0, keep the rest.
        let new_history: Vec<ChatMessage> = messages.into_iter().skip(1).collect();
        self.history = new_history;

        // Trim to MAX_HISTORY_TURNS (each turn ~= 2 messages, so 40 cap).
        let max_msgs = MAX_HISTORY_TURNS * 2;
        if self.history.len() > max_msgs {
            let drain_count = self.history.len() - max_msgs;
            self.history.drain(0..drain_count);
        }

        Ok(result.text)
    }

    /// Mark this session as ended in the trace.
    pub fn close(&mut self, reason: &str) {
        let _ = self.trace.append(&TraceEvent::SessionEnd {
            ts_ms: TraceWriter::now_ms(),
            end_reason: reason,
        });
    }

    /// Number of messages currently in chat history (excluding system prompt).
    pub fn history_len(&self) -> usize {
        self.history.len()
    }
}

/// Global session store. tokio::sync::Mutex so we can hold across .await.
static SESSIONS: OnceLock<Mutex<HashMap<String, RecallSession>>> = OnceLock::new();

pub fn sessions() -> &'static Mutex<HashMap<String, RecallSession>> {
    SESSIONS.get_or_init(|| Mutex::new(HashMap::new()))
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn build_system_prompt_replaces_placeholder() {
        let s = build_system_prompt();
        assert!(!s.contains("{{MAX_STEPS}}"), "{{MAX_STEPS}} must be replaced");
        assert!(s.contains(&MAX_STEPS.to_string()), "MAX_STEPS value must appear");
        // Sanity: keywords from the template
        assert!(s.contains("ocr_text"));
        assert!(s.contains("[frame_id:"));
        assert!(s.contains("[segment_id:"));
        assert!(!s.contains("ocr_text_full"));
    }

    #[test]
    fn max_history_turns_is_twenty() {
        assert_eq!(MAX_HISTORY_TURNS, 20);
    }

    #[tokio::test]
    async fn sessions_global_is_initialized_once() {
        // Two calls return the same Mutex
        let m1 = sessions();
        let m2 = sessions();
        assert!(std::ptr::eq(m1, m2), "OnceLock must yield same Mutex pointer");
    }

    /// Local helper: simulate a session with N pre-existing history messages.
    /// Verifies the trim logic in send() once we apply it without actually calling ollama.
    #[test]
    fn history_trim_preserves_max_messages() {
        // We don't have a constructor that bypasses ollama, so test the trim
        // logic in isolation: simulate the same Vec<ChatMessage> drain that
        // RecallSession::send applies.
        let mut history: Vec<ChatMessage> = (0..50)
            .map(|i| ChatMessage {
                role: "user".to_string(),
                content: format!("msg {}", i),
                tool_calls: None,
                images: None,
            })
            .collect();
        let max_msgs = MAX_HISTORY_TURNS * 2;
        if history.len() > max_msgs {
            let drain_count = history.len() - max_msgs;
            history.drain(0..drain_count);
        }
        assert_eq!(history.len(), max_msgs, "trimmed to exactly {}", max_msgs);
        // Oldest message should now be msg 10 (50 - 40 = 10)
        assert_eq!(history[0].content, "msg 10");
        // Newest preserved
        assert_eq!(history[max_msgs - 1].content, "msg 49");
    }
}

#[cfg(test)]
mod integration_tests {
    use super::*;
    use std::sync::atomic::{AtomicU32, Ordering};
    use std::sync::Arc;

    /// Mock screen_memory HTTP server (search_ocr only). Returns (port, hit_counter).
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
        let app = Router::new().route(
            "/tools/search_ocr",
            get(move |headers: HeaderMap, _q: Query<AnyParams>| {
                let token_clone = token_clone.clone();
                let counter_clone = counter_clone.clone();
                async move {
                    let actual = headers
                        .get("Authorization")
                        .and_then(|h| h.to_str().ok())
                        .unwrap_or("");
                    if actual != format!("Bearer {}", token_clone) {
                        return Json(serde_json::json!({"error": "invalid_token"}));
                    }
                    counter_clone.fetch_add(1, Ordering::SeqCst);
                    Json(serde_json::json!({
                        "hits": [{
                            "frame_id": "01HXMOCK01",
                            "segment_id": "01HXMOCKSEG",
                            "timestamp_ms": 1716287400123_i64,
                            "matched_text": "7B 量化",
                            "bbox": [0,0,100,20],
                            "confidence": 0.95
                        }],
                        "count": 1, "truncated": false
                    }))
                }
            }),
        );

        let listener = tokio::net::TcpListener::bind("127.0.0.1:0").await.unwrap();
        let port = listener.local_addr().unwrap().port();
        tokio::spawn(async move {
            axum::serve(listener, app).await.ok();
        });
        tokio::time::sleep(std::time::Duration::from_millis(200)).await;
        (port, counter)
    }

    /// Write fake api_token + api_endpoint files into <data_dir>/cozmio/.
    fn prep_data_dir(data_dir: &Path, token: &str, port: u16) {
        let cd = data_dir.join("cozmio");
        std::fs::create_dir_all(&cd).unwrap();
        std::fs::write(cd.join("api_token"), token).unwrap();
        std::fs::write(cd.join("api_endpoint"), format!("127.0.0.1:{}", port)).unwrap();
    }

    /// REAL RUNTIME: full session.send() round-trip with real Ollama + mock tools.
    #[tokio::test]
    #[ignore]
    async fn integration_session_send_creates_trace_and_runs_react() {
        use crate::config::Config;

        let token = "deadbeef-session-test";
        let (port, hits) = spawn_mock_screen_memory(token).await;

        let tmp = tempfile::tempdir().unwrap();
        prep_data_dir(tmp.path(), token, port);

        // Use qwen2.5:0.5b for integration tests — fast (<5s per call) and proven
        // to emit tool_calls reliably. qwen3-vl:4b's thinking phase exceeds 240s
        // on CPU-only hardware. Production sessions use config.model_name.
        let config = Config {
            ollama_url: "http://127.0.0.1:11434".to_string(),
            model_name: "qwen2.5:0.5b".to_string(),
            ..Config::default()
        };

        let mut sess = RecallSession::new(&config, tmp.path())
            .await
            .expect("session creation must succeed against running ollama");

        let session_id_copy = sess.session_id.clone();
        eprintln!("SESSION_ID: {}", session_id_copy);

        let answer = sess
            .send("我刚才在哪看到 7B 量化？")
            .await
            .expect("send must return Ok with model answer");
        eprintln!("SESSION ANSWER: {}", answer);
        eprintln!("SEARCH_OCR HITS: {}", hits.load(Ordering::SeqCst));
        eprintln!("HISTORY LEN: {}", sess.history_len());

        sess.close("test_complete");

        // Trace must exist with >= SessionStart + UserMessage + something + SessionEnd
        let today = Utc::now().format("%Y-%m-%d").to_string();
        let trace_path = sess.paths.session_trace_path(&today, &session_id_copy);
        let content = std::fs::read_to_string(&trace_path).unwrap();
        let lines: Vec<_> = content.lines().collect();
        eprintln!("TRACE LINES: {}", lines.len());
        assert!(lines.len() >= 3, "trace must have at least 3 events, got {}", lines.len());
        let first: serde_json::Value = serde_json::from_str(lines[0]).unwrap();
        assert_eq!(first["event"], "SessionStart");
        let last: serde_json::Value = serde_json::from_str(lines.last().unwrap()).unwrap();
        assert_eq!(last["event"], "SessionEnd");

        // history non-empty after a successful round-trip (system msg dropped, user + reactor turns kept)
        assert!(sess.history_len() >= 1, "history must contain at least the user message");

        // HARD: real happy path must be exercised — model must invoke search_ocr at least once
        let hit_count = hits.load(Ordering::SeqCst);
        assert!(
            hit_count >= 1,
            "real happy-path required: model must invoke search_ocr at least once via real Ollama → mock screen_memory. Got {} hits.",
            hit_count
        );

        // HARD: trace must contain at least one ToolCall + ToolResult event pair
        let has_tool_call = lines.iter().any(|l| l.contains("\"event\":\"ToolCall\""));
        let has_tool_result = lines.iter().any(|l| l.contains("\"event\":\"ToolResult\""));
        assert!(
            has_tool_call && has_tool_result,
            "trace must contain ToolCall AND ToolResult events to prove real ReAct round-trip"
        );
    }
}
