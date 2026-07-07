//! Helper utilities for hook responses, argument substitution, and
//! structured output enforcement.

use serde::{Deserialize, Serialize};

// ---------------------------------------------------------------------------
// Hook response type
// ---------------------------------------------------------------------------

/// Structured response returned by verification / condition-check hooks.
#[derive(Debug, Clone, Serialize, Deserialize, PartialEq)]
pub struct HookResponse {
    /// Whether the condition was met.
    pub ok: bool,
    /// Reason, if the condition was not met.
    #[serde(skip_serializing_if = "Option::is_none")]
    pub reason: Option<String>,
}

// ---------------------------------------------------------------------------
// Argument substitution
// ---------------------------------------------------------------------------

/// Add hook input JSON to a prompt, replacing `$ARGUMENTS` placeholders.
///
/// Supports:
/// - `$ARGUMENTS` — replaced with the entire JSON input
/// - `$ARGUMENTS[0]`, `$ARGUMENTS[1]`, … — replaced with the corresponding
///   positional element when `json_input` is a JSON array
/// - `$0`, `$1`, … — shorthand for `$ARGUMENTS[0]`, `$ARGUMENTS[1]`, …
pub fn add_arguments_to_prompt(prompt: &str, json_input: &str) -> String {
    // Replace $ARGUMENTS[<index>] and shorthand $<digit> first.
    let mut result = prompt.to_owned();

    // Try to parse as an array for indexed access.
    let as_array: Option<Vec<serde_json::Value>> = serde_json::from_str(json_input).ok();

    if let Some(ref arr) = as_array {
        for (i, val) in arr.iter().enumerate() {
            let indexed = format!("$ARGUMENTS[{}]", i);
            let shorthand = format!("${}", i);
            let text = value_to_string(val);
            result = result.replace(&indexed, &text);
            result = result.replace(&shorthand, &text);
        }
    }

    // Replace bare $ARGUMENTS with the full input.
    result = result.replace("$ARGUMENTS", json_input);

    result
}

/// Convert a serde_json::Value to a display string for substitution.
fn value_to_string(val: &serde_json::Value) -> String {
    match val {
        serde_json::Value::String(s) => s.clone(),
        other => other.to_string(),
    }
}

// ---------------------------------------------------------------------------
// Synthetic output tool constants
// ---------------------------------------------------------------------------

/// Tool name used for structured output enforcement.
pub const SYNTHETIC_OUTPUT_TOOL_NAME: &str = "HookStructuredOutput";

/// Prompt instructing the model to call the structured output tool exactly once.
pub const SYNTHETIC_OUTPUT_TOOL_PROMPT: &str =
    "Use this tool to return your verification result. You MUST call this tool exactly once at the end of your response.";

// ---------------------------------------------------------------------------
// Structured output tool
// ---------------------------------------------------------------------------

/// A tool definition that forces the model to produce a structured
/// [`HookResponse`] instead of free-form text.
#[derive(Debug, Clone)]
pub struct StructuredOutputTool {
    pub name: &'static str,
    pub description: &'static str,
    pub prompt: &'static str,
}

impl StructuredOutputTool {
    pub fn new() -> Self {
        Self {
            name: SYNTHETIC_OUTPUT_TOOL_NAME,
            description: "Structured output tool for hook verification results",
            prompt: SYNTHETIC_OUTPUT_TOOL_PROMPT,
        }
    }

    /// Returns the JSON Schema that describes the expected input.
    pub fn input_json_schema(&self) -> serde_json::Value {
        serde_json::json!({
            "type": "object",
            "properties": {
                "ok": {
                    "type": "boolean",
                    "description": "Whether the condition was met",
                },
                "reason": {
                    "type": "string",
                    "description": "Reason, if the condition was not met",
                },
            },
            "required": ["ok"],
            "additionalProperties": false,
        })
    }
}

impl Default for StructuredOutputTool {
    fn default() -> Self {
        Self::new()
    }
}

// ---------------------------------------------------------------------------
// Structured output enforcement
// ---------------------------------------------------------------------------

/// Configuration for registering a structured-output enforcement hook.
#[derive(Debug, Clone)]
pub struct StructuredOutputEnforcementConfig {
    /// Session ID to scope the enforcement hook to.
    pub session_id: String,
    /// Timeout in milliseconds for the enforcement hook.
    pub timeout_ms: u64,
    /// The error message shown to the model when it stops without calling
    /// the structured output tool.
    pub error_message: String,
}

impl StructuredOutputEnforcementConfig {
    pub fn new(session_id: String) -> Self {
        Self {
            session_id,
            timeout_ms: 5000,
            error_message: format!(
                "You MUST call the {} tool to complete this request. Call this tool now.",
                SYNTHETIC_OUTPUT_TOOL_NAME,
            ),
        }
    }
}

// ---------------------------------------------------------------------------
// Tests
// ---------------------------------------------------------------------------

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn hook_response_serialization_roundtrip() {
        let resp = HookResponse {
            ok: true,
            reason: None,
        };
        let json = serde_json::to_string(&resp).expect("serialize");
        let back: HookResponse = serde_json::from_str(&json).expect("deserialize");
        assert_eq!(resp, back);
    }

    #[test]
    fn hook_response_with_reason() {
        let resp = HookResponse {
            ok: false,
            reason: Some("condition not met".into()),
        };
        let json = serde_json::to_string(&resp).expect("serialize");
        let back: HookResponse = serde_json::from_str(&json).expect("deserialize");
        assert_eq!(resp, back);
    }

    #[test]
    fn add_arguments_replaces_dollar_arguments() {
        let prompt = "Input: $ARGUMENTS";
        let result = add_arguments_to_prompt(prompt, r#"{"key":"val"}"#);
        assert_eq!(result, r#"Input: {"key":"val"}"#);
    }

    #[test]
    fn add_arguments_indexed_access() {
        let prompt = "First: $ARGUMENTS[0], Second: $0";
        let result = add_arguments_to_prompt(prompt, r#"["hello","world"]"#);
        assert_eq!(result, "First: hello, Second: hello");
    }

    #[test]
    fn add_arguments_shorthand_index() {
        let prompt = "$0 and $1";
        let result = add_arguments_to_prompt(prompt, r#"["a","b"]"#);
        assert_eq!(result, "a and b");
    }

    #[test]
    fn structured_output_tool_schema() {
        let tool = StructuredOutputTool::new();
        let schema = tool.input_json_schema();
        assert_eq!(schema["type"], "object");
        assert_eq!(schema["required"], serde_json::json!(["ok"]));
    }

    #[test]
    fn enforcement_config_default_message() {
        let config = StructuredOutputEnforcementConfig::new("sess-1".into());
        assert!(config.error_message.contains(SYNTHETIC_OUTPUT_TOOL_NAME));
        assert_eq!(config.timeout_ms, 5000);
    }
}
