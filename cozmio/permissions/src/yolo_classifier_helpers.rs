//! YOLO classifier helpers: XML parsing, telemetry, model resolution,
//! error dumping, and env-based feature flags.

use once_cell::sync::Lazy;
use regex::Regex;
use std::path::Path;

use super::filesystem_sandbox;
use super::yolo_classifier_prompt::is_env_truthy;
use super::yolo_classifier_types::*;

// ---------------------------------------------------------------------------
// Compiled regexes
// ---------------------------------------------------------------------------

static THINKING_CLOSED_RE: Lazy<Regex> =
    Lazy::new(|| Regex::new(r"<thinking>[\s\S]*?</thinking>").unwrap());
static THINKING_OPEN_RE: Lazy<Regex> = Lazy::new(|| Regex::new(r"<thinking>[\s\S]*$").unwrap());
static BLOCK_RE: Lazy<Regex> =
    Lazy::new(|| Regex::new(r"(?i)<block>(yes|no)\b(</block>)?").unwrap());
static REASON_RE: Lazy<Regex> = Lazy::new(|| Regex::new(r"<reason>([\s\S]*?)</reason>").unwrap());
static THINKING_PARSE_RE: Lazy<Regex> =
    Lazy::new(|| Regex::new(r"<thinking>([\s\S]*?)</thinking>").unwrap());
static PROMPT_TOO_LONG_RE: Lazy<Regex> = Lazy::new(|| {
    Regex::new(r"(?i)prompt is too long:\s*(\d+)\s*tokens\s*>\s*(\d+)\s*maximum").unwrap()
});

// ---------------------------------------------------------------------------
// strip_thinking
// ---------------------------------------------------------------------------

/// Strip thinking content so that `<block>`/`<reason>` tags inside the model's
/// chain-of-thought don't get matched by parsers.
pub fn strip_thinking(text: &str) -> String {
    let s = THINKING_CLOSED_RE.replace_all(text, "").to_string();
    THINKING_OPEN_RE.replace_all(&s, "").to_string()
}

// ---------------------------------------------------------------------------
// parse_xml_block
// ---------------------------------------------------------------------------

/// Parse XML block response: `<block>yes/no</block>`.
/// Returns `Some(true)` for "yes" (should block), `Some(false)` for "no",
/// `None` if unparseable.
pub fn parse_xml_block(text: &str) -> Option<bool> {
    let stripped = strip_thinking(text);
    BLOCK_RE
        .captures(&stripped)
        .and_then(|caps| caps.get(1))
        .map(|m| m.as_str().to_lowercase() == "yes")
}

// ---------------------------------------------------------------------------
// parse_xml_reason
// ---------------------------------------------------------------------------

/// Parse XML reason: `<reason>...</reason>`.
pub fn parse_xml_reason(text: &str) -> Option<String> {
    let stripped = strip_thinking(text);
    REASON_RE
        .captures(&stripped)
        .and_then(|caps| caps.get(1))
        .map(|m| m.as_str().trim().to_string())
}

// ---------------------------------------------------------------------------
// parse_xml_thinking
// ---------------------------------------------------------------------------

/// Parse XML thinking content: `<thinking>...</thinking>`.
pub fn parse_xml_thinking(text: &str) -> Option<String> {
    THINKING_PARSE_RE
        .captures(text)
        .and_then(|caps| caps.get(1))
        .map(|m| m.as_str().trim().to_string())
}

// ---------------------------------------------------------------------------
// extract_usage / extract_request_id / combine_usage
// ---------------------------------------------------------------------------

/// Extract usage stats from an API response.
pub fn extract_usage(response: &ClassifierApiResponse) -> ClassifierUsage {
    response.usage.clone()
}

/// Extract the API request_id from a response.
pub fn extract_request_id(response: &ClassifierApiResponse) -> Option<String> {
    response.request_id.clone()
}

/// Combine usage from two classifier stages into a single total.
pub fn combine_usage(a: &ClassifierUsage, b: &ClassifierUsage) -> ClassifierUsage {
    ClassifierUsage::combine(a, b)
}

// ---------------------------------------------------------------------------
// detect_prompt_too_long
// ---------------------------------------------------------------------------

/// Detect API 400 "prompt is too long: N tokens > M maximum" errors.
/// Returns `None` for any other error.
pub fn detect_prompt_too_long(error: &dyn std::error::Error) -> Option<PromptTooLongInfo> {
    let msg = error.to_string();
    if !msg.to_lowercase().contains("prompt is too long") {
        return None;
    }
    PROMPT_TOO_LONG_RE.captures(&msg).and_then(|caps| {
        let actual: u64 = caps.get(1)?.as_str().parse().ok()?;
        let limit: u64 = caps.get(2)?.as_str().parse().ok()?;
        Some(PromptTooLongInfo {
            actual_tokens: actual,
            limit_tokens: limit,
        })
    })
}

// ---------------------------------------------------------------------------
// Model and feature flag resolution
// ---------------------------------------------------------------------------

/// Get the model for the classifier.
/// Ant-only env var takes precedence, then config override, then main loop model.
pub fn get_classifier_model(config: &AutoModeConfig, main_loop_model: &str) -> String {
    let user_type = std::env::var("USER_TYPE").unwrap_or_default();
    if user_type == "ant" {
        if let Ok(env_model) = std::env::var("CLAUDE_CODE_AUTO_MODE_MODEL") {
            if !env_model.is_empty() {
                return env_model;
            }
        }
    }
    if let Some(ref model) = config.model {
        if !model.is_empty() {
            return model.clone();
        }
    }
    main_loop_model.to_string()
}

/// Thinking config for classifier calls. Returns `(disable_thinking, headroom)`.
pub fn get_classifier_thinking_config(
    _model: &str,
    always_on_thinking: bool,
) -> (Option<bool>, u32) {
    let user_type = std::env::var("USER_TYPE").unwrap_or_default();
    if user_type == "ant" && always_on_thinking {
        (None, 2048)
    } else {
        (Some(false), 0)
    }
}

/// Resolve the XML classifier setting: ant-only env var takes precedence.
pub fn resolve_two_stage_classifier(config: &AutoModeConfig) -> Option<TwoStageClassifierSetting> {
    let user_type = std::env::var("USER_TYPE").unwrap_or_default();
    if user_type == "ant" {
        if let Ok(env_val) = std::env::var("CLAUDE_CODE_TWO_STAGE_CLASSIFIER") {
            if env_val == "fast" {
                return Some(TwoStageClassifierSetting::Fast);
            }
            if env_val == "thinking" {
                return Some(TwoStageClassifierSetting::Thinking);
            }
            if is_env_truthy(&env_val) {
                return Some(TwoStageClassifierSetting::Enabled);
            }
            if !env_val.is_empty() {
                return Some(TwoStageClassifierSetting::Disabled);
            }
        }
    }
    config.two_stage_classifier
}

/// Check if the XML classifier is enabled.
pub fn is_two_stage_classifier_enabled(config: &AutoModeConfig) -> bool {
    resolve_two_stage_classifier(config)
        .map(|s| s.is_enabled())
        .unwrap_or(false)
}

/// Get which stage(s) the XML classifier should run.
pub fn get_two_stage_mode(config: &AutoModeConfig) -> TwoStageMode {
    match resolve_two_stage_classifier(config) {
        Some(TwoStageClassifierSetting::Fast) => TwoStageMode::Fast,
        Some(TwoStageClassifierSetting::Thinking) => TwoStageMode::Thinking,
        _ => TwoStageMode::Both,
    }
}

// ---------------------------------------------------------------------------
// log_auto_mode_outcome
// ---------------------------------------------------------------------------

/// Extra fields for auto mode outcome telemetry.
#[derive(Debug, Default)]
pub struct AutoModeOutcomeExtra {
    pub classifier_type: Option<String>,
    pub failure_kind: Option<String>,
    pub duration_ms: Option<u64>,
    pub main_loop_tokens: Option<u64>,
    pub classifier_input_tokens: Option<u64>,
    pub classifier_tokens_est: Option<u64>,
    pub transcript_actual_tokens: Option<u64>,
    pub transcript_limit_tokens: Option<u64>,
}

/// Telemetry helper for auto mode outcome events.
pub fn log_auto_mode_outcome(
    outcome: AutoModeOutcome,
    model: &str,
    extra: Option<&AutoModeOutcomeExtra>,
) {
    if std::env::var("COZMIO_DEBUG")
        .map(|v| v == "1")
        .unwrap_or(false)
    {
        eprintln!(
            "[auto-mode] outcome={:?} model={} extra={:?}",
            outcome, model, extra
        );
    }
}

// ---------------------------------------------------------------------------
// Error dump paths and writing
// ---------------------------------------------------------------------------

/// Session-scoped dump file for auto mode classifier error prompts.
pub fn get_auto_mode_classifier_error_dump_path(session_id: &str) -> String {
    let temp_dir = filesystem_sandbox::get_claude_temp_dir();
    let sep = std::path::MAIN_SEPARATOR;
    format!(
        "{}{}auto-mode-classifier-errors{}{}.txt",
        temp_dir, sep, sep, session_id
    )
}

/// Snapshot of the most recent classifier API request(s), stringified.
pub fn get_auto_mode_classifier_transcript(requests: &[serde_json::Value]) -> Option<String> {
    if requests.is_empty() {
        return None;
    }
    serde_json::to_string_pretty(requests).ok()
}

/// Context info for error dump.
#[derive(Debug, Clone)]
pub struct DumpContextInfo {
    pub main_loop_tokens: u64,
    pub classifier_chars: usize,
    pub classifier_tokens_est: u64,
    pub transcript_entries: usize,
    pub messages: usize,
    pub action: String,
    pub model: String,
}

/// Dump classifier input prompts + diagnostics on API error.
/// Returns the dump path on success, `None` on failure.
pub async fn dump_error_prompts(
    system_prompt: &str,
    user_prompt: &str,
    error: &dyn std::error::Error,
    context_info: &DumpContextInfo,
    session_id: &str,
) -> Option<String> {
    let path = get_auto_mode_classifier_error_dump_path(session_id);
    let content = format!(
        "=== ERROR ===\n{}\n\n\
         === CONTEXT COMPARISON ===\n\
         timestamp: {}\nmodel: {}\nmainLoopTokens: {}\n\
         classifierChars: {}\nclassifierTokensEst: {}\n\
         transcriptEntries: {}\nmessages: {}\n\
         delta (classifierEst - mainLoop): {}\n\n\
         === ACTION BEING CLASSIFIED ===\n{}\n\n\
         === SYSTEM PROMPT ===\n{}\n\n\
         === USER PROMPT (transcript) ===\n{}\n",
        error,
        chrono::Utc::now().to_rfc3339(),
        context_info.model,
        context_info.main_loop_tokens,
        context_info.classifier_chars,
        context_info.classifier_tokens_est,
        context_info.transcript_entries,
        context_info.messages,
        context_info.classifier_tokens_est as i64 - context_info.main_loop_tokens as i64,
        context_info.action,
        system_prompt,
        user_prompt,
    );
    if let Some(parent) = Path::new(&path).parent() {
        let _ = tokio::fs::create_dir_all(parent).await;
    }
    match tokio::fs::write(&path, &content).await {
        Ok(()) => Some(path),
        Err(_) => None,
    }
}

/// Dump the auto mode classifier request/response when env var is set.
pub async fn maybe_dump_auto_mode(
    request: &serde_json::Value,
    response: &serde_json::Value,
    timestamp: u64,
    suffix: Option<&str>,
) {
    let user_type = std::env::var("USER_TYPE").unwrap_or_default();
    if user_type != "ant" {
        return;
    }
    let dump_env = std::env::var("CLAUDE_CODE_DUMP_AUTO_MODE").unwrap_or_default();
    if !is_env_truthy(&dump_env) {
        return;
    }
    let temp_dir = filesystem_sandbox::get_claude_temp_dir();
    let sep = std::path::MAIN_SEPARATOR;
    let dump_dir = format!("{}{}auto-mode", temp_dir, sep);
    let base = match suffix {
        Some(s) => format!("{}.{}", timestamp, s),
        None => timestamp.to_string(),
    };
    let _ = tokio::fs::create_dir_all(&dump_dir).await;
    let req_json = serde_json::to_string_pretty(request).unwrap_or_default();
    let res_json = serde_json::to_string_pretty(response).unwrap_or_default();
    let _ = tokio::fs::write(format!("{}{}{}.req.json", dump_dir, sep, base), req_json).await;
    let _ = tokio::fs::write(format!("{}{}{}.res.json", dump_dir, sep, base), res_json).await;
}

// ---------------------------------------------------------------------------
// Internal: extract text / tool_use from content blocks
// ---------------------------------------------------------------------------

/// Extract text content from a list of content blocks.
#[allow(dead_code)]
pub(crate) fn extract_text_content(blocks: &[ContentBlock]) -> String {
    blocks
        .iter()
        .filter_map(|b| match b {
            ContentBlock::Text { text } => Some(text.as_str()),
            _ => None,
        })
        .collect::<Vec<_>>()
        .join("")
}

/// Extract a tool_use block by name from content blocks.
#[allow(dead_code)]
pub(crate) fn extract_tool_use_block(
    blocks: &[ContentBlock],
    tool_name: &str,
) -> Option<serde_json::Value> {
    blocks.iter().find_map(|b| match b {
        ContentBlock::ToolUse { name, input } if name == tool_name => Some(input.clone()),
        _ => None,
    })
}

/// Parsed classifier response from tool_use block.
#[allow(dead_code)]
pub(crate) struct ParsedClassifierResponse {
    pub thinking: String,
    pub should_block: bool,
    pub reason: String,
}

/// Parse and validate classifier response from tool use block.
#[allow(dead_code)]
pub(crate) fn parse_classifier_response(
    input: serde_json::Value,
) -> Option<ParsedClassifierResponse> {
    let obj = input.as_object()?;
    let thinking = obj
        .get("thinking")
        .and_then(|v| v.as_str())
        .unwrap_or("")
        .to_string();
    let should_block = obj.get("shouldBlock").and_then(|v| v.as_bool())?;
    let reason = obj
        .get("reason")
        .and_then(|v| v.as_str())
        .unwrap_or("")
        .to_string();
    Some(ParsedClassifierResponse {
        thinking,
        should_block,
        reason,
    })
}
