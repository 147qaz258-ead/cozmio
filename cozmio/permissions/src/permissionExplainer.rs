//! Permission explanation generator.
//!
//! Uses a model (Haiku) with structured output to explain shell commands and
//! assess their risk level. Returns `None` when the feature is disabled, the
//! request is aborted, or an error occurs.

use serde::{Deserialize, Serialize};
use std::time::Instant;

// ---------------------------------------------------------------------------
// Risk level
// ---------------------------------------------------------------------------

/// Risk level assigned by the explainer model.
#[derive(Debug, Clone, Copy, PartialEq, Eq, Serialize, Deserialize)]
#[serde(rename_all = "UPPERCASE")]
pub enum RiskLevel {
    Low,
    Medium,
    High,
}

impl RiskLevel {
    /// Numeric value used for analytics events.
    pub fn numeric(&self) -> u8 {
        match self {
            RiskLevel::Low => 1,
            RiskLevel::Medium => 2,
            RiskLevel::High => 3,
        }
    }
}

// ---------------------------------------------------------------------------
// Error type codes for analytics
// ---------------------------------------------------------------------------

const ERROR_TYPE_PARSE: u8 = 1;
const ERROR_TYPE_NETWORK: u8 = 2;
const ERROR_TYPE_UNKNOWN: u8 = 3;

// ---------------------------------------------------------------------------
// Permission explanation
// ---------------------------------------------------------------------------

/// Structured explanation of a tool invocation's risk.
#[derive(Debug, Clone, Serialize, Deserialize)]
pub struct PermissionExplanation {
    pub risk_level: RiskLevel,
    pub explanation: String,
    pub reasoning: String,
    pub risk: String,
}

// ---------------------------------------------------------------------------
// Generate-explanation parameters
// ---------------------------------------------------------------------------

/// Parameters for `generate_permission_explanation`.
#[derive(Debug, Clone)]
pub struct GenerateExplanationParams {
    pub tool_name: String,
    pub tool_input: serde_json::Value,
    pub tool_description: Option<String>,
    pub messages: Option<Vec<Message>>,
    pub cancellation_token: tokio_util::sync::CancellationToken,
}

// ---------------------------------------------------------------------------
// Message types (minimal for conversation context extraction)
// ---------------------------------------------------------------------------

/// A conversation message (minimal representation for context extraction).
#[derive(Debug, Clone)]
pub enum Message {
    Assistant(AssistantMessage),
    Other,
}

/// An assistant message containing content blocks.
#[derive(Debug, Clone)]
pub struct AssistantMessage {
    pub content: Vec<ContentBlock>,
}

/// A content block within an assistant message.
#[derive(Debug, Clone)]
pub enum ContentBlock {
    Text { text: String },
    Other,
}

// ---------------------------------------------------------------------------
// Model / side-query stubs
// ---------------------------------------------------------------------------

/// Identifier for the model to use.
#[derive(Debug, Clone)]
pub struct ModelId(pub String);

/// Returns the model identifier for the main loop.
///
/// TODO: connect to the real model selection logic when that module is translated.
pub fn get_main_loop_model() -> ModelId {
    ModelId("claude-3-5-haiku-latest".to_string())
}

/// Parameters for a side query (structured-output LLM call).
#[derive(Debug, Clone)]
pub struct SideQueryParams {
    pub model: ModelId,
    pub system: String,
    pub messages: Vec<SideQueryMessage>,
    pub tools: Vec<ToolDefinition>,
    pub tool_choice: ToolChoice,
    pub cancellation_token: tokio_util::sync::CancellationToken,
    pub query_source: String,
}

/// A single message in a side query.
#[derive(Debug, Clone)]
pub struct SideQueryMessage {
    pub role: String,
    pub content: String,
}

/// A tool definition for structured output.
#[derive(Debug, Clone, Serialize)]
pub struct ToolDefinition {
    pub name: String,
    pub description: String,
    pub input_schema: serde_json::Value,
}

/// Tool choice specification.
#[derive(Debug, Clone)]
pub enum ToolChoice {
    Named { name: String },
}

/// Response from a side query.
#[derive(Debug, Clone)]
pub struct SideQueryResponse {
    pub content: Vec<ResponseContentBlock>,
    pub stop_reason: Option<String>,
}

/// A content block in the side-query response.
#[derive(Debug, Clone)]
pub enum ResponseContentBlock {
    ToolUse { input: serde_json::Value },
    Other,
}

/// Executes a side query against the model API.
///
/// TODO: connect to the real API client when that module is translated.
pub async fn side_query(
    params: SideQueryParams,
) -> Result<SideQueryResponse, Box<dyn std::error::Error + Send + Sync>> {
    // Stub: return an empty response so the explainer gracefully returns None.
    let _ = params;
    Ok(SideQueryResponse {
        content: vec![],
        stop_reason: Some("end_turn".to_string()),
    })
}

// ---------------------------------------------------------------------------
// Global config stub
// ---------------------------------------------------------------------------

/// Global configuration (minimal subset needed by the explainer).
#[derive(Debug, Clone)]
pub struct GlobalConfig {
    pub permission_explainer_enabled: bool,
}

impl Default for GlobalConfig {
    fn default() -> Self {
        Self {
            permission_explainer_enabled: true,
        }
    }
}

/// Returns the global config.
///
/// TODO: connect to the real config loader when that module is translated.
pub fn get_global_config() -> GlobalConfig {
    GlobalConfig::default()
}

// ---------------------------------------------------------------------------
// Analytics stubs
// ---------------------------------------------------------------------------

/// Sanitizes a tool name for use in analytics (replaces non-alphanumeric
/// characters with underscores).
pub fn sanitize_tool_name_for_analytics(tool_name: &str) -> String {
    tool_name
        .chars()
        .map(|c| if c.is_alphanumeric() { c } else { '_' })
        .collect()
}

/// Logs an analytics event.
///
/// TODO: connect to the real analytics pipeline when that module is translated.
pub fn log_event(event_name: &str, properties: &[(&str, serde_json::Value)]) {
    let props: String = properties
        .iter()
        .map(|(k, v)| format!("{}={}", k, v))
        .collect::<Vec<_>>()
        .join(", ");
    tracing::debug!(event = event_name, properties = %props, "analytics event");
}

// ---------------------------------------------------------------------------
// Tool definition for structured output
// ---------------------------------------------------------------------------

/// The `explain_command` tool definition used for forced structured output.
fn explain_command_tool() -> ToolDefinition {
    let schema = serde_json::json!({
        "type": "object",
        "properties": {
            "explanation": {
                "type": "string",
                "description": "What this command does (1-2 sentences)"
            },
            "reasoning": {
                "type": "string",
                "description": "Why YOU are running this command. Start with \"I\" - e.g. \"I need to check the file contents\""
            },
            "risk": {
                "type": "string",
                "description": "What could go wrong, under 15 words"
            },
            "riskLevel": {
                "type": "string",
                "enum": ["LOW", "MEDIUM", "HIGH"],
                "description": "LOW (safe dev workflows), MEDIUM (recoverable changes), HIGH (dangerous/irreversible)"
            }
        },
        "required": ["explanation", "reasoning", "risk", "riskLevel"]
    });

    ToolDefinition {
        name: "explain_command".to_string(),
        description: "Provide an explanation of a shell command".to_string(),
        input_schema: schema,
    }
}

// ---------------------------------------------------------------------------
// Risk assessment schema (validation)
// ---------------------------------------------------------------------------

/// Parsed risk assessment from the model's tool-use output.
#[derive(Debug, Clone, Serialize, Deserialize)]
struct RiskAssessment {
    risk_level: RiskLevel,
    explanation: String,
    reasoning: String,
    risk: String,
}

/// Attempts to parse a risk assessment from a JSON value.
fn parse_risk_assessment(input: &serde_json::Value) -> Option<RiskAssessment> {
    serde_json::from_value(input.clone()).ok()
}

// ---------------------------------------------------------------------------
// Helpers
// ---------------------------------------------------------------------------

const SYSTEM_PROMPT: &str = "Analyze shell commands and explain what they do, why you're running them, and potential risks.";

/// Formats tool input for display in the prompt.
fn format_tool_input(input: &serde_json::Value) -> String {
    match input {
        serde_json::Value::String(s) => s.clone(),
        _ => serde_json::to_string_pretty(input).unwrap_or_else(|_| input.to_string()),
    }
}

/// Extracts recent conversation context from messages for the explainer.
///
/// Returns a summary of recent assistant messages to provide context for "why"
/// this command is being run. Takes at most the last 3 assistant messages and
/// truncates to `max_chars` total.
fn extract_conversation_context(messages: &[Message], max_chars: usize) -> String {
    let assistant_messages: Vec<&AssistantMessage> = messages
        .iter()
        .rev()
        .filter_map(|m| match m {
            Message::Assistant(a) => Some(a),
            _ => None,
        })
        .take(3)
        .collect();

    let mut context_parts: Vec<String> = Vec::new();
    let mut total_chars: usize = 0;

    // Process in reverse order (oldest first) so we can unshift
    for msg in assistant_messages.into_iter().rev() {
        let text_blocks: String = msg
            .content
            .iter()
            .filter_map(|c| match c {
                ContentBlock::Text { text } => Some(text.as_str()),
                _ => None,
            })
            .collect::<Vec<_>>()
            .join(" ");

        if !text_blocks.is_empty() && total_chars < max_chars {
            let remaining = max_chars - total_chars;
            let truncated = if text_blocks.len() > remaining {
                format!("{}...", &text_blocks[..remaining])
            } else {
                text_blocks.clone()
            };
            context_parts.push(truncated.clone());
            total_chars += truncated.len();
        }
    }

    context_parts.join("\n\n")
}

// ---------------------------------------------------------------------------
// Feature toggle
// ---------------------------------------------------------------------------

/// Check if the permission explainer feature is enabled.
///
/// Enabled by default; users can opt out via config.
pub fn is_permission_explainer_enabled() -> bool {
    get_global_config().permission_explainer_enabled
}

// ---------------------------------------------------------------------------
// Main entry point
// ---------------------------------------------------------------------------

/// Generate a permission explanation using a model with structured output.
///
/// Returns `None` if the feature is disabled, the request is aborted, or an
/// error occurs.
pub async fn generate_permission_explanation(
    params: GenerateExplanationParams,
) -> Option<PermissionExplanation> {
    // Check if feature is enabled
    if !is_permission_explainer_enabled() {
        return None;
    }

    let start_time = Instant::now();

    let tool_name_for_log = params.tool_name.clone();
    let result = generate_explanation_inner(params, start_time).await;

    match result {
        Ok(explanation) => explanation,
        Err(err) => {
            let latency_ms = start_time.elapsed().as_millis() as u64;

            // Don't log aborted requests as errors
            // (Cancellation is checked via the token, not via error type)
            tracing::debug!("Permission explainer error: {}", err);

            let error_type = if is_network_error(&err) {
                ERROR_TYPE_NETWORK
            } else {
                ERROR_TYPE_UNKNOWN
            };

            log_event(
                "tengu_permission_explainer_error",
                &[
                    (
                        "tool_name",
                        serde_json::Value::String(sanitize_tool_name_for_analytics(
                            &tool_name_for_log,
                        )),
                    ),
                    ("error_type", serde_json::Value::Number(error_type.into())),
                    ("latency_ms", serde_json::Value::Number(latency_ms.into())),
                ],
            );

            None
        }
    }
}

/// Inner implementation that can return errors.
async fn generate_explanation_inner(
    params: GenerateExplanationParams,
    start_time: Instant,
) -> Result<Option<PermissionExplanation>, Box<dyn std::error::Error + Send + Sync>> {
    let GenerateExplanationParams {
        tool_name,
        tool_input,
        tool_description,
        messages,
        cancellation_token,
    } = params;

    let formatted_input = format_tool_input(&tool_input);
    let conversation_context = messages
        .as_ref()
        .map(|msgs| extract_conversation_context(msgs, 1000))
        .unwrap_or_default();

    let mut user_prompt = format!("Tool: {}\n", tool_name);
    if let Some(desc) = &tool_description {
        user_prompt.push_str(&format!("Description: {}\n", desc));
    }
    user_prompt.push_str("Input:\n");
    user_prompt.push_str(&formatted_input);
    if !conversation_context.is_empty() {
        user_prompt.push_str(&format!(
            "\nRecent conversation context:\n{}",
            conversation_context
        ));
    }
    user_prompt.push_str("\n\nExplain this command in context.");

    let model = get_main_loop_model();

    // Use sideQuery with forced tool choice for guaranteed structured output
    let response = side_query(SideQueryParams {
        model,
        system: SYSTEM_PROMPT.to_string(),
        messages: vec![SideQueryMessage {
            role: "user".to_string(),
            content: user_prompt,
        }],
        tools: vec![explain_command_tool()],
        tool_choice: ToolChoice::Named {
            name: "explain_command".to_string(),
        },
        cancellation_token: cancellation_token.clone(),
        query_source: "permission_explainer".to_string(),
    })
    .await?;

    let latency_ms = start_time.elapsed().as_millis() as u64;
    tracing::debug!(
        latency_ms,
        stop_reason = ?response.stop_reason,
        "Permission explainer: API returned"
    );

    // Extract structured data from tool use block
    for block in &response.content {
        if let ResponseContentBlock::ToolUse { input } = block {
            tracing::debug!(
                tool_input = %serde_json::to_string(input).unwrap_or_default().chars().take(500).collect::<String>(),
                "Permission explainer: tool input"
            );

            let assessment = parse_risk_assessment(input);

            if let Some(assessment) = assessment {
                let explanation = PermissionExplanation {
                    risk_level: assessment.risk_level,
                    explanation: assessment.explanation,
                    reasoning: assessment.reasoning,
                    risk: assessment.risk,
                };

                log_event(
                    "tengu_permission_explainer_generated",
                    &[
                        (
                            "tool_name",
                            serde_json::Value::String(sanitize_tool_name_for_analytics(&tool_name)),
                        ),
                        (
                            "risk_level",
                            serde_json::Value::Number(explanation.risk_level.numeric().into()),
                        ),
                        ("latency_ms", serde_json::Value::Number(latency_ms.into())),
                    ],
                );
                tracing::debug!(
                    risk_level = ?explanation.risk_level,
                    tool_name = %tool_name,
                    latency_ms,
                    "Permission explainer: generated"
                );

                return Ok(Some(explanation));
            }
        }
    }

    // No valid JSON in response
    log_event(
        "tengu_permission_explainer_error",
        &[
            (
                "tool_name",
                serde_json::Value::String(sanitize_tool_name_for_analytics(&tool_name)),
            ),
            (
                "error_type",
                serde_json::Value::Number(ERROR_TYPE_PARSE.into()),
            ),
            ("latency_ms", serde_json::Value::Number(latency_ms.into())),
        ],
    );
    tracing::debug!("Permission explainer: no parsed output in response");

    Ok(None)
}

/// Heuristic: does this error look like a network / transport error?
fn is_network_error(err: &Box<dyn std::error::Error + Send + Sync>) -> bool {
    let msg = err.to_string().to_lowercase();
    msg.contains("connection")
        || msg.contains("timeout")
        || msg.contains("network")
        || msg.contains("abort")
}
