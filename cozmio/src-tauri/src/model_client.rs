#[cfg(test)]
use regex::Regex;
use reqwest::blocking::Client;
use serde::{Deserialize, Serialize};
use std::collections::VecDeque;
use std::sync::atomic::{AtomicU64, Ordering};
use std::sync::{Condvar, Mutex, OnceLock};

use crate::config::Config;
use crate::window_monitor::WindowSnapshot;

/// Legacy parsed model output modes, retained only for tests.
#[cfg(test)]
#[derive(Debug, Clone, Copy, PartialEq, Eq, Serialize, Deserialize)]
pub enum InterventionMode {
    Continue,
    Abstain,
}

#[cfg(test)]
impl std::fmt::Display for InterventionMode {
    fn fmt(&self, f: &mut std::fmt::Formatter<'_>) -> std::fmt::Result {
        match self {
            InterventionMode::Continue => write!(f, "CONTINUE"),
            InterventionMode::Abstain => write!(f, "ABSTAIN"),
        }
    }
}

/// Legacy parsed model output, retained only for tests.
#[cfg(test)]
#[derive(Debug, Clone)]
pub struct ModelOutput {
    pub mode: InterventionMode,
    pub reason: String,
    /// What the agent will do if user confirms. Only set for CONTINUE.
    pub user_how: Option<String>,
}

/// Raw model output with metadata - model output is preserved as-is without parsing
#[derive(Debug, Clone)]
pub struct ModelRawOutput {
    /// The raw text output from the model - natural language, not parsed
    pub raw_text: String,
    /// Unique ID for this call, used for tracing
    pub trace_id: String,
    /// The actual model name used (config name or fallback)
    pub model_name: String,
    /// Source window title
    pub source_window: String,
    /// The exact prompt text sent to the model
    pub prompt_text: String,
    /// When the screenshot was captured (Unix timestamp)
    pub captured_at: i64,
    /// When the API call started (Unix timestamp)
    pub call_started_at: i64,
    /// How long the API call took (milliseconds)
    pub call_duration_ms: u64,
}

/// Model client for calling Ollama API
pub struct ModelClient {
    config: Config,
}

/// Log model call diagnostics to action_log.jsonl for long-term tracking.
fn log_model_call_diagnostics(
    request_source: &str,
    model_name: &str,
    has_image: bool,
    call_duration_ms: u64,
    http_status: Option<u16>,
    transport_error: Option<&str>,
) {
    let record = crate::logging::ActionRecord {
        timestamp: chrono::Utc::now().timestamp(),
        trace_id: None,
        session_id: None,
        window_title: String::new(),
        judgment: "model_call_diagnostics".to_string(),
        model_text: String::new(),
        status_label: if transport_error.is_some() || http_status.is_some_and(|s| s >= 400) {
            "DIAG_ERROR".to_string()
        } else {
            "DIAG_OK".to_string()
        },
        confidence_score: 0.0,
        grounds: String::new(),
        system_action: "model_call".to_string(),
        content_text: None,
        result_text: None,
        error_text: transport_error.map(|s| s.to_string()),
        user_feedback: None,
        model_name: Some(model_name.to_string()),
        captured_at: None,
        call_started_at: None,
        call_duration_ms: Some(call_duration_ms),
        request_source: Some(request_source.to_string()),
        has_image: Some(has_image),
        http_status,
        transport_error: transport_error.map(|s| s.to_string()),
    };
    let logger = crate::logging::ActionLogger::new();
    if let Err(e) = logger.log(record) {
        log::warn!("[MODEL_DIAG] Failed to log diagnostics: {}", e);
    }
}

#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum ModelRequestPriority {
    High,
    Medium,
    Low,
}

impl ModelRequestPriority {
    fn rank(self) -> u8 {
        match self {
            ModelRequestPriority::High => 3,
            ModelRequestPriority::Medium => 2,
            ModelRequestPriority::Low => 1,
        }
    }
}

#[derive(Debug, Clone, Copy)]
struct ModelRequestClass {
    source: &'static str,
    priority: ModelRequestPriority,
    allow_wait: bool,
}

impl ModelRequestClass {
    fn describe(self) -> String {
        format!(
            "source={} priority={:?} allow_wait={}",
            self.source, self.priority, self.allow_wait
        )
    }
}

#[derive(Debug, Clone)]
struct ActiveModelCall {
    ticket_id: u64,
    source: &'static str,
    priority: ModelRequestPriority,
    started_at_unix: i64,
}

#[derive(Debug, Clone, Copy)]
struct QueuedModelCall {
    ticket_id: u64,
    source: &'static str,
    priority: ModelRequestPriority,
    allow_wait: bool,
    enqueued_at_unix: i64,
}

struct CoordinatorState {
    active: Option<ActiveModelCall>,
    queue: VecDeque<QueuedModelCall>,
}

struct ModelCallCoordinator {
    state: Mutex<CoordinatorState>,
    wake: Condvar,
    next_ticket_id: AtomicU64,
}

impl ModelCallCoordinator {
    fn new() -> Self {
        Self {
            state: Mutex::new(CoordinatorState {
                active: None,
                queue: VecDeque::new(),
            }),
            wake: Condvar::new(),
            next_ticket_id: AtomicU64::new(1),
        }
    }

    fn acquire(&self, class: ModelRequestClass) -> Result<ModelCallPermit<'_>, String> {
        let ticket_id = self.next_ticket_id.fetch_add(1, Ordering::Relaxed);
        let queued = QueuedModelCall {
            ticket_id,
            source: class.source,
            priority: class.priority,
            allow_wait: class.allow_wait,
            enqueued_at_unix: chrono::Utc::now().timestamp(),
        };
        let mut guard = self
            .state
            .lock()
            .map_err(|_| "model call coordinator lock poisoned".to_string())?;

        if !class.allow_wait && (guard.active.is_some() || !guard.queue.is_empty()) {
            let active_text = guard.active.as_ref().map(|active| {
                format!(
                    "当前 {} 优先级 {:?} 已运行 {} 秒",
                    active.source,
                    active.priority,
                    chrono::Utc::now()
                        .timestamp()
                        .saturating_sub(active.started_at_unix)
                )
            });
            return Err(format!(
                "模型调用繁忙：{}；跳过 {}",
                active_text.unwrap_or_else(|| "队列中已有更早请求".to_string()),
                class.describe()
            ));
        }

        insert_queued_call(&mut guard.queue, queued);

        loop {
            let can_run_now = guard.active.is_none()
                && guard
                    .queue
                    .front()
                    .is_some_and(|front| front.ticket_id == ticket_id);
            if can_run_now {
                let granted = guard.queue.pop_front().expect("front exists when granting");
                guard.active = Some(ActiveModelCall {
                    ticket_id: granted.ticket_id,
                    source: granted.source,
                    priority: granted.priority,
                    started_at_unix: chrono::Utc::now().timestamp(),
                });
                return Ok(ModelCallPermit {
                    coordinator: self,
                    ticket_id,
                });
            }

            guard = self
                .wake
                .wait(guard)
                .map_err(|_| "model call coordinator wait poisoned".to_string())?;
        }
    }

    fn release(&self, ticket_id: u64) {
        if let Ok(mut guard) = self.state.lock() {
            if guard
                .active
                .as_ref()
                .is_some_and(|active| active.ticket_id == ticket_id)
            {
                guard.active = None;
                self.wake.notify_all();
            }
        }
    }
}

fn insert_queued_call(queue: &mut VecDeque<QueuedModelCall>, call: QueuedModelCall) {
    let insert_at = queue
        .iter()
        .position(|existing| existing.priority.rank() < call.priority.rank())
        .unwrap_or(queue.len());
    queue.insert(insert_at, call);
}

struct ModelCallPermit<'a> {
    coordinator: &'a ModelCallCoordinator,
    ticket_id: u64,
}

impl Drop for ModelCallPermit<'_> {
    fn drop(&mut self) {
        self.coordinator.release(self.ticket_id);
    }
}

fn model_call_coordinator() -> &'static ModelCallCoordinator {
    static COORDINATOR: OnceLock<ModelCallCoordinator> = OnceLock::new();
    COORDINATOR.get_or_init(ModelCallCoordinator::new)
}

fn classify_request_source(request_source: &str, has_image: bool) -> ModelRequestClass {
    match request_source {
        "main_loop" => ModelRequestClass {
            source: "main_loop",
            priority: ModelRequestPriority::High,
            allow_wait: true,
        },
        "chat_with_memory" => ModelRequestClass {
            source: "chat_with_memory",
            priority: ModelRequestPriority::Medium,
            allow_wait: true,
        },
        "memory_consolidation" | "memory_compaction" | "daily_dream" => ModelRequestClass {
            source: if request_source == "memory_consolidation" {
                "memory_consolidation"
            } else if request_source == "memory_compaction" {
                "memory_compaction"
            } else {
                "daily_dream"
            },
            priority: ModelRequestPriority::Low,
            allow_wait: true,
        },
        _ => ModelRequestClass {
            source: if has_image {
                "vision_request"
            } else {
                "text_request"
            },
            priority: if has_image {
                ModelRequestPriority::High
            } else {
                ModelRequestPriority::Medium
            },
            allow_wait: true,
        },
    }
}

impl ModelClient {
    /// Returns the model name to use for consolidation (text-only prompts).
    /// Falls back to the user's configured model_name — never a hidden hardcoded model.
    pub fn consolidation_model_name(&self) -> &str {
        self.config
            .consolidation_model_name
            .as_deref()
            .unwrap_or(&self.config.model_name)
    }
}
#[derive(Serialize)]
struct OllamaRequest {
    model: String,
    prompt: String,
    images: Vec<String>,
    stream: bool,
}

/// Response from Ollama API
#[derive(Deserialize)]
struct OllamaResponse {
    response: String,
}

impl ModelClient {
    /// Create a new ModelClient with the given configuration
    pub fn new(config: Config) -> Self {
        ModelClient { config }
    }

    fn build_http_client(timeout_secs: u64) -> Client {
        Client::builder()
            .timeout(std::time::Duration::from_secs(timeout_secs.max(5)))
            .build()
            .expect("Failed to build HTTP client")
    }

    /// Call the model with a window snapshot - returns raw output without parsing
    pub fn call_raw(
        &self,
        snapshot: &WindowSnapshot,
        process_context: &crate::window_monitor::ProcessContext,
    ) -> Result<ModelRawOutput, String> {
        self.call_raw_with_context(snapshot, process_context, None)
    }

    /// Call the model with a window snapshot and compact local context.
    pub fn call_raw_with_context(
        &self,
        snapshot: &WindowSnapshot,
        process_context: &crate::window_monitor::ProcessContext,
        popup_context: Option<&str>,
    ) -> Result<ModelRawOutput, String> {
        self.call_raw_with_context_from(snapshot, process_context, popup_context, "unknown")
    }

    /// Call the model with a window snapshot, compact local context, and caller source tag.
    pub fn call_raw_with_context_from(
        &self,
        snapshot: &WindowSnapshot,
        process_context: &crate::window_monitor::ProcessContext,
        popup_context: Option<&str>,
        request_source: &str,
    ) -> Result<ModelRawOutput, String> {
        let prompt = self.build_prompt_with_context(snapshot, Some(process_context), popup_context);
        let call_started_at = chrono::Utc::now().timestamp();
        let (response_text, model_name, call_duration_ms) =
            self.send_request_timed_from(&prompt, &snapshot.screenshot_base64, request_source)?;
        Ok(ModelRawOutput {
            raw_text: response_text,
            trace_id: crate::types::TraceId::new().0,
            model_name,
            source_window: snapshot.window_info.title.clone(),
            prompt_text: prompt,
            captured_at: snapshot.timestamp,
            call_started_at,
            call_duration_ms,
        })
    }

    /// Call the model with a window snapshot (legacy test helper - returns parsed ModelOutput).
    #[cfg(test)]
    pub fn call(
        &self,
        snapshot: &WindowSnapshot,
        process_context: &crate::window_monitor::ProcessContext,
    ) -> Result<ModelOutput, String> {
        let prompt = self.build_prompt_with_context(snapshot, Some(process_context), None);
        let response = self.send_request(&prompt, &snapshot.screenshot_base64)?;
        self.parse_response(&response)
    }

    /// Build a prompt from the window snapshot
    fn build_prompt(&self, snapshot: &WindowSnapshot) -> String {
        self.build_prompt_with_context(snapshot, None, None)
    }

    fn build_prompt_with_context(
        &self,
        snapshot: &WindowSnapshot,
        process_context: Option<&crate::window_monitor::ProcessContext>,
        popup_context: Option<&str>,
    ) -> String {
        let window = &snapshot.window_info;
        let process_context_block = process_context
            .map(|context| {
                let stay_duration = crate::window_monitor::format_stay_duration_for_model(
                    context.stay_duration_seconds,
                );
                format!(
                    "process_context_facts: stay_duration_seconds={}, switches_last_minute={}",
                    stay_duration, context.switches_in_last_minute
                )
            })
            .unwrap_or_else(|| String::from("process_context_facts: unavailable"));
        let popup_context_block = popup_context
            .map(str::trim)
            .filter(|context| !context.is_empty())
            .unwrap_or("observer_runtime_surface: unavailable");

        format!(
            r#"你是 Cozmio 的桌面观察助手。

你的输出会被原样交给桌面端展示。
代码只提供事实材料。你可以提出解释，但解释必须作为“可能”而不是事实。

你这一轮的角色只负责运行时观察。长期记忆 consolidation、历史压缩、
daily dream、hot context 改写都不是你的活。系统材料里出现 recalled memories、
recent feedback 或 hot stable context，它们只是可核对的事实来源，
不是要你顺手改写的对象。

请把下面的系统材料当作事实输入，不要当成用户意图、任务阶段或项目结论。
是否说话、说什么、说多少，由你基于截图和事实材料自行判断。
不要为了迎合上下文而编造屏幕上或材料中没有出现的内容。

像一个在场同事那样思考一次：
1. 屏幕上现在是什么？（界面、内容、最近变化）
2. 这些事实可能意味着什么？看不出来就不要猜。
3. 是否有一个可确认的下一步选择。

你只能根据可见事实提出一个可确认的下一步。看不出就不要猜。
请用一两句自然语言说出来，具体、用户能直接读懂。

desktop_tools:
- request_user_attention(message): 只有在以下条件同时满足时才调用：
  1. 有具体事实证据；
  2. 这件事可能需要用户确认或处理；
  3. 你能用一句话给出下一步选择。
  不满足就只写普通观察，不打断。
  如果调用工具，message 必须包含“观察到的事实 + 建议用户确认的下一步”，不要写内部字段名。

工具调用传输格式:
<cozmio_tool_call>{{"tool":"request_user_attention","message":"给用户看的内容"}}</cozmio_tool_call>

如果不需要打断用户，只输出普通观察文字。普通文字会显示在 Cozmio 工作台
并记录为事实经历，不会弹窗。
如果需要确认用户，在描述之后追加工具调用。工具调用只是确认请求，不替代普通文字。

窗口标题: {}
进程名: {}

{}

observer_runtime_surface:
{}
"#,
            window.title, window.process_name, process_context_block, popup_context_block
        )
    }

    /// Send request to Ollama API for legacy parsed-output tests.
    #[cfg(test)]
    fn send_request(&self, prompt: &str, image_base64: &str) -> Result<String, String> {
        let client = Self::build_http_client(self.config.model_timeout_secs);
        let url = format!("{}/api/generate", self.config.ollama_url);

        let request = OllamaRequest {
            model: self.config.model_name.clone(),
            prompt: prompt.to_string(),
            images: vec![image_base64.to_string()],
            stream: false,
        };

        let response = client
            .post(&url)
            .json(&request)
            .send()
            .map_err(|e| format!("HTTP request failed: {}", e))?;

        if !response.status().is_success() {
            return Err(format!(
                "Ollama API error for configured model '{}': {}",
                self.config.model_name,
                response.status()
            ));
        }

        let ollama_resp: OllamaResponse = response
            .json()
            .map_err(|e| format!("Failed to parse response: {}", e))?;

        Ok(ollama_resp.response)
    }

    /// Send request and return (response_text, model_name, call_duration_ms)
    /// Retries up to 3 times on connection errors with exponential backoff (2s, 4s, 8s).
    fn send_request_timed(
        &self,
        prompt: &str,
        image_base64: &str,
    ) -> Result<(String, String, u64), String> {
        self.send_request_timed_from(prompt, image_base64, "unknown")
    }

    /// Send request with caller source tag and log diagnostics to action_log.jsonl.
    fn send_request_timed_from(
        &self,
        prompt: &str,
        image_base64: &str,
        request_source: &str,
    ) -> Result<(String, String, u64), String> {
        log::info!(
            "[MODEL_CLIENT] send_request_timed_from source={} (retry-enabled-v2)",
            request_source
        );
        let _permit =
            model_call_coordinator().acquire(classify_request_source(request_source, true))?;
        let max_retries = 3;
        let url = format!("{}/api/generate", self.config.ollama_url);

        let request = OllamaRequest {
            model: self.config.model_name.clone(),
            prompt: prompt.to_string(),
            images: vec![image_base64.to_string()],
            stream: false,
        };

        let start = std::time::Instant::now();
        let mut last_err = String::new();

        for attempt in 0..=max_retries {
            if attempt > 0 {
                let backoff = std::time::Duration::from_secs(2u64.pow(attempt as u32));
                log::warn!(
                    "[MODEL_CLIENT] Retry {}/{} after {}s backoff",
                    attempt,
                    max_retries,
                    backoff.as_secs()
                );
                std::thread::sleep(backoff);
            }

            let client = Self::build_http_client(self.config.model_timeout_secs);
            match client.post(&url).json(&request).send() {
                Ok(response) => {
                    let call_duration_ms = start.elapsed().as_millis() as u64;

                    if !response.status().is_success() {
                        let status_code = response.status().as_u16();
                        let err_msg = format!(
                            "Ollama API error for configured model '{}': {}",
                            self.config.model_name,
                            response.status()
                        );
                        log_model_call_diagnostics(
                            request_source,
                            &self.config.model_name,
                            !image_base64.is_empty(),
                            call_duration_ms,
                            Some(status_code),
                            None,
                        );
                        return Err(err_msg);
                    }

                    let ollama_resp: OllamaResponse = response
                        .json()
                        .map_err(|e| format!("Failed to parse response: {}", e))?;

                    log_model_call_diagnostics(
                        request_source,
                        &self.config.model_name,
                        !image_base64.is_empty(),
                        call_duration_ms,
                        None,
                        None,
                    );
                    return Ok((
                        ollama_resp.response,
                        self.config.model_name.clone(),
                        call_duration_ms,
                    ));
                }
                Err(e) => {
                    last_err = format!("HTTP request failed: {}", e);
                    log::warn!(
                        "[MODEL_CLIENT] Attempt {} failed: {}",
                        attempt + 1,
                        last_err
                    );
                }
            }
        }

        log_model_call_diagnostics(
            request_source,
            &self.config.model_name,
            !image_base64.is_empty(),
            start.elapsed().as_millis() as u64,
            None,
            Some(&last_err),
        );
        Err(last_err)
    }

    pub fn send_text_request_timed(
        &self,
        prompt: &str,
        model_name: &str,
    ) -> Result<(String, String, u64), String> {
        self.send_text_request_timed_from(prompt, model_name, "unknown")
    }

    /// Send text-only request with caller source tag and diagnostics logging.
    pub fn send_text_request_timed_from(
        &self,
        prompt: &str,
        model_name: &str,
        request_source: &str,
    ) -> Result<(String, String, u64), String> {
        let _permit =
            model_call_coordinator().acquire(classify_request_source(request_source, false))?;
        let client = Self::build_http_client(self.config.text_model_timeout_secs);
        let url = format!("{}/api/generate", self.config.ollama_url);

        let request = OllamaRequest {
            model: model_name.to_string(),
            prompt: prompt.to_string(),
            images: vec![],
            stream: false,
        };

        let start = std::time::Instant::now();
        let response = match client.post(&url).json(&request).send() {
            Ok(r) => r,
            Err(e) => {
                let err_msg = format!("HTTP request failed: {}", e);
                log_model_call_diagnostics(
                    request_source,
                    model_name,
                    false,
                    start.elapsed().as_millis() as u64,
                    None,
                    Some(&err_msg),
                );
                return Err(err_msg);
            }
        };
        let call_duration_ms = start.elapsed().as_millis() as u64;

        if !response.status().is_success() {
            let status_code = response.status().as_u16();
            let err_msg = format!(
                "Ollama API error for configured model '{}': {}",
                model_name,
                response.status()
            );
            log_model_call_diagnostics(
                request_source,
                model_name,
                false,
                call_duration_ms,
                Some(status_code),
                None,
            );
            return Err(err_msg);
        }

        let ollama_resp: OllamaResponse = response
            .json()
            .map_err(|e| format!("Failed to parse response: {}", e))?;

        log_model_call_diagnostics(
            request_source,
            model_name,
            false,
            call_duration_ms,
            None,
            None,
        );

        Ok((
            ollama_resp.response,
            model_name.to_string(),
            call_duration_ms,
        ))
    }

    /// Call consolidation model with text-only prompt, returning raw text response
    pub fn call_consolidation_model(&self, prompt: &str) -> Result<(String, String, u64), String> {
        self.call_consolidation_model_from(prompt, "unknown")
    }

    /// Call consolidation model with caller source tag and diagnostics logging.
    pub fn call_consolidation_model_from(
        &self,
        prompt: &str,
        request_source: &str,
    ) -> Result<(String, String, u64), String> {
        self.send_text_request_timed_from(prompt, self.consolidation_model_name(), request_source)
    }

    /// Lenient response parser for test compatibility.
    /// MODE/REASON/USER_HOW are optional; natural-language output is accepted.
    /// If no MODE line is found, defaults to Continue (agent assumes it should observe).
    /// If no REASON line is found, the entire trimmed output is used as reason.
    #[cfg(test)]
    fn parse_response(&self, response: &str) -> Result<ModelOutput, String> {
        let trimmed = response.trim();

        let mode_re = Regex::new(r"(?i)MODE:\s*(CONTINUE|ABSTAIN)").unwrap();
        let reason_re = Regex::new(r"(?i)REASON:\s*(.+)").unwrap();
        let user_how_re = Regex::new(r"(?i)USER_HOW:\s*(.+)").unwrap();

        let mode = mode_re
            .captures(trimmed)
            .map(|cap| cap.get(1).unwrap().as_str().to_uppercase())
            .map(|s| {
                if s == "CONTINUE" {
                    InterventionMode::Continue
                } else {
                    InterventionMode::Abstain
                }
            })
            .unwrap_or(InterventionMode::Continue);

        let reason = reason_re
            .captures(trimmed)
            .map(|c| c.get(1).unwrap().as_str().trim().to_string())
            .unwrap_or_else(|| trimmed.to_string());

        let user_how = if mode == InterventionMode::Continue {
            user_how_re
                .captures(trimmed)
                .map(|c| c.get(1).unwrap().as_str().trim().to_string())
        } else {
            None
        };

        Ok(ModelOutput {
            mode,
            reason,
            user_how,
        })
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    use cozmio_core::WindowInfo;

    fn create_test_snapshot() -> WindowSnapshot {
        WindowSnapshot {
            screenshot_base64: "TEST_BASE64_IMAGE".to_string(),
            screenshot_width: 1920,
            screenshot_height: 1080,
            window_info: WindowInfo {
                hwnd: 1,
                title: "Test Window".to_string(),
                process_name: "test.exe".to_string(),
                process_id: 1234,
                monitor_index: 1,
                rect: cozmio_core::Rect {
                    x: 0,
                    y: 0,
                    width: 1920,
                    height: 1080,
                },
                is_foreground: true,
                is_visible: true,
                z_order: 0,
            },
            timestamp: 1234567890,
        }
    }

    fn create_test_config() -> Config {
        Config {
            ollama_url: "http://localhost:11434".to_string(),
            model_name: "llava".to_string(),
            poll_interval_secs: 3,
            window_change_detection: true,
            same_window_recheck_secs: 15,
            execute_auto: true,
            request_use_native_dialog: true,
            execute_delay_secs: 1,
            model_timeout_secs: 45,
            text_model_timeout_secs: 30,
            shadow_mode_enabled: false,
            memory_flywheel_enabled: true,
            consolidation_model_name: None,
            screenpipe_enabled: true,
            screenpipe_base_url: "http://localhost:3030".to_string(),
            screenpipe_content_type: "all".to_string(),
            screenpipe_import_limit: 20,
            last_check_at: None,
            update_channel: "stable".to_string(),
            memory_maintenance_mode: "local".to_string(),
        }
    }

    #[test]
    fn test_model_client_new() {
        let config = create_test_config();
        let client = ModelClient::new(config.clone());
        assert_eq!(client.config.ollama_url, "http://localhost:11434");
        assert_eq!(client.config.model_name, "llava");
    }

    #[test]
    fn test_build_prompt() {
        let config = create_test_config();
        let client = ModelClient::new(config);
        let snapshot = create_test_snapshot();

        let prompt = client.build_prompt(&snapshot);

        assert!(prompt.contains("Test Window"));
        assert!(prompt.contains("test.exe"));
        // New prompt uses natural language role description, not structured CONTINUE/ABSTAIN format
        assert!(prompt.contains("桌面观察助手"));
        assert!(prompt.contains("request_user_attention"));
        assert!(prompt.contains("<cozmio_tool_call>"));
        assert!(prompt.contains(
            r#"<cozmio_tool_call>{"tool":"request_user_attention","message":"给用户看的内容"}</cozmio_tool_call>"#
        ));
        assert!(prompt.contains("窗口标题"));
        assert!(prompt.contains("进程名"));
    }

    #[test]
    fn test_observer_prompt_boundary_instructions() {
        let config = create_test_config();
        let client = ModelClient::new(config);
        let snapshot = create_test_snapshot();

        let prompt = client.build_prompt_with_context(&snapshot, None, None);

        assert!(prompt.contains("解释必须作为“可能”"));
        assert!(prompt.contains("不满足就只写普通观察，不打断"));
        assert!(prompt.contains(
            r#"<cozmio_tool_call>{"tool":"request_user_attention","message":"给用户看的内容"}</cozmio_tool_call>"#
        ));
    }

    #[test]
    fn test_build_prompt_with_context_marks_untrusted_long_duration() {
        let config = create_test_config();
        let client = ModelClient::new(config);
        let snapshot = create_test_snapshot();
        let process_context = crate::window_monitor::ProcessContext {
            stay_duration_seconds: 231098,
            switches_in_last_minute: 0,
            rapid_switch_intervals_under_5s: 0,
            foreground_changed_within_5s: false,
        };

        let prompt = client.build_prompt_with_context(&snapshot, Some(&process_context), None);

        assert!(prompt.contains("stay_duration_seconds=>1800_untrusted"));
        assert!(!prompt.contains("stay_duration_seconds=231098"));
        assert!(!prompt.contains("231098"));
    }

    #[test]
    fn test_parse_response_continue() {
        let config = create_test_config();
        let client = ModelClient::new(config);

        let response = r#"MODE: CONTINUE
REASON: 截图中明确展示协作框架定义讨论的具体建议，包含明确的决策路径和可操作选项。
USER_HOW: 帮助用户梳理框架定义的具体建议内容，提供决策路径建议。"#;

        let output = client.parse_response(response).unwrap();
        assert_eq!(output.mode, InterventionMode::Continue);
        assert!(output.reason.contains("协作框架"));
        assert!(output.user_how.is_some());
        assert!(output.user_how.unwrap().contains("帮助用户"));
    }

    #[test]
    fn test_parse_response_abstain() {
        let config = create_test_config();
        let client = ModelClient::new(config);

        let response = r#"MODE: ABSTAIN
REASON: 当前证据不足，无法支持继续介入。"#;

        let output = client.parse_response(response).unwrap();
        assert_eq!(output.mode, InterventionMode::Abstain);
    }

    #[test]
    fn test_parse_response_missing_mode() {
        let config = create_test_config();
        let client = ModelClient::new(config);

        // No MODE line → defaults to Continue
        let response = r#"REASON: some reason"#;
        let result = client.parse_response(response).unwrap();
        assert_eq!(result.mode, InterventionMode::Continue);
        assert!(result.reason.contains("some reason"));
    }

    #[test]
    fn test_parse_response_missing_reason() {
        let config = create_test_config();
        let client = ModelClient::new(config);

        // No REASON line → entire output becomes reason
        let response = r#"MODE: CONTINUE"#;
        let result = client.parse_response(response).unwrap();
        assert_eq!(result.mode, InterventionMode::Continue);
        assert_eq!(result.reason, "MODE: CONTINUE");
    }

    #[test]
    fn test_intervention_mode_display() {
        assert_eq!(InterventionMode::Continue.to_string(), "CONTINUE");
        assert_eq!(InterventionMode::Abstain.to_string(), "ABSTAIN");
    }

    #[test]
    fn test_parse_response_whitespace_only_mode() {
        let config = create_test_config();
        let client = ModelClient::new(config);
        let response = "MODE:   CONTINUE\nREASON: Test reason";
        let output = client.parse_response(response).unwrap();
        assert_eq!(output.mode, InterventionMode::Continue);
    }

    #[test]
    fn test_parse_response_lowercase_mode() {
        let config = create_test_config();
        let client = ModelClient::new(config);
        let response = "mode: abstain\nreason: Test reason";
        let output = client.parse_response(response).unwrap();
        assert_eq!(output.mode, InterventionMode::Abstain);
    }

    #[test]
    fn test_queue_orders_higher_priority_first() {
        let mut queue = VecDeque::new();
        insert_queued_call(
            &mut queue,
            QueuedModelCall {
                ticket_id: 1,
                source: "memory_compaction",
                priority: ModelRequestPriority::Low,
                allow_wait: true,
                enqueued_at_unix: 1,
            },
        );
        insert_queued_call(
            &mut queue,
            QueuedModelCall {
                ticket_id: 2,
                source: "main_loop",
                priority: ModelRequestPriority::High,
                allow_wait: true,
                enqueued_at_unix: 2,
            },
        );
        insert_queued_call(
            &mut queue,
            QueuedModelCall {
                ticket_id: 3,
                source: "chat_with_memory",
                priority: ModelRequestPriority::Medium,
                allow_wait: true,
                enqueued_at_unix: 3,
            },
        );

        assert_eq!(queue.pop_front().unwrap().source, "main_loop");
        assert_eq!(queue.pop_front().unwrap().source, "chat_with_memory");
        assert_eq!(queue.pop_front().unwrap().source, "memory_compaction");
    }
}
