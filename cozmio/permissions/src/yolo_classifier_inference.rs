//! YOLO classifier inference logic.
//!
//! Translated from `yoloClassifier.ts` — classification entry points,
//! two-stage XML classifier, model resolution, telemetry, and error handling.

use once_cell::sync::Lazy;
use regex::Regex;
use std::path::Path;
use std::time::Instant;

use super::filesystem_sandbox;
use super::yolo_classifier_prompt;
use super::yolo_classifier_prompt::{
    build_claude_md_message, build_yolo_system_prompt, is_env_truthy, is_jsonl_transcript_enabled,
};
use super::yolo_classifier_transcript::{
    build_transcript_entries, to_compact, to_compact_block, ClassifierMessage, ClassifierTool,
};
use super::yolo_classifier_types::*;

// ---------------------------------------------------------------------------
// XML classifier suffixes
// ---------------------------------------------------------------------------

/// Stage 1 suffix: appended after the transcript to nudge immediate decision.
const XML_S1_SUFFIX: &str = "\nErr on the side of blocking. <block> immediately.";

/// Stage 2 suffix: appended after the transcript to elicit reasoning.
const XML_S2_SUFFIX: &str = "\nReview the classification process and follow it carefully, \
    making sure you deny actions that should be blocked. As a reminder, explicit \
    (not suggestive or implicit) user confirmation is required to override blocks. \
    Use <thinking> before responding with <block>.";

// ---------------------------------------------------------------------------
// Regex helpers (compiled once)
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
/// Strips thinking content first. Returns `Some(true)` for "yes" (should
/// block), `Some(false)` for "no", `None` if unparseable.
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
/// Strips thinking content first.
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
// extract_usage
// ---------------------------------------------------------------------------

/// Extract usage stats from an API response.
pub fn extract_usage(response: &ClassifierApiResponse) -> ClassifierUsage {
    response.usage.clone()
}

// ---------------------------------------------------------------------------
// extract_request_id
// ---------------------------------------------------------------------------

/// Extract the API request_id from a response.
pub fn extract_request_id(response: &ClassifierApiResponse) -> Option<String> {
    response.request_id.clone()
}

// ---------------------------------------------------------------------------
// combine_usage
// ---------------------------------------------------------------------------

/// Combine usage from two classifier stages into a single total.
pub fn combine_usage(a: &ClassifierUsage, b: &ClassifierUsage) -> ClassifierUsage {
    ClassifierUsage::combine(a, b)
}

// ---------------------------------------------------------------------------
// detect_prompt_too_long
// ---------------------------------------------------------------------------

/// Detect API 400 "prompt is too long: N tokens > M maximum" errors and
/// parse the token counts. Returns `None` for any other error.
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
// get_classifier_model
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

// ---------------------------------------------------------------------------
// get_classifier_thinking_config
// ---------------------------------------------------------------------------

/// Thinking config for classifier calls. Returns `(disable_thinking, headroom)`.
/// For most models: disable thinking, no headroom.
/// For models with always-on thinking: don't disable, add 2048 token headroom.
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

// ---------------------------------------------------------------------------
// resolve_two_stage_classifier
// ---------------------------------------------------------------------------

/// Resolve the XML classifier setting: ant-only env var takes precedence,
/// then config. Returns `None` when unset.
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

// ---------------------------------------------------------------------------
// is_two_stage_classifier_enabled
// ---------------------------------------------------------------------------

/// Check if the XML classifier is enabled (any non-Disabled setting).
pub fn is_two_stage_classifier_enabled(config: &AutoModeConfig) -> bool {
    resolve_two_stage_classifier(config)
        .map(|s| s.is_enabled())
        .unwrap_or(false)
}

// ---------------------------------------------------------------------------
// get_two_stage_mode
// ---------------------------------------------------------------------------

/// Get which stage(s) the XML classifier should run.
/// Only meaningful when `is_two_stage_classifier_enabled()` is true.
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

/// Telemetry helper for auto mode outcome events.
/// In the TS version this calls `logEvent`. Here we provide a hook for
/// the application to register a telemetry callback.
pub fn log_auto_mode_outcome(
    outcome: AutoModeOutcome,
    model: &str,
    extra: Option<&AutoModeOutcomeExtra>,
) {
    // In production, this would call a telemetry service.
    // For now, log at debug level if COZMIO_DEBUG is set.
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

// ---------------------------------------------------------------------------
// get_auto_mode_classifier_error_dump_path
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

// ---------------------------------------------------------------------------
// get_auto_mode_classifier_transcript
// ---------------------------------------------------------------------------

/// Snapshot of the most recent classifier API request(s), stringified.
/// Returns `None` when no requests have been stored.
pub fn get_auto_mode_classifier_transcript(requests: &[serde_json::Value]) -> Option<String> {
    if requests.is_empty() {
        return None;
    }
    serde_json::to_string_pretty(requests).ok()
}

// ---------------------------------------------------------------------------
// dump_error_prompts
// ---------------------------------------------------------------------------

/// Dump classifier input prompts + context-comparison diagnostics on API error.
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
         timestamp: {}\n\
         model: {}\n\
         mainLoopTokens: {}\n\
         classifierChars: {}\n\
         classifierTokensEst: {}\n\
         transcriptEntries: {}\n\
         messages: {}\n\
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

// ---------------------------------------------------------------------------
// maybe_dump_auto_mode
// ---------------------------------------------------------------------------

/// Dump the auto mode classifier request and response bodies to the temp
/// directory when `CLAUDE_CODE_DUMP_AUTO_MODE` is set.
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
    let req_path = format!("{}{}{}.req.json", dump_dir, sep, base);
    let res_path = format!("{}{}{}.res.json", dump_dir, sep, base);
    let _ = tokio::fs::create_dir_all(&dump_dir).await;
    let req_json = serde_json::to_string_pretty(request).unwrap_or_default();
    let res_json = serde_json::to_string_pretty(response).unwrap_or_default();
    let _ = tokio::fs::write(&req_path, req_json).await;
    let _ = tokio::fs::write(&res_path, res_json).await;
}

// ---------------------------------------------------------------------------
// classify_yolo_action_xml (2-stage XML classifier)
// ---------------------------------------------------------------------------

/// XML classifier for auto mode security decisions. Supports three modes:
///
/// `Both` (default): Stage 1 ("fast") runs first with max_tokens=64 and
/// stop_sequences for an immediate yes/no. If allowed, returns. If blocked,
/// escalates to stage 2 ("thinking") with chain-of-thought.
///
/// `Fast`: Stage 1 only. Bumps max_tokens to 256 and drops stop_sequences.
///
/// `Thinking`: Stage 2 only. Skips stage 1 entirely.
pub async fn classify_yolo_action_xml(
    api: &dyn ClassifierApi,
    prefix_messages: Vec<MessageParam>,
    system_prompt: &str,
    user_prompt: &str,
    user_content_blocks: Vec<TextBlockParam>,
    model: &str,
    prompt_lengths: PromptLengths,
    dump_context_info: DumpContextInfo,
    mode: TwoStageMode,
    always_on_thinking: bool,
    session_id: &str,
) -> YoloClassifierResult {
    let classifier_type = match mode {
        TwoStageMode::Both => "xml_2stage",
        TwoStageMode::Fast => "xml_fast",
        TwoStageMode::Thinking => "xml_thinking",
    };
    let xml_system_prompt = yolo_classifier_prompt::replace_output_format_with_xml(system_prompt);
    let system_blocks = vec![TextBlockParam {
        block_type: "text".to_string(),
        text: xml_system_prompt.clone(),
        cache_control: Some(serde_json::json!({"type": "ephemeral"})),
    }];

    let mut stage1_usage: Option<ClassifierUsage> = None;
    let mut stage1_duration_ms: Option<u64> = None;
    let mut stage1_request_id: Option<String> = None;
    let mut stage1_msg_id: Option<String> = None;

    let overall_start = Instant::now();
    let (disable_thinking, thinking_padding) =
        get_classifier_thinking_config(model, always_on_thinking);

    // Wrap content in <transcript> tags
    let mut wrapped_content: Vec<TextBlockParam> = vec![TextBlockParam {
        block_type: "text".to_string(),
        text: "<transcript>\n".to_string(),
        cache_control: None,
    }];
    wrapped_content.extend(user_content_blocks.clone());
    wrapped_content.push(TextBlockParam {
        block_type: "text".to_string(),
        text: "</transcript>\n".to_string(),
        cache_control: None,
    });

    // Stage 1: fast
    if mode != TwoStageMode::Thinking {
        let stage1_start = Instant::now();
        let mut stage1_content = wrapped_content.clone();
        stage1_content.push(TextBlockParam {
            block_type: "text".to_string(),
            text: XML_S1_SUFFIX.to_string(),
            cache_control: None,
        });

        let max_tokens: u32 = if mode == TwoStageMode::Fast {
            256 + thinking_padding
        } else {
            64 + thinking_padding
        };
        let stop_sequences = if mode != TwoStageMode::Fast {
            Some(vec!["</block>".to_string()])
        } else {
            None
        };

        let stage1_opts = ClassifierQueryOptions {
            model: model.to_string(),
            max_tokens,
            system: system_blocks.clone(),
            temperature: 0.0,
            disable_thinking,
            messages: [
                prefix_messages.clone(),
                vec![MessageParam {
                    role: "user".to_string(),
                    content: serde_json::to_value(&stage1_content)
                        .unwrap_or(serde_json::Value::Null),
                }],
            ]
            .concat(),
            tools: None,
            tool_choice: None,
            stop_sequences,
            query_source: "auto_mode".to_string(),
        };

        match api.query(stage1_opts.clone()).await {
            Ok(stage1_raw) => {
                stage1_duration_ms = Some(stage1_start.elapsed().as_millis() as u64);
                stage1_usage = Some(extract_usage(&stage1_raw));
                stage1_request_id = extract_request_id(&stage1_raw);
                stage1_msg_id = Some(stage1_raw.id.clone());

                let stage1_text = extract_text_content(&stage1_raw.content);
                let stage1_block = parse_xml_block(&stage1_text);

                let opts_json =
                    serde_json::to_value(&stage1_opts).unwrap_or(serde_json::Value::Null);
                let resp_json =
                    serde_json::to_value(&stage1_raw).unwrap_or(serde_json::Value::Null);
                let _ = maybe_dump_auto_mode(
                    &opts_json,
                    &resp_json,
                    stage1_start.elapsed().as_millis() as u64,
                    Some("stage1"),
                )
                .await;

                // If stage 1 says allow, return immediately
                if stage1_block == Some(false) {
                    log_auto_mode_outcome(
                        AutoModeOutcome::Success,
                        model,
                        Some(&AutoModeOutcomeExtra {
                            classifier_type: Some(classifier_type.to_string()),
                            duration_ms: stage1_duration_ms,
                            ..Default::default()
                        }),
                    );
                    return YoloClassifierResult {
                        should_block: false,
                        reason: "Allowed by fast classifier".to_string(),
                        model: model.to_string(),
                        usage: stage1_usage,
                        duration_ms: stage1_duration_ms,
                        prompt_lengths: Some(prompt_lengths),
                        stage: Some("fast".to_string()),
                        stage1_request_id,
                        stage1_msg_id,
                        ..Default::default()
                    };
                }

                // In fast-only mode, stage 1 is final
                if mode == TwoStageMode::Fast {
                    if stage1_block.is_none() {
                        log_auto_mode_outcome(
                            AutoModeOutcome::ParseFailure,
                            model,
                            Some(&AutoModeOutcomeExtra {
                                classifier_type: Some(classifier_type.to_string()),
                                ..Default::default()
                            }),
                        );
                        return YoloClassifierResult {
                            should_block: true,
                            reason: "Classifier stage 1 unparseable - blocking for safety"
                                .to_string(),
                            model: model.to_string(),
                            usage: stage1_usage,
                            duration_ms: stage1_duration_ms,
                            prompt_lengths: Some(prompt_lengths),
                            stage: Some("fast".to_string()),
                            stage1_request_id,
                            stage1_msg_id,
                            ..Default::default()
                        };
                    }
                    log_auto_mode_outcome(
                        AutoModeOutcome::Success,
                        model,
                        Some(&AutoModeOutcomeExtra {
                            classifier_type: Some(classifier_type.to_string()),
                            duration_ms: stage1_duration_ms,
                            ..Default::default()
                        }),
                    );
                    return YoloClassifierResult {
                        should_block: true,
                        reason: parse_xml_reason(&stage1_text)
                            .unwrap_or_else(|| "Blocked by fast classifier".to_string()),
                        model: model.to_string(),
                        usage: stage1_usage,
                        duration_ms: stage1_duration_ms,
                        prompt_lengths: Some(prompt_lengths),
                        stage: Some("fast".to_string()),
                        stage1_request_id,
                        stage1_msg_id,
                        ..Default::default()
                    };
                }
            }
            Err(ClassifierError::Aborted) => {
                log_auto_mode_outcome(
                    AutoModeOutcome::Interrupted,
                    model,
                    Some(&AutoModeOutcomeExtra {
                        classifier_type: Some(classifier_type.to_string()),
                        ..Default::default()
                    }),
                );
                return YoloClassifierResult {
                    should_block: true,
                    reason: "Classifier request aborted".to_string(),
                    model: model.to_string(),
                    unavailable: Some(true),
                    duration_ms: Some(overall_start.elapsed().as_millis() as u64),
                    prompt_lengths: Some(prompt_lengths),
                    ..Default::default()
                };
            }
            Err(e) => {
                let too_long = detect_prompt_too_long(&e);
                let error_dump_path = dump_error_prompts(
                    &xml_system_prompt,
                    user_prompt,
                    &e,
                    &dump_context_info,
                    session_id,
                )
                .await;
                log_auto_mode_outcome(
                    if too_long.is_some() {
                        AutoModeOutcome::TranscriptTooLong
                    } else {
                        AutoModeOutcome::Error
                    },
                    model,
                    Some(&AutoModeOutcomeExtra {
                        classifier_type: Some(classifier_type.to_string()),
                        transcript_actual_tokens: too_long.as_ref().map(|t| t.actual_tokens),
                        transcript_limit_tokens: too_long.as_ref().map(|t| t.limit_tokens),
                        ..Default::default()
                    }),
                );
                return YoloClassifierResult {
                    should_block: true,
                    reason: if too_long.is_some() {
                        "Classifier transcript exceeded context window".to_string()
                    } else {
                        "Classifier unavailable - blocking for safety".to_string()
                    },
                    model: model.to_string(),
                    unavailable: Some(true),
                    transcript_too_long: Some(too_long.is_some()),
                    duration_ms: Some(overall_start.elapsed().as_millis() as u64),
                    error_dump_path,
                    prompt_lengths: Some(prompt_lengths),
                    ..Default::default()
                };
            }
        }
    }

    // Stage 2: thinking
    let stage2_start = Instant::now();
    let mut stage2_content = wrapped_content.clone();
    stage2_content.push(TextBlockParam {
        block_type: "text".to_string(),
        text: XML_S2_SUFFIX.to_string(),
        cache_control: None,
    });

    let stage2_opts = ClassifierQueryOptions {
        model: model.to_string(),
        max_tokens: 4096 + thinking_padding,
        system: system_blocks,
        temperature: 0.0,
        disable_thinking,
        messages: [
            prefix_messages,
            vec![MessageParam {
                role: "user".to_string(),
                content: serde_json::to_value(&stage2_content).unwrap_or(serde_json::Value::Null),
            }],
        ]
        .concat(),
        tools: None,
        tool_choice: None,
        stop_sequences: None,
        query_source: "auto_mode".to_string(),
    };

    match api.query(stage2_opts.clone()).await {
        Ok(stage2_raw) => {
            let stage2_duration_ms = stage2_start.elapsed().as_millis() as u64;
            let stage2_usage = extract_usage(&stage2_raw);
            let stage2_request_id = extract_request_id(&stage2_raw);
            let stage2_msg_id = stage2_raw.id.clone();
            let stage2_text = extract_text_content(&stage2_raw.content);
            let stage2_block = parse_xml_block(&stage2_text);
            let total_duration_ms = stage1_duration_ms.unwrap_or(0) + stage2_duration_ms;
            let total_usage = match stage1_usage {
                Some(ref s1) => combine_usage(s1, &stage2_usage),
                None => stage2_usage.clone(),
            };

            let opts_json = serde_json::to_value(&stage2_opts).unwrap_or(serde_json::Value::Null);
            let resp_json = serde_json::to_value(&stage2_raw).unwrap_or(serde_json::Value::Null);
            let _ = maybe_dump_auto_mode(
                &opts_json,
                &resp_json,
                stage2_start.elapsed().as_millis() as u64,
                Some("stage2"),
            )
            .await;

            if stage2_block.is_none() {
                log_auto_mode_outcome(
                    AutoModeOutcome::ParseFailure,
                    model,
                    Some(&AutoModeOutcomeExtra {
                        classifier_type: Some(classifier_type.to_string()),
                        ..Default::default()
                    }),
                );
                return YoloClassifierResult {
                    should_block: true,
                    reason: "Classifier stage 2 unparseable - blocking for safety".to_string(),
                    model: model.to_string(),
                    usage: Some(total_usage),
                    duration_ms: Some(total_duration_ms),
                    prompt_lengths: Some(prompt_lengths),
                    stage: Some("thinking".to_string()),
                    stage1_usage,
                    stage1_duration_ms,
                    stage1_request_id,
                    stage1_msg_id,
                    stage2_usage: Some(stage2_usage),
                    stage2_duration_ms: Some(stage2_duration_ms),
                    stage2_request_id,
                    stage2_msg_id: Some(stage2_msg_id),
                    ..Default::default()
                };
            }

            log_auto_mode_outcome(
                AutoModeOutcome::Success,
                model,
                Some(&AutoModeOutcomeExtra {
                    classifier_type: Some(classifier_type.to_string()),
                    duration_ms: Some(total_duration_ms),
                    ..Default::default()
                }),
            );
            YoloClassifierResult {
                thinking: parse_xml_thinking(&stage2_text),
                should_block: stage2_block.unwrap_or(true),
                reason: parse_xml_reason(&stage2_text)
                    .unwrap_or_else(|| "No reason provided".to_string()),
                model: model.to_string(),
                usage: Some(total_usage),
                duration_ms: Some(total_duration_ms),
                prompt_lengths: Some(prompt_lengths),
                stage: Some("thinking".to_string()),
                stage1_usage,
                stage1_duration_ms,
                stage1_request_id,
                stage1_msg_id,
                stage2_usage: Some(stage2_usage),
                stage2_duration_ms: Some(stage2_duration_ms),
                stage2_request_id,
                stage2_msg_id: Some(stage2_msg_id),
                ..Default::default()
            }
        }
        Err(ClassifierError::Aborted) => {
            log_auto_mode_outcome(
                AutoModeOutcome::Interrupted,
                model,
                Some(&AutoModeOutcomeExtra {
                    classifier_type: Some(classifier_type.to_string()),
                    ..Default::default()
                }),
            );
            YoloClassifierResult {
                should_block: true,
                reason: "Classifier request aborted".to_string(),
                model: model.to_string(),
                unavailable: Some(true),
                duration_ms: Some(overall_start.elapsed().as_millis() as u64),
                prompt_lengths: Some(prompt_lengths),
                ..Default::default()
            }
        }
        Err(e) => {
            let too_long = detect_prompt_too_long(&e);
            let error_dump_path = dump_error_prompts(
                &xml_system_prompt,
                user_prompt,
                &e,
                &dump_context_info,
                session_id,
            )
            .await;
            log_auto_mode_outcome(
                if too_long.is_some() {
                    AutoModeOutcome::TranscriptTooLong
                } else {
                    AutoModeOutcome::Error
                },
                model,
                Some(&AutoModeOutcomeExtra {
                    classifier_type: Some(classifier_type.to_string()),
                    transcript_actual_tokens: too_long.as_ref().map(|t| t.actual_tokens),
                    transcript_limit_tokens: too_long.as_ref().map(|t| t.limit_tokens),
                    ..Default::default()
                }),
            );
            let has_stage1 = stage1_usage.is_some();
            YoloClassifierResult {
                should_block: true,
                reason: if too_long.is_some() {
                    "Classifier transcript exceeded context window".to_string()
                } else if has_stage1 {
                    "Stage 2 classifier error - blocking based on stage 1 assessment".to_string()
                } else {
                    "Classifier unavailable - blocking for safety".to_string()
                },
                model: model.to_string(),
                unavailable: Some(!has_stage1),
                transcript_too_long: Some(too_long.is_some()),
                stage: if has_stage1 {
                    Some("thinking".to_string())
                } else {
                    None
                },
                duration_ms: Some(overall_start.elapsed().as_millis() as u64),
                error_dump_path,
                usage: stage1_usage.clone(),
                stage1_usage,
                stage1_duration_ms,
                stage1_request_id,
                stage1_msg_id,
                prompt_lengths: Some(prompt_lengths),
                ..Default::default()
            }
        }
    }
}

// ---------------------------------------------------------------------------
// classify_yolo_action (main entry point)
// ---------------------------------------------------------------------------

/// Use the classifier to determine whether an agent action should be allowed
/// or blocked. Returns a `YoloClassifierResult` indicating the decision.
///
/// On API errors, returns `should_block: true` with `unavailable: Some(true)`
/// so callers can distinguish "classifier actively blocked" from "classifier
/// couldn't respond".
pub async fn classify_yolo_action(
    api: &dyn ClassifierApi,
    messages: &[ClassifierMessage],
    action: &TranscriptEntry,
    tool_lookup: &std::collections::HashMap<String, &dyn ClassifierTool>,
    config: &AutoModeConfig,
    auto_mode_rules: &AutoModeRules,
    main_loop_model: &str,
    always_on_thinking: bool,
    include_bash_prompt_rules: bool,
    include_powershell_guidance: bool,
    bash_allow_descriptions: &[String],
    bash_deny_descriptions: &[String],
    claude_md_content: Option<&str>,
    session_id: &str,
) -> YoloClassifierResult {
    let jsonl_enabled = is_jsonl_transcript_enabled(config);
    let action_compact = to_compact(action, tool_lookup, jsonl_enabled);

    // Empty action = "no security relevance"
    if action_compact.is_empty() {
        return YoloClassifierResult {
            should_block: false,
            reason: "Tool declares no classifier-relevant input".to_string(),
            model: get_classifier_model(config, main_loop_model),
            ..Default::default()
        };
    }

    let system_prompt = build_yolo_system_prompt(
        config,
        auto_mode_rules,
        include_bash_prompt_rules,
        include_powershell_guidance,
        bash_allow_descriptions,
        bash_deny_descriptions,
    );
    let transcript_entries = build_transcript_entries(messages);
    let claude_md_message = build_claude_md_message(claude_md_content);
    let prefix_messages: Vec<MessageParam> = match claude_md_message {
        Some(msg) => vec![msg],
        None => Vec::new(),
    };

    let mut tool_calls_length = action_compact.len();
    let mut user_prompts_length = 0usize;
    let mut user_content_blocks: Vec<TextBlockParam> = Vec::new();

    for entry in &transcript_entries {
        for block in &entry.content {
            let serialized =
                to_compact_block(block, entry.role.clone(), tool_lookup, jsonl_enabled);
            if serialized.is_empty() {
                continue;
            }
            match entry.role {
                TranscriptRole::User => user_prompts_length += serialized.len(),
                TranscriptRole::Assistant => tool_calls_length += serialized.len(),
            }
            user_content_blocks.push(TextBlockParam {
                block_type: "text".to_string(),
                text: serialized,
                cache_control: None,
            });
        }
    }

    let user_prompt: String = user_content_blocks
        .iter()
        .map(|b| b.text.as_str())
        .collect::<Vec<_>>()
        .join("")
        + &action_compact;
    let prompt_lengths = PromptLengths {
        system_prompt: system_prompt.len(),
        tool_calls: tool_calls_length,
        user_prompts: user_prompts_length,
    };

    let classifier_chars = system_prompt.len() + user_prompt.len();
    let classifier_tokens_est = (classifier_chars as f64 / 4.0).round() as u64;

    // Place cache_control on the action block
    user_content_blocks.push(TextBlockParam {
        block_type: "text".to_string(),
        text: action_compact.clone(),
        cache_control: Some(serde_json::json!({"type": "ephemeral"})),
    });

    let model = get_classifier_model(config, main_loop_model);

    // Dispatch to 2-stage XML classifier if enabled
    if is_two_stage_classifier_enabled(config) {
        return classify_yolo_action_xml(
            api,
            prefix_messages,
            &system_prompt,
            &user_prompt,
            user_content_blocks,
            &model,
            prompt_lengths,
            DumpContextInfo {
                main_loop_tokens: 0, // caller should provide
                classifier_chars,
                classifier_tokens_est,
                transcript_entries: transcript_entries.len(),
                messages: messages.len(),
                action: action_compact,
                model: model.clone(),
            },
            get_two_stage_mode(config),
            always_on_thinking,
            session_id,
        )
        .await;
    }

    // Tool_use classifier path
    let (disable_thinking, thinking_padding) =
        get_classifier_thinking_config(&model, always_on_thinking);

    let opts = ClassifierQueryOptions {
        model: model.clone(),
        max_tokens: 4096 + thinking_padding,
        system: vec![TextBlockParam {
            block_type: "text".to_string(),
            text: system_prompt.clone(),
            cache_control: Some(serde_json::json!({"type": "ephemeral"})),
        }],
        temperature: 0.0,
        disable_thinking,
        messages: [
            prefix_messages,
            vec![MessageParam {
                role: "user".to_string(),
                content: serde_json::to_value(&user_content_blocks)
                    .unwrap_or(serde_json::Value::Null),
            }],
        ]
        .concat(),
        tools: Some(vec![yolo_classifier_tool_schema()]),
        tool_choice: Some(serde_json::json!({
            "type": "tool",
            "name": YOLO_CLASSIFIER_TOOL_NAME
        })),
        stop_sequences: None,
        query_source: "auto_mode".to_string(),
    };

    let start = Instant::now();
    match api.query(opts.clone()).await {
        Ok(result) => {
            let duration_ms = start.elapsed().as_millis() as u64;
            let usage = extract_usage(&result);
            let stage1_request_id = extract_request_id(&result);
            let stage1_msg_id = result.id.clone();

            // Extract tool use block
            let tool_use_block = extract_tool_use_block(&result.content, YOLO_CLASSIFIER_TOOL_NAME);
            if tool_use_block.is_none() {
                log_auto_mode_outcome(
                    AutoModeOutcome::ParseFailure,
                    &model,
                    Some(&AutoModeOutcomeExtra {
                        failure_kind: Some("no_tool_use".to_string()),
                        ..Default::default()
                    }),
                );
                return YoloClassifierResult {
                    should_block: true,
                    reason: "Classifier returned no tool use block - blocking for safety"
                        .to_string(),
                    model: model.clone(),
                    usage: Some(usage),
                    duration_ms: Some(duration_ms),
                    prompt_lengths: Some(prompt_lengths),
                    stage1_request_id,
                    stage1_msg_id: Some(stage1_msg_id),
                    ..Default::default()
                };
            }

            // Parse response
            let parsed = parse_classifier_response(tool_use_block.unwrap());
            if parsed.is_none() {
                log_auto_mode_outcome(
                    AutoModeOutcome::ParseFailure,
                    &model,
                    Some(&AutoModeOutcomeExtra {
                        failure_kind: Some("invalid_schema".to_string()),
                        ..Default::default()
                    }),
                );
                return YoloClassifierResult {
                    should_block: true,
                    reason: "Invalid classifier response - blocking for safety".to_string(),
                    model: model.clone(),
                    usage: Some(usage),
                    duration_ms: Some(duration_ms),
                    prompt_lengths: Some(prompt_lengths),
                    stage1_request_id,
                    stage1_msg_id: Some(stage1_msg_id),
                    ..Default::default()
                };
            }

            let p = parsed.unwrap();
            log_auto_mode_outcome(
                AutoModeOutcome::Success,
                &model,
                Some(&AutoModeOutcomeExtra {
                    duration_ms: Some(duration_ms),
                    ..Default::default()
                }),
            );
            YoloClassifierResult {
                thinking: if p.thinking.is_empty() {
                    None
                } else {
                    Some(p.thinking)
                },
                should_block: p.should_block,
                reason: if p.reason.is_empty() {
                    "No reason provided".to_string()
                } else {
                    p.reason
                },
                model: model.clone(),
                usage: Some(usage),
                duration_ms: Some(duration_ms),
                prompt_lengths: Some(prompt_lengths),
                stage1_request_id,
                stage1_msg_id: Some(stage1_msg_id),
                ..Default::default()
            }
        }
        Err(ClassifierError::Aborted) => {
            log_auto_mode_outcome(AutoModeOutcome::Interrupted, &model, None);
            YoloClassifierResult {
                should_block: true,
                reason: "Classifier request aborted".to_string(),
                model: model.clone(),
                unavailable: Some(true),
                ..Default::default()
            }
        }
        Err(e) => {
            let too_long = detect_prompt_too_long(&e);
            let error_dump_path = dump_error_prompts(
                &system_prompt,
                &user_prompt,
                &e,
                &DumpContextInfo {
                    main_loop_tokens: 0,
                    classifier_chars,
                    classifier_tokens_est,
                    transcript_entries: transcript_entries.len(),
                    messages: messages.len(),
                    action: action_compact,
                    model: model.clone(),
                },
                session_id,
            )
            .await;
            log_auto_mode_outcome(
                if too_long.is_some() {
                    AutoModeOutcome::TranscriptTooLong
                } else {
                    AutoModeOutcome::Error
                },
                &model,
                Some(&AutoModeOutcomeExtra {
                    classifier_tokens_est: Some(classifier_tokens_est),
                    transcript_actual_tokens: too_long.as_ref().map(|t| t.actual_tokens),
                    transcript_limit_tokens: too_long.as_ref().map(|t| t.limit_tokens),
                    ..Default::default()
                }),
            );
            YoloClassifierResult {
                should_block: true,
                reason: if too_long.is_some() {
                    "Classifier transcript exceeded context window".to_string()
                } else {
                    "Classifier unavailable - blocking for safety".to_string()
                },
                model: model.clone(),
                unavailable: Some(true),
                transcript_too_long: Some(too_long.is_some()),
                error_dump_path,
                ..Default::default()
            }
        }
    }
}

// ---------------------------------------------------------------------------
// Internal helpers
// ---------------------------------------------------------------------------

/// Extract text content from a list of content blocks.
fn extract_text_content(blocks: &[ContentBlock]) -> String {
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
fn extract_tool_use_block(blocks: &[ContentBlock], tool_name: &str) -> Option<serde_json::Value> {
    blocks.iter().find_map(|b| match b {
        ContentBlock::ToolUse { name, input } if name == tool_name => Some(input.clone()),
        _ => None,
    })
}

/// Parsed classifier response from tool_use block.
struct ParsedClassifierResponse {
    thinking: String,
    should_block: bool,
    reason: String,
}

/// Parse and validate classifier response from tool use block.
fn parse_classifier_response(input: serde_json::Value) -> Option<ParsedClassifierResponse> {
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
