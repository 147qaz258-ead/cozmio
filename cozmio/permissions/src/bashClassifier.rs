//! Bash command classifier — stub for non-Anthropic builds.
//!
//! Migrated from Claude Code's bashClassifier.ts (stub version).
//! The full classifier requires an Anthropic-internal ML model; this stub
//! always returns "no match" so the permission system falls through to
//! rule-based checks.

use serde::{Deserialize, Serialize};

pub const PROMPT_PREFIX: &str = "prompt:";

#[derive(Debug, Clone, Serialize, Deserialize)]
pub struct ClassifierResult {
    pub matches: bool,
    pub matched_description: Option<String>,
    pub confidence: ClassifierConfidence,
    pub reason: String,
}

#[derive(Debug, Clone, Copy, PartialEq, Eq, Serialize, Deserialize)]
#[serde(rename_all = "lowercase")]
pub enum ClassifierConfidence {
    High,
    Medium,
    Low,
}

#[derive(Debug, Clone, Copy, PartialEq, Eq, Serialize, Deserialize)]
#[serde(rename_all = "lowercase")]
pub enum ClassifierBehavior {
    Deny,
    Ask,
    Allow,
}

pub fn extract_prompt_description(_rule_content: Option<&str>) -> Option<String> {
    None
}

pub fn create_prompt_rule_content(description: &str) -> String {
    format!("{} {}", PROMPT_PREFIX, description.trim())
}

pub fn is_classifier_permissions_enabled() -> bool {
    false
}

pub fn get_bash_prompt_deny_descriptions(_context: &serde_json::Value) -> Vec<String> {
    vec![]
}

pub fn get_bash_prompt_ask_descriptions(_context: &serde_json::Value) -> Vec<String> {
    vec![]
}

pub fn get_bash_prompt_allow_descriptions(_context: &serde_json::Value) -> Vec<String> {
    vec![]
}

pub async fn classify_bash_command(
    _command: &str,
    _cwd: &str,
    _descriptions: &[String],
    _behavior: ClassifierBehavior,
) -> ClassifierResult {
    ClassifierResult {
        matches: false,
        matched_description: None,
        confidence: ClassifierConfidence::High,
        reason: "This feature is disabled".to_string(),
    }
}

pub async fn generate_generic_description(
    _command: &str,
    specific_description: Option<&str>,
) -> Option<String> {
    specific_description.map(|s| s.to_string())
}
