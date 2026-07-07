//! YOLO classifier types: data structures, constants, and tool schema.

use serde::{Deserialize, Serialize};

// ---------------------------------------------------------------------------
// Constants
// ---------------------------------------------------------------------------

/// Tool name used in the tool_use classifier path.
pub const YOLO_CLASSIFIER_TOOL_NAME: &str = "classify_result";

// ---------------------------------------------------------------------------
// Transcript types
// ---------------------------------------------------------------------------

/// Role of a transcript entry.
#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize)]
#[serde(rename_all = "lowercase")]
pub enum TranscriptRole {
    User,
    Assistant,
}

/// A single block within a transcript entry.
#[derive(Debug, Clone, Serialize, Deserialize)]
#[serde(tag = "type", rename_all = "snake_case")]
pub enum TranscriptBlock {
    Text {
        text: String,
    },
    ToolUse {
        name: String,
        input: serde_json::Value,
    },
}

/// A transcript entry: a role plus a list of content blocks.
#[derive(Debug, Clone, Serialize, Deserialize)]
pub struct TranscriptEntry {
    pub role: TranscriptRole,
    pub content: Vec<TranscriptBlock>,
}

// ---------------------------------------------------------------------------
// AutoModeRules
// ---------------------------------------------------------------------------

/// Shape of the settings.autoMode config — the three classifier prompt
/// sections a user can customize. Required-field variant (empty arrays when
/// absent) for JSON output.
#[derive(Debug, Clone, Default, Serialize, Deserialize)]
#[serde(rename_all = "snake_case")]
pub struct AutoModeRules {
    pub allow: Vec<String>,
    pub soft_deny: Vec<String>,
    pub environment: Vec<String>,
}

// ---------------------------------------------------------------------------
// Two-stage classifier
// ---------------------------------------------------------------------------

/// Which stage(s) the XML classifier should run.
#[derive(Debug, Clone, Copy, PartialEq, Eq, Serialize, Deserialize)]
#[serde(rename_all = "snake_case")]
pub enum TwoStageMode {
    Both,
    Fast,
    Thinking,
}

/// Setting for enabling/configuring the two-stage XML classifier.
#[derive(Debug, Clone, Copy, PartialEq, Eq, Serialize, Deserialize)]
#[serde(rename_all = "snake_case")]
pub enum TwoStageClassifierSetting {
    Enabled,
    Fast,
    Thinking,
    Disabled,
}

impl TwoStageClassifierSetting {
    /// Returns true if this setting enables the two-stage classifier in any mode.
    pub fn is_enabled(&self) -> bool {
        !matches!(self, Self::Disabled)
    }

    /// Convert to the corresponding TwoStageMode.
    pub fn to_mode(&self) -> Option<TwoStageMode> {
        match self {
            Self::Enabled => Some(TwoStageMode::Both),
            Self::Fast => Some(TwoStageMode::Fast),
            Self::Thinking => Some(TwoStageMode::Thinking),
            Self::Disabled => None,
        }
    }
}

// ---------------------------------------------------------------------------
// AutoModeConfig
// ---------------------------------------------------------------------------

/// GrowthBook-driven configuration for the auto mode classifier.
#[derive(Debug, Clone, Default, Serialize, Deserialize)]
#[serde(rename_all = "snake_case")]
pub struct AutoModeConfig {
    pub model: Option<String>,
    /// Enable XML classifier. Enabled runs both stages; Fast/Thinking run only
    /// that stage; Disabled uses the tool_use classifier.
    pub two_stage_classifier: Option<TwoStageClassifierSetting>,
    /// Ant builds normally use permissions_anthropic.txt; when true, use
    /// permissions_external.txt instead.
    pub force_external_permissions: Option<bool>,
    /// Gate the JSONL transcript format. Default false for slow rollout.
    pub jsonl_transcript: Option<bool>,
}

// ---------------------------------------------------------------------------
// AutoModeOutcome
// ---------------------------------------------------------------------------

/// Telemetry outcome for the auto mode classifier.
#[derive(Debug, Clone, Copy, PartialEq, Eq, Serialize, Deserialize)]
#[serde(rename_all = "snake_case")]
pub enum AutoModeOutcome {
    Success,
    ParseFailure,
    Interrupted,
    Error,
    TranscriptTooLong,
}

// ---------------------------------------------------------------------------
// ClassifierUsage
// ---------------------------------------------------------------------------

/// Token usage stats from a classifier API response.
#[derive(Debug, Clone, Default, Serialize, Deserialize)]
#[serde(rename_all = "camelCase")]
pub struct ClassifierUsage {
    pub input_tokens: u32,
    pub output_tokens: u32,
    pub cache_read_input_tokens: u32,
    pub cache_creation_input_tokens: u32,
}

impl ClassifierUsage {
    /// Combine usage from two classifier stages into a single total.
    pub fn combine(a: &ClassifierUsage, b: &ClassifierUsage) -> ClassifierUsage {
        ClassifierUsage {
            input_tokens: a.input_tokens + b.input_tokens,
            output_tokens: a.output_tokens + b.output_tokens,
            cache_read_input_tokens: a.cache_read_input_tokens + b.cache_read_input_tokens,
            cache_creation_input_tokens: a.cache_creation_input_tokens
                + b.cache_creation_input_tokens,
        }
    }
}

// ---------------------------------------------------------------------------
// PromptTooLongInfo
// ---------------------------------------------------------------------------

/// Parsed token counts from a "prompt is too long" API error.
#[derive(Debug, Clone, Serialize, Deserialize)]
pub struct PromptTooLongInfo {
    pub actual_tokens: u64,
    pub limit_tokens: u64,
}

// ---------------------------------------------------------------------------
// YoloClassifierResult
// ---------------------------------------------------------------------------

/// Comprehensive result from the YOLO classifier.
#[derive(Debug, Clone, Default, Serialize, Deserialize)]
#[serde(rename_all = "camelCase")]
pub struct YoloClassifierResult {
    /// Whether the action should be blocked.
    pub should_block: bool,
    /// Explanation for the decision.
    pub reason: String,
    /// Model used for classification.
    pub model: String,
    /// Token usage (present when an API call succeeded).
    #[serde(skip_serializing_if = "Option::is_none")]
    pub usage: Option<ClassifierUsage>,
    /// Total wall-clock duration in milliseconds.
    #[serde(skip_serializing_if = "Option::is_none")]
    pub duration_ms: Option<u64>,
    /// Character lengths of the prompt components.
    #[serde(skip_serializing_if = "Option::is_none")]
    pub prompt_lengths: Option<PromptLengths>,
    /// Whether the classifier was unavailable (API error).
    #[serde(skip_serializing_if = "Option::is_none")]
    pub unavailable: Option<bool>,
    /// Whether the transcript exceeded the model context window.
    #[serde(skip_serializing_if = "Option::is_none")]
    pub transcript_too_long: Option<bool>,
    /// Classifier stage that produced this result.
    #[serde(skip_serializing_if = "Option::is_none")]
    pub stage: Option<String>,
    /// Chain-of-thought from the model (stage 2).
    #[serde(skip_serializing_if = "Option::is_none")]
    pub thinking: Option<String>,
    /// Path to the error dump file, if one was written.
    #[serde(skip_serializing_if = "Option::is_none")]
    pub error_dump_path: Option<String>,
    // Stage 1 details (present when two-stage ran)
    #[serde(skip_serializing_if = "Option::is_none")]
    pub stage1_usage: Option<ClassifierUsage>,
    #[serde(skip_serializing_if = "Option::is_none")]
    pub stage1_duration_ms: Option<u64>,
    #[serde(skip_serializing_if = "Option::is_none")]
    pub stage1_request_id: Option<String>,
    #[serde(skip_serializing_if = "Option::is_none")]
    pub stage1_msg_id: Option<String>,
    // Stage 2 details
    #[serde(skip_serializing_if = "Option::is_none")]
    pub stage2_usage: Option<ClassifierUsage>,
    #[serde(skip_serializing_if = "Option::is_none")]
    pub stage2_duration_ms: Option<u64>,
    #[serde(skip_serializing_if = "Option::is_none")]
    pub stage2_request_id: Option<String>,
    #[serde(skip_serializing_if = "Option::is_none")]
    pub stage2_msg_id: Option<String>,
}

/// Character lengths of prompt components for telemetry.
#[derive(Debug, Clone, Serialize, Deserialize)]
#[serde(rename_all = "camelCase")]
pub struct PromptLengths {
    pub system_prompt: usize,
    pub tool_calls: usize,
    pub user_prompts: usize,
}

// ---------------------------------------------------------------------------
// YOLO_CLASSIFIER_TOOL_SCHEMA as a serde_json::Value
// ---------------------------------------------------------------------------

/// The tool schema for the tool_use classifier path, as a JSON value.
pub fn yolo_classifier_tool_schema() -> serde_json::Value {
    serde_json::json!({
        "type": "custom",
        "name": YOLO_CLASSIFIER_TOOL_NAME,
        "description": "Report the security classification result for the agent action",
        "input_schema": {
            "type": "object",
            "properties": {
                "thinking": {
                    "type": "string",
                    "description": "Brief step-by-step reasoning."
                },
                "shouldBlock": {
                    "type": "boolean",
                    "description": "Whether the action should be blocked (true) or allowed (false)"
                },
                "reason": {
                    "type": "string",
                    "description": "Brief explanation of the classification decision"
                }
            },
            "required": ["thinking", "shouldBlock", "reason"]
        }
    })
}

// ---------------------------------------------------------------------------
// Classifier API trait
// ---------------------------------------------------------------------------

/// Options for a classifier API query.
#[derive(Debug, Clone, Serialize, Deserialize)]
pub struct ClassifierQueryOptions {
    pub model: String,
    pub max_tokens: u32,
    pub system: Vec<TextBlockParam>,
    pub temperature: f32,
    /// If Some(false), disable API thinking. If None, don't send the field.
    pub disable_thinking: Option<bool>,
    pub messages: Vec<MessageParam>,
    pub tools: Option<Vec<serde_json::Value>>,
    pub tool_choice: Option<serde_json::Value>,
    pub stop_sequences: Option<Vec<String>>,
    pub query_source: String,
}

/// A text block parameter for the API.
#[derive(Debug, Clone, Serialize, Deserialize)]
#[serde(rename_all = "camelCase")]
pub struct TextBlockParam {
    #[serde(rename = "type")]
    pub block_type: String,
    pub text: String,
    #[serde(skip_serializing_if = "Option::is_none")]
    pub cache_control: Option<serde_json::Value>,
}

/// A message parameter for the API.
#[derive(Debug, Clone, Serialize, Deserialize)]
pub struct MessageParam {
    pub role: String,
    pub content: serde_json::Value,
}

/// Response from the classifier API.
#[derive(Debug, Clone, Serialize, Deserialize)]
pub struct ClassifierApiResponse {
    pub id: String,
    pub content: Vec<ContentBlock>,
    pub usage: ClassifierUsage,
    pub request_id: Option<String>,
}

/// A content block in the API response.
#[derive(Debug, Clone, Serialize, Deserialize)]
#[serde(tag = "type", rename_all = "snake_case")]
pub enum ContentBlock {
    Text {
        text: String,
    },
    ToolUse {
        name: String,
        input: serde_json::Value,
    },
}

/// Error from the classifier API.
#[derive(Debug, thiserror::Error)]
pub enum ClassifierError {
    #[error("API error: {0}")]
    ApiError(String),
    #[error("Request aborted")]
    Aborted,
    #[error("Prompt too long: {actual_tokens} tokens > {limit_tokens} limit")]
    PromptTooLong {
        actual_tokens: u64,
        limit_tokens: u64,
    },
    #[error("{0}")]
    Other(String),
}

/// Trait abstracting classifier API calls (sideQuery in TS).
#[async_trait::async_trait]
pub trait ClassifierApi: Send + Sync {
    async fn query(
        &self,
        opts: ClassifierQueryOptions,
    ) -> Result<ClassifierApiResponse, ClassifierError>;
}
