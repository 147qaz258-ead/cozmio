//! Skill improvement detection and application.
//!
//! Monitors conversations for user preferences and corrections during skill
//! execution, and applies improvements to skill definition files.

use std::path::PathBuf;
use std::sync::Arc;

use serde::{Deserialize, Serialize};

use crate::api_query_hook_helper::{ApiModelQuerier, ApiQueryHookConfig, ApiQueryResult};
use crate::post_sampling_hooks::{self, PostSamplingHookFn, ReplHookContext};

// ---------------------------------------------------------------------------
// Constants
// ---------------------------------------------------------------------------

const TURN_BATCH_SIZE: usize = 5;

// ---------------------------------------------------------------------------
// Types
// ---------------------------------------------------------------------------

/// A detected skill update from conversation analysis.
#[derive(Debug, Clone, Serialize, Deserialize)]
pub struct SkillUpdate {
    pub section: String,
    pub change: String,
    pub reason: String,
}

/// Skill improvement suggestion stored in app state.
#[derive(Debug, Clone, Serialize, Deserialize)]
pub struct SkillImprovementSuggestion {
    pub skill_name: String,
    pub updates: Vec<SkillUpdate>,
}

// ---------------------------------------------------------------------------
// Skill provider trait
// ---------------------------------------------------------------------------

/// Abstraction over skill access.
pub trait SkillProvider: Send + Sync {
    /// Find the project skill, if any.
    fn find_project_skill(&self) -> Option<SkillInfo>;
    /// Get the CWD for resolving skill file paths.
    fn get_cwd(&self) -> PathBuf;
    /// Read a file's contents.
    fn read_file(&self, path: &std::path::Path) -> std::io::Result<String>;
    /// Write a file's contents.
    fn write_file(&self, path: &std::path::Path, content: &str) -> std::io::Result<()>;
}

/// Information about a skill.
#[derive(Debug, Clone)]
pub struct SkillInfo {
    pub skill_name: String,
    pub skill_path: String,
    pub content: String,
}

// ---------------------------------------------------------------------------
// Message formatting
// ---------------------------------------------------------------------------

/// Format recent messages for the skill improvement prompt.
fn format_recent_messages(messages: &[serde_json::Value]) -> String {
    messages
        .iter()
        .filter_map(|m| {
            let msg_type = m.get("type")?.as_str()?;
            if msg_type != "user" && msg_type != "assistant" {
                return None;
            }
            let role = if msg_type == "user" {
                "User"
            } else {
                "Assistant"
            };
            let content = m
                .get("message")
                .and_then(|msg| msg.get("content"))
                .and_then(|c| c.as_str())
                .unwrap_or("");
            if content.is_empty() {
                return None;
            }
            Some(format!("{}: {}", role, &content[..content.len().min(500)]))
        })
        .collect::<Vec<_>>()
        .join("\n\n")
}

// ---------------------------------------------------------------------------
// Skill improvement hook
// ---------------------------------------------------------------------------

/// State tracked across hook invocations for batch analysis.
struct SkillImprovementState {
    last_analyzed_count: usize,
    last_analyzed_index: usize,
}

/// Create a skill improvement hook that analyzes conversations for
/// preferences and corrections.
pub fn create_skill_improvement_hook(
    provider: Arc<dyn SkillProvider>,
    querier: Arc<dyn ApiModelQuerier>,
) -> PostSamplingHookFn {
    let state = Arc::new(tokio::sync::Mutex::new(SkillImprovementState {
        last_analyzed_count: 0,
        last_analyzed_index: 0,
    }));

    Arc::new(move |ctx: &ReplHookContext| {
        let provider = provider.clone();
        let querier = querier.clone();
        let state = state.clone();
        let messages = ctx.messages.clone();
        let query_source = ctx.query_source.clone();

        Box::pin(async move {
            // Only run on main thread queries.
            if query_source.as_deref() != Some("repl_main_thread") {
                return;
            }

            // Only run if a project skill exists.
            if provider.find_project_skill().is_none() {
                return;
            }

            // Count user messages.
            let user_count = messages
                .iter()
                .filter(|m| m.get("type").and_then(|t| t.as_str()) == Some("user"))
                .count();

            let mut state = state.lock().await;
            if user_count - state.last_analyzed_count < TURN_BATCH_SIZE {
                return;
            }
            state.last_analyzed_count = user_count;

            let project_skill = match provider.find_project_skill() {
                Some(s) => s,
                None => return,
            };

            let new_messages = messages[state.last_analyzed_index..].to_vec();
            state.last_analyzed_index = messages.len();

            let formatted = format_recent_messages(&new_messages);

            let prompt = format!(
                "You are analyzing a conversation where a user is executing a skill (a repeatable process).
Your job: identify if the user's recent messages contain preferences, requests, or corrections that should be permanently added to the skill definition for future runs.

<skill_definition>
{}
</skill_definition>

<recent_messages>
{}
</recent_messages>

Look for:
- Requests to add, change, or remove steps
- Preferences about how steps should work
- Corrections

Ignore:
- Routine conversation that doesn't generalize
- Things the skill already does

Output a JSON array inside <updates> tags. Each item: {{\"section\": \"which step/section to modify or 'new step'\", \"change\": \"what to add/modify\", \"reason\": \"which user message prompted this\"}}.
Output <updates>[]</updates> if no updates are needed.",
                project_skill.content, formatted,
            );

            let system_prompt = "You detect user preferences and process improvements during skill execution. Flag anything the user asks for that should be remembered for next time.";

            let messages_to_query = vec![serde_json::json!({
                "role": "user",
                "content": prompt,
            })];

            match querier
                .query(system_prompt, &messages_to_query, "", false)
                .await
            {
                Ok((content, _message_id)) => {
                    let updates = parse_updates(&content);
                    if !updates.is_empty() {
                        tracing::debug!(
                            "Skill improvement: detected {} updates for skill '{}'",
                            updates.len(),
                            project_skill.skill_name,
                        );
                        // In a full implementation, this would update app state
                        // with the improvement suggestion.
                    }
                }
                Err(e) => {
                    tracing::debug!("Skill improvement query error: {}", e);
                }
            }
        })
    })
}

// ---------------------------------------------------------------------------
// Update parsing
// ---------------------------------------------------------------------------

/// Parse skill updates from the model's response.
fn parse_updates(content: &str) -> Vec<SkillUpdate> {
    let updates_str = extract_tag(content, "updates");
    let updates_str = match updates_str {
        Some(s) => s,
        None => return Vec::new(),
    };

    serde_json::from_str::<Vec<SkillUpdate>>(&updates_str).unwrap_or_default()
}

/// Extract the content of an XML-like tag from text.
fn extract_tag(content: &str, tag: &str) -> Option<String> {
    let open = format!("<{}>", tag);
    let close = format!("</{}>", tag);
    let start = content.find(&open)?;
    let end = content.find(&close)?;
    let inner_start = start + open.len();
    if inner_start > end {
        return None;
    }
    Some(content[inner_start..end].to_owned())
}

// ---------------------------------------------------------------------------
// Apply skill improvement
// ---------------------------------------------------------------------------

/// Apply skill improvements by calling a side-channel LLM to rewrite the
/// skill file. Fire-and-forget -- does not block the main conversation.
pub async fn apply_skill_improvement(
    skill_name: &str,
    updates: &[SkillUpdate],
    provider: &dyn SkillProvider,
    querier: &dyn ApiModelQuerier,
) {
    if skill_name.is_empty() || updates.is_empty() {
        return;
    }

    let cwd = provider.get_cwd();
    let file_path = cwd
        .join(".claude")
        .join("skills")
        .join(skill_name)
        .join("SKILL.md");

    let current_content = match provider.read_file(&file_path) {
        Ok(c) => c,
        Err(e) => {
            tracing::error!(
                "Failed to read skill file for improvement: {}: {}",
                file_path.display(),
                e
            );
            return;
        }
    };

    let update_list = updates
        .iter()
        .map(|u| format!("- {}: {}", u.section, u.change))
        .collect::<Vec<_>>()
        .join("\n");

    let prompt = format!(
        "You are editing a skill definition file. Apply the following improvements to the skill.

<current_skill_file>
{}
</current_skill_file>

<improvements>
{}
</improvements>

Rules:
- Integrate the improvements naturally into the existing structure
- Preserve frontmatter (--- block) exactly as-is
- Preserve the overall format and style
- Do not remove existing content unless an improvement explicitly replaces it
- Output the complete updated file inside <updated_file> tags",
        current_content, update_list,
    );

    let messages = vec![serde_json::json!({
        "role": "user",
        "content": prompt,
    })];

    let system_prompt = "You edit skill definition files to incorporate user preferences. Output only the updated file content.";

    match querier.query(system_prompt, &messages, "", false).await {
        Ok((response_text, _)) => {
            let updated_content = extract_tag(&response_text, "updated_file");
            match updated_content {
                Some(content) => {
                    if let Err(e) = provider.write_file(&file_path, &content) {
                        tracing::error!("Failed to write updated skill file: {}", e);
                    }
                }
                None => {
                    tracing::error!("Skill improvement apply: no updated_file tag in response");
                }
            }
        }
        Err(e) => {
            tracing::error!("Skill improvement apply query error: {}", e);
        }
    }
}

// ---------------------------------------------------------------------------
// Initialization
// ---------------------------------------------------------------------------

/// Initialize the skill improvement hook.
///
/// Registers the hook as a post-sampling hook if the feature is enabled.
pub fn init_skill_improvement(
    provider: Arc<dyn SkillProvider>,
    querier: Arc<dyn ApiModelQuerier>,
    enabled: bool,
) {
    if enabled {
        let hook = create_skill_improvement_hook(provider, querier);
        crate::post_sampling_hooks::register_post_sampling_hook(hook);
    }
}

// ---------------------------------------------------------------------------
// Tests
// ---------------------------------------------------------------------------

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn extract_tag_finds_content() {
        let content = "before <updates>[{\"section\":\"step1\"}]</updates> after";
        let result = extract_tag(content, "updates");
        assert_eq!(result, Some("[{\"section\":\"step1\"}]".to_owned()));
    }

    #[test]
    fn extract_tag_returns_none_when_missing() {
        let content = "no tags here";
        let result = extract_tag(content, "updates");
        assert!(result.is_none());
    }

    #[test]
    fn parse_updates_valid_json() {
        let content = "<updates>[{\"section\":\"step1\",\"change\":\"add X\",\"reason\":\"user asked\"}]</updates>";
        let result = parse_updates(content);
        assert_eq!(result.len(), 1);
        assert_eq!(result[0].section, "step1");
    }

    #[test]
    fn parse_updates_empty_array() {
        let content = "<updates>[]</updates>";
        let result = parse_updates(content);
        assert!(result.is_empty());
    }

    #[test]
    fn parse_updates_invalid_json() {
        let content = "<updates>not json</updates>";
        let result = parse_updates(content);
        assert!(result.is_empty());
    }

    #[test]
    fn format_recent_messages_filters_and_truncates() {
        let messages = vec![
            serde_json::json!({"type": "user", "message": {"content": "hello"}}),
            serde_json::json!({"type": "system", "message": {"content": "ignored"}}),
            serde_json::json!({"type": "assistant", "message": {"content": "world"}}),
        ];
        let result = format_recent_messages(&messages);
        assert!(result.contains("User: hello"));
        assert!(result.contains("Assistant: world"));
        assert!(!result.contains("ignored"));
    }
}
