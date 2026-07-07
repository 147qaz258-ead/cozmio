//! Serde-based schema types for hooks configuration.
//!
//! Translates the original TypeScript Zod schemas into Rust structs and enums
//! that serialize/deserialize from the same JSON shapes. Uses `#[serde(tag =
//! "type")]` for the discriminated-union `HookCommand` enum and
//! `#[serde(rename_all = "camelCase")]` for field naming.
//!
//! The inner struct variants do NOT contain a `type` field — the enum's
//! `#[serde(tag = "type")]` attribute handles the `"type"` discriminator
//! automatically.

use std::collections::HashMap;

use serde::{Deserialize, Serialize};

// ---------------------------------------------------------------------------
// ShellType
// ---------------------------------------------------------------------------

/// Supported shell interpreters for command hooks.
#[derive(Debug, Clone, Serialize, Deserialize, PartialEq, Eq)]
#[serde(rename_all = "lowercase")]
pub enum ShellType {
    Bash,
    Powershell,
}

// ---------------------------------------------------------------------------
// Hook command variants (no `type` field — handled by enum tag)
// ---------------------------------------------------------------------------

/// A hook that executes a shell command.
#[derive(Debug, Clone, Serialize, Deserialize, PartialEq)]
#[serde(rename_all = "camelCase")]
pub struct BashCommandHook {
    /// The shell command to run.
    pub command: String,

    /// Optional condition expression (serialized as `"if"`).
    #[serde(rename = "if", skip_serializing_if = "Option::is_none")]
    pub if_condition: Option<String>,

    /// Shell interpreter. Defaults to bash when absent.
    #[serde(skip_serializing_if = "Option::is_none")]
    pub shell: Option<ShellType>,

    /// Timeout in seconds.
    #[serde(skip_serializing_if = "Option::is_none")]
    pub timeout: Option<u64>,

    /// Status message shown while the hook runs.
    #[serde(skip_serializing_if = "Option::is_none")]
    pub status_message: Option<String>,

    /// Run only once per session.
    #[serde(skip_serializing_if = "Option::is_none")]
    pub once: Option<bool>,

    /// Run asynchronously (do not block the triggering action).
    #[serde(rename = "async", skip_serializing_if = "Option::is_none")]
    pub r#async: Option<bool>,

    /// Re-wake the session after an async hook completes.
    #[serde(skip_serializing_if = "Option::is_none")]
    pub async_rewake: Option<bool>,
}

/// A hook that sends a prompt to an LLM.
#[derive(Debug, Clone, Serialize, Deserialize, PartialEq)]
#[serde(rename_all = "camelCase")]
pub struct PromptHook {
    /// The prompt text sent to the model.
    pub prompt: String,

    #[serde(rename = "if", skip_serializing_if = "Option::is_none")]
    pub if_condition: Option<String>,

    #[serde(skip_serializing_if = "Option::is_none")]
    pub timeout: Option<u64>,

    /// Model identifier override.
    #[serde(skip_serializing_if = "Option::is_none")]
    pub model: Option<String>,

    #[serde(skip_serializing_if = "Option::is_none")]
    pub status_message: Option<String>,

    #[serde(skip_serializing_if = "Option::is_none")]
    pub once: Option<bool>,
}

/// A hook that sends an HTTP request.
#[derive(Debug, Clone, Serialize, Deserialize, PartialEq)]
#[serde(rename_all = "camelCase")]
pub struct HttpHook {
    /// The URL to send the request to.
    pub url: String,

    #[serde(rename = "if", skip_serializing_if = "Option::is_none")]
    pub if_condition: Option<String>,

    #[serde(skip_serializing_if = "Option::is_none")]
    pub timeout: Option<u64>,

    /// Additional HTTP headers.
    #[serde(skip_serializing_if = "Option::is_none")]
    pub headers: Option<HashMap<String, String>>,

    /// Environment variable names whose values are included in the request.
    #[serde(skip_serializing_if = "Option::is_none")]
    pub allowed_env_vars: Option<Vec<String>>,

    #[serde(skip_serializing_if = "Option::is_none")]
    pub status_message: Option<String>,

    #[serde(skip_serializing_if = "Option::is_none")]
    pub once: Option<bool>,
}

/// A hook that spawns a sub-agent with a prompt.
#[derive(Debug, Clone, Serialize, Deserialize, PartialEq)]
#[serde(rename_all = "camelCase")]
pub struct AgentHook {
    /// The prompt text for the sub-agent.
    pub prompt: String,

    #[serde(rename = "if", skip_serializing_if = "Option::is_none")]
    pub if_condition: Option<String>,

    #[serde(skip_serializing_if = "Option::is_none")]
    pub timeout: Option<u64>,

    /// Model identifier override.
    #[serde(skip_serializing_if = "Option::is_none")]
    pub model: Option<String>,

    #[serde(skip_serializing_if = "Option::is_none")]
    pub status_message: Option<String>,

    #[serde(skip_serializing_if = "Option::is_none")]
    pub once: Option<bool>,
}

// ---------------------------------------------------------------------------
// HookCommand discriminated union
// ---------------------------------------------------------------------------

/// Discriminated union of all hook command types.
///
/// Serialized with `#[serde(tag = "type")]` so the `"type"` field determines
/// which variant is used during deserialization. The inner struct variants do
/// NOT contain a `type` field — serde injects it from the tag.
#[derive(Debug, Clone, Serialize, Deserialize, PartialEq)]
#[serde(tag = "type", rename_all = "camelCase")]
pub enum HookCommand {
    #[serde(rename = "command")]
    Command(BashCommandHook),
    #[serde(rename = "prompt")]
    Prompt(PromptHook),
    #[serde(rename = "http")]
    Http(HttpHook),
    #[serde(rename = "agent")]
    Agent(AgentHook),
}

// ---------------------------------------------------------------------------
// HookMatcher and HooksSettings
// ---------------------------------------------------------------------------

/// A matcher entry within a hook event, grouping related hooks.
#[derive(Debug, Clone, Serialize, Deserialize, PartialEq)]
#[serde(rename_all = "camelCase")]
pub struct HookMatcher {
    /// Optional pattern that tool invocations are matched against.
    #[serde(skip_serializing_if = "Option::is_none")]
    pub matcher: Option<String>,

    /// The hooks to run when the matcher matches.
    pub hooks: Vec<HookCommand>,
}

/// Hooks settings keyed by event name (e.g. `"PreToolUse"`, `"SessionStart"`).
pub type HooksSettings = HashMap<String, Vec<HookMatcher>>;

// ---------------------------------------------------------------------------
// Tests
// ---------------------------------------------------------------------------

#[cfg(test)]
mod tests {
    use super::*;

    fn base_command_hook() -> BashCommandHook {
        BashCommandHook {
            command: "echo hello".into(),
            if_condition: None,
            shell: None,
            timeout: None,
            status_message: None,
            once: None,
            r#async: None,
            async_rewake: None,
        }
    }

    #[test]
    fn serialize_and_deserialize_variants() {
        // Command variant
        let json = r#"{"type":"command","command":"ls","shell":"powershell"}"#;
        let cmd: HookCommand = serde_json::from_str(json).expect("deserialize command");
        match &cmd {
            HookCommand::Command(h) => {
                assert_eq!(h.command, "ls");
                assert_eq!(h.shell, Some(ShellType::Powershell));
            }
            _ => panic!("expected Command"),
        }
        let serialized = serde_json::to_string(&cmd).expect("serialize");
        assert!(serialized.contains("\"type\":\"command\""));

        // Prompt variant
        let json = r#"{"type":"prompt","prompt":"verify","model":"sonnet"}"#;
        match serde_json::from_str::<HookCommand>(json).expect("d") {
            HookCommand::Prompt(h) => {
                assert_eq!(h.prompt, "verify");
                assert_eq!(h.model, Some("sonnet".into()));
            }
            _ => panic!("expected Prompt"),
        }

        // Http variant
        let json = r#"{"type":"http","url":"https://example.com","headers":{"X-Key":"val"}}"#;
        match serde_json::from_str::<HookCommand>(json).expect("d") {
            HookCommand::Http(h) => {
                assert_eq!(h.url, "https://example.com");
                assert!(h.headers.is_some());
            }
            _ => panic!("expected Http"),
        }

        // Agent variant
        let json = r#"{"type":"agent","prompt":"summarize"}"#;
        match serde_json::from_str::<HookCommand>(json).expect("d") {
            HookCommand::Agent(h) => assert_eq!(h.prompt, "summarize"),
            _ => panic!("expected Agent"),
        }
    }

    #[test]
    fn hook_matcher_roundtrip() {
        let matcher = HookMatcher {
            matcher: Some("Bash(git *)".into()),
            hooks: vec![HookCommand::Command(base_command_hook())],
        };
        let json = serde_json::to_string(&matcher).expect("serialize");
        let back: HookMatcher = serde_json::from_str(&json).expect("deserialize");
        assert_eq!(back, matcher);
    }

    #[test]
    fn special_field_serialization() {
        // async / asyncRewake
        let mut hook = base_command_hook();
        hook.r#async = Some(true);
        hook.async_rewake = Some(true);
        let json = serde_json::to_string(&hook).expect("serialize");
        assert!(json.contains("\"async\":true"));
        assert!(json.contains("\"asyncRewake\":true"));

        // if condition
        let hook = PromptHook {
            prompt: "check".into(),
            if_condition: Some("Bash(git *)".into()),
            timeout: None,
            model: None,
            status_message: None,
            once: None,
        };
        assert!(serde_json::to_string(&hook)
            .expect("s")
            .contains("\"if\":\"Bash(git *)\""));

        // skip_serializing_if for None fields
        let hook = HttpHook {
            url: "https://example.com".into(),
            if_condition: None,
            timeout: None,
            headers: None,
            allowed_env_vars: None,
            status_message: None,
            once: None,
        };
        let json = serde_json::to_string(&hook).expect("serialize");
        assert!(!json.contains("\"if\""));
        assert!(!json.contains("\"timeout\""));
        assert!(!json.contains("\"headers\""));
    }
}
