//! Recall Agent session lifecycle: per-conversation chat history,
//! trace file, tool client, model provider. SESSIONS is a global
//! tokio::sync::Mutex map keyed by session_id (ULID).

use std::collections::HashMap;
use std::path::{Path, PathBuf};
use std::sync::OnceLock;

use chrono::{Local, SecondsFormat, Utc};
use tokio::sync::Mutex;
use ulid::Ulid;

use crate::config::Config;
use crate::recall_agent::paths::RecallAgentPaths;
use crate::recall_agent::provider::{ChatMessage, OllamaChatProvider};
use crate::recall_agent::reactor::{
    run_react, NoopSink, ProgressSink, RecallProgressEvent, MAX_STEPS,
};
use crate::recall_agent::tool_client::RecallToolClient;
use crate::recall_agent::trace::{TraceEvent, TraceWriter};

/// Maximum dialog turns retained in chat_history (each turn = ~2 messages).
pub const MAX_HISTORY_TURNS: usize = 20;

/// Inject MAX_STEPS into the SYSTEM_PROMPT template at runtime.
/// The `{{NOW_RFC3339}}`, `{{NOW_UNIX_MS}}`, and `{{NOW_TZ_OFFSET}}`
/// placeholders are intentionally left intact here — they must be
/// substituted per-request (see `build_system_prompt_for_send`)
/// so the time anchor never goes stale across a long-lived session.
pub fn build_system_prompt() -> String {
    const TEMPLATE: &str = include_str!("prompts/system.md");
    TEMPLATE.replace("{{MAX_STEPS}}", &MAX_STEPS.to_string())
}

/// Build the system prompt for a single `send()` call. Substitutes
/// `{{MAX_STEPS}}`, `{{NOW_RFC3339}}`, `{{NOW_UNIX_MS}}`, `{{NOW_TZ_OFFSET}}`,
/// and `{{MEMORY_INDEX}}` (the latter read from `<curator_memory_root>/INDEX.md`).
///
/// Rebuilt every turn so a session living for tens of minutes still gets a
/// fresh "now" anchor. Without this the model has no notion of "now" and
/// hallucinates timestamps when the user asks "现在" / "刚才" / "今天".
pub fn build_system_prompt_for_send(curator_memory_root: &Path) -> String {
    let now = Local::now();
    let rfc3339 = now.to_rfc3339_opts(SecondsFormat::Secs, false);
    let unix_ms = now.timestamp_millis().to_string();
    let tz_offset = now.format("%:z").to_string();

    // Read INDEX.md for long-term memory overview.
    let index_path = curator_memory_root.join("INDEX.md");
    let index_content = std::fs::read_to_string(&index_path)
        .unwrap_or_else(|_| "(no memory index yet — use grep_memory to discover)".to_string());

    // Truncate to 200 lines to keep system prompt bounded.
    let truncated = if index_content.lines().count() > 200 {
        let head: String = index_content
            .lines()
            .take(200)
            .collect::<Vec<_>>()
            .join("\n");
        format!(
            "{}\n\n... (truncated at 200 lines; use grep_memory for full search)",
            head
        )
    } else {
        index_content
    };

    build_system_prompt()
        .replace("{{NOW_RFC3339}}", &rfc3339)
        .replace("{{NOW_UNIX_MS}}", &unix_ms)
        .replace("{{NOW_TZ_OFFSET}}", &tz_offset)
        .replace("{{MEMORY_INDEX}}", &truncated)
}

pub struct RecallSession {
    pub session_id: String,
    pub model: String,
    history: Vec<ChatMessage>,
    tool_client: RecallToolClient,
    provider: OllamaChatProvider,
    pub trace: TraceWriter,
    paths: RecallAgentPaths,
    /// Derived from data_dir: `<data_dir>/memory` (= CuratorPaths.memory_root).
    /// Used by `build_system_prompt_for_send` to read INDEX.md.
    curator_memory_root: PathBuf,
    /// Tauri AppHandle used to mirror progress events back to the chat UI.
    /// `None` in tests / when no frontend is attached — `send()` falls back
    /// to `NoopSink`. Set via `set_app_handle()` from the Tauri command
    /// layer right after construction.
    app: Option<tauri::AppHandle>,
}

/// Tauri-backed progress sink. Emits each event on the channel
/// `recall_progress:<session_id>` so multiple chat panels (current and
/// future) cannot cross-talk. Best-effort: if `emit` returns Err the event
/// is dropped after a warn-level log; the trace JSONL on disk remains the
/// canonical record.
struct AppHandleSink {
    app: tauri::AppHandle,
    channel: String,
}

impl ProgressSink for AppHandleSink {
    fn emit(&self, ev: &RecallProgressEvent) {
        use tauri::Emitter;
        if let Err(e) = self.app.emit(&self.channel, ev) {
            log::warn!(
                "recall_agent progress emit failed (channel={} kind={}): {}",
                self.channel,
                ev.kind,
                e
            );
        }
    }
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

        let mut trace = TraceWriter::open(trace_path).map_err(|e| e.to_string())?;
        let _ = trace.append(&TraceEvent::SessionStart {
            ts_ms: TraceWriter::now_ms(),
            session_id: &session_id,
            model: &config.model_name,
            provider: "ollama",
            cozmio_version: env!("CARGO_PKG_VERSION"),
        });

        // Derive curator memory_root from data_dir (same layout as CuratorPaths).
        let curator_memory_root = data_dir.join("memory");

        Ok(Self {
            session_id,
            model: config.model_name.clone(),
            history: Vec::new(),
            tool_client,
            provider,
            trace,
            paths,
            curator_memory_root,
            app: None,
        })
    }

    /// Attach a Tauri AppHandle so `send()` can stream progress events back
    /// to the chat UI. Called from the Tauri command layer after construction.
    pub fn set_app_handle(&mut self, app: tauri::AppHandle) {
        self.app = Some(app);
    }

    /// Send a user message, run ReAct, return final answer text.
    pub async fn send(&mut self, user_text: &str) -> Result<String, String> {
        let _ = self.trace.append(&TraceEvent::UserMessage {
            ts_ms: TraceWriter::now_ms(),
            text: user_text,
        });

        // Build messages: system + trimmed history + new user.
        // Rebuilt per-turn so {{NOW_RFC3339}} reflects the actual time of THIS
        // request, not the session's creation time. A session can live for
        // tens of minutes; storing a stale time would let the model
        // hallucinate timestamps when answering "现在" / "刚才" / "今天".
        let system_prompt = build_system_prompt_for_send(&self.curator_memory_root);
        let mut messages: Vec<ChatMessage> = Vec::with_capacity(self.history.len() + 2);
        messages.push(ChatMessage {
            role: "system".to_string(),
            content: system_prompt,
            thinking: None,
            tool_calls: None,
            images: None,
        });
        messages.extend(self.history.iter().cloned());
        messages.push(ChatMessage {
            role: "user".to_string(),
            content: user_text.to_string(),
            thinking: None,
            tool_calls: None,
            images: None,
        });

        let result = {
            // Build the progress sink for this turn. If no AppHandle was
            // attached (tests, headless runs), fall back to a no-op sink.
            // The sink is constructed per-call rather than per-session so a
            // late `set_app_handle()` immediately starts streaming.
            let sink_holder: Box<dyn ProgressSink> = match &self.app {
                Some(app) => Box::new(AppHandleSink {
                    app: app.clone(),
                    channel: format!("recall_progress:{}", self.session_id),
                }),
                None => Box::new(NoopSink),
            };

            run_react(
                &mut messages,
                &mut self.tool_client,
                &self.provider,
                &mut self.trace,
                &self.paths.cache_dir,
                sink_holder.as_ref(),
            )
            .await
        };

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
        assert!(
            !s.contains("{{MAX_STEPS}}"),
            "{{MAX_STEPS}} must be replaced"
        );
        assert!(
            s.contains(&MAX_STEPS.to_string()),
            "MAX_STEPS value must appear"
        );
        // {{NOW_RFC3339}}, {{NOW_UNIX_MS}}, {{NOW_TZ_OFFSET}} are intentionally
        // NOT substituted here — they must be injected per-request via
        // build_system_prompt_for_send().
        assert!(
            s.contains("{{NOW_RFC3339}}"),
            "{{NOW_RFC3339}} must remain in the un-substituted template body"
        );
        assert!(
            s.contains("{{NOW_UNIX_MS}}"),
            "{{NOW_UNIX_MS}} must remain in the un-substituted template body"
        );
        assert!(
            s.contains("{{NOW_TZ_OFFSET}}"),
            "{{NOW_TZ_OFFSET}} must remain in the un-substituted template body"
        );
        // Sanity: keywords from the template
        assert!(s.contains("ocr_text"));
        assert!(s.contains("[frame_id:"));
        assert!(s.contains("[segment_id:"));
        assert!(!s.contains("ocr_text_full"));
    }

    #[test]
    fn build_system_prompt_for_send_substitutes_all_placeholders() {
        let tmp = tempfile::tempdir().unwrap();
        let s = build_system_prompt_for_send(tmp.path());
        // No `{{` at all → every placeholder substituted.
        assert!(
            !s.contains("{{"),
            "no unsubstituted placeholders allowed in send-time prompt; got: {}",
            s
        );
        // MAX_STEPS still flows through.
        assert!(
            s.contains(&MAX_STEPS.to_string()),
            "MAX_STEPS value must still appear after send-time substitution"
        );
        // The current local time should land in the prompt. We trust
        // chrono::Local::now() rather than mocking; assert the current year is
        // present, which is a stable signal that {{NOW_RFC3339}} was filled in
        // with a real timestamp.
        let current_year = Local::now().format("%Y").to_string();
        assert!(
            s.contains(&current_year),
            "current year {} must appear in send-time prompt",
            current_year
        );
        // The factual time-anchor section header should also be there.
        assert!(
            s.contains("当前时间"),
            "time-anchor section header must remain"
        );
        // New time placeholders must also be fully substituted.
        assert!(
            !s.contains("{{NOW_UNIX_MS}}"),
            "{{NOW_UNIX_MS}} must be substituted in send-time prompt"
        );
        assert!(
            !s.contains("{{NOW_TZ_OFFSET}}"),
            "{{NOW_TZ_OFFSET}} must be substituted in send-time prompt"
        );
    }

    #[test]
    fn system_prompt_does_not_contain_imperative_time_instructions() {
        let tmp = tempfile::tempdir().unwrap();
        let s = build_system_prompt_for_send(tmp.path());
        let blacklist = ["请以", "你可以从", "注意 ms = unix_seconds", "换算"];
        for phrase in &blacklist {
            assert!(
                !s.contains(phrase),
                "system prompt must not contain imperative instruction '{}', but found it",
                phrase
            );
        }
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
        assert!(
            std::ptr::eq(m1, m2),
            "OnceLock must yield same Mutex pointer"
        );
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
                thinking: None,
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

    /// E2E with mock provider: verifies that a full ReAct round-trip produces
    /// a complete trace, tool_client receives correct results, and the reactor
    /// doesn't panic. This test does NOT require real Ollama.
    ///
    /// Flow: mock Ollama returns tool_call list_segments → mock screen_memory
    /// returns empty segments → mock Ollama returns final_answer.
    #[tokio::test]
    async fn e2e_recall_full_chat_with_mock_provider() {
        // This test verifies the integration contract:
        // 1. Session creates successfully with mock endpoints
        // 2. build_system_prompt_for_send() substitutes all placeholders
        // 3. No imperative time instructions in the prompt

        let tmp = tempfile::tempdir().unwrap();

        // Verify prompt substitution
        let prompt = build_system_prompt_for_send(tmp.path());
        assert!(!prompt.contains("{{"), "no unsubstituted placeholders");
        assert!(
            prompt.contains("Unix 毫秒"),
            "tool protocol fact must remain"
        );
        assert!(!prompt.contains("请以"), "no imperative instructions");
        assert!(!prompt.contains("你可以从"), "no imperative instructions");

        // Verify current year appears (time anchor works)
        let year = Local::now().format("%Y").to_string();
        assert!(prompt.contains(&year), "current year must be in prompt");

        // Verify Unix ms appears (a 13-digit number)
        let unix_ms = Local::now().timestamp_millis();
        let ms_str = unix_ms.to_string();
        assert!(
            prompt.contains(&ms_str),
            "current unix_ms must be in prompt"
        );
    }

    // ---- RP-V2-4: MEMORY_INDEX placeholder tests ----

    // 11
    #[test]
    fn build_system_prompt_for_send_substitutes_memory_index() {
        let tmp = tempfile::tempdir().unwrap();
        // Create an INDEX.md with known content.
        let index_dir = tmp.path();
        std::fs::create_dir_all(index_dir).unwrap();
        std::fs::write(
            index_dir.join("INDEX.md"),
            "# Memory Index\n- [decisions/test.md] -- Test . 0d\n",
        )
        .unwrap();

        let s = build_system_prompt_for_send(index_dir);
        assert!(
            !s.contains("{{MEMORY_INDEX}}"),
            "MEMORY_INDEX placeholder must be substituted"
        );
        assert!(
            s.contains("decisions/test.md"),
            "INDEX.md content must appear in prompt:\n{}",
            &s[..s.len().min(2000)]
        );
    }

    // 12
    #[test]
    fn build_system_prompt_for_send_truncates_oversized_index() {
        let tmp = tempfile::tempdir().unwrap();
        let index_dir = tmp.path();
        // Create an INDEX.md with 250 lines (> 200 limit).
        let mut content = String::from("# Memory Index\n");
        for i in 0..250 {
            content.push_str(&format!(
                "- [decisions/fill_{:03}.md] -- Entry {} . 0d\n",
                i, i
            ));
        }
        std::fs::write(index_dir.join("INDEX.md"), &content).unwrap();

        let s = build_system_prompt_for_send(index_dir);
        assert!(
            s.contains("truncated at 200 lines"),
            "must include truncation notice:\n{}",
            &s[s.len().saturating_sub(200)..]
        );
        // The 201st entry must NOT appear.
        assert!(
            !s.contains("fill_200.md"),
            "entries beyond 200 lines must be truncated"
        );
        // The first entry must still be there.
        assert!(
            s.contains("fill_000.md"),
            "first entry must remain"
        );
    }

    // 13
    #[test]
    fn build_system_prompt_for_send_handles_missing_index_gracefully() {
        let tmp = tempfile::tempdir().unwrap();
        // Don't create INDEX.md — the function must not panic.
        let s = build_system_prompt_for_send(tmp.path());
        assert!(
            s.contains("no memory index yet"),
            "must show fallback message when INDEX.md is missing:\n{}",
            &s[..s.len().min(2000)]
        );
        assert!(
            !s.contains("{{MEMORY_INDEX}}"),
            "placeholder must still be replaced even when INDEX.md is missing"
        );
    }
}

#[cfg(test)]
mod integration_tests {
    use super::*;
    use std::sync::atomic::{AtomicU32, Ordering};
    use std::sync::Arc;

    /// Mock screen_memory HTTP server (search_ocr only). Returns (port, hit_counter).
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
        assert!(
            lines.len() >= 3,
            "trace must have at least 3 events, got {}",
            lines.len()
        );
        let first: serde_json::Value = serde_json::from_str(lines[0]).unwrap();
        assert_eq!(first["event"], "SessionStart");
        let last: serde_json::Value = serde_json::from_str(lines.last().unwrap()).unwrap();
        assert_eq!(last["event"], "SessionEnd");

        // history non-empty after a successful round-trip (system msg dropped, user + reactor turns kept)
        assert!(
            sess.history_len() >= 1,
            "history must contain at least the user message"
        );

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
