//! Runtime bridge traits and neutral tool-result protocol types.

use serde::{Deserialize, Serialize};
use serde_json::Value;

fn is_false(value: &bool) -> bool {
    !*value
}

/// A message a tool asks the model loop to append to subsequent context.
#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize)]
pub struct ModelContextMessage {
    pub role: String,
    pub content: String,
    #[serde(default, skip_serializing_if = "is_false")]
    pub is_meta: bool,
}

impl ModelContextMessage {
    pub fn user(content: impl Into<String>) -> Self {
        Self {
            role: "user".to_string(),
            content: content.into(),
            is_meta: false,
        }
    }

    pub fn meta_user(content: impl Into<String>) -> Self {
        Self {
            role: "user".to_string(),
            content: content.into(),
            is_meta: true,
        }
    }
}

/// Runtime-neutral context changes requested by a tool result.
#[derive(Debug, Clone, Default, PartialEq, Eq, Serialize, Deserialize)]
pub struct ContextPatch {
    #[serde(default, skip_serializing_if = "Vec::is_empty")]
    pub allowed_tools: Vec<String>,
    #[serde(skip_serializing_if = "Option::is_none")]
    pub model_route: Option<String>,
    #[serde(skip_serializing_if = "Option::is_none")]
    pub effort: Option<String>,
    #[serde(skip_serializing_if = "Option::is_none")]
    pub base_dir: Option<String>,
    #[serde(default, skip_serializing_if = "Vec::is_empty")]
    pub hook_refs: Vec<String>,
}

/// Typed tool result envelope consumed by the main model loop.
#[derive(Debug, Clone, PartialEq, Serialize, Deserialize)]
pub struct ToolResultEnvelope {
    pub data: Value,
    pub summary_for_model: Value,
    #[serde(default, skip_serializing_if = "Vec::is_empty")]
    pub new_messages: Vec<ModelContextMessage>,
    #[serde(skip_serializing_if = "Option::is_none")]
    pub context_patch: Option<ContextPatch>,
    #[serde(skip_serializing_if = "Option::is_none")]
    pub provenance: Option<Value>,
    #[serde(skip_serializing_if = "Option::is_none")]
    pub audit_ref: Option<String>,
}

impl ToolResultEnvelope {
    pub fn new(data: Value, summary_for_model: Value) -> Self {
        Self {
            data,
            summary_for_model,
            new_messages: Vec::new(),
            context_patch: None,
            provenance: None,
            audit_ref: None,
        }
    }
}

/// Trait for calling MCP tools at runtime.
///
/// Implemented by the runtime layer (which has access to cozmio_mcp)
/// and injected into ToolUseContext so that MCPTool can call through
/// without the tools crate depending on the mcp crate.
#[async_trait::async_trait]
pub trait McpToolCaller: Send + Sync + std::fmt::Debug {
    /// Call a tool on an MCP server.
    async fn call_tool(
        &self,
        server_name: &str,
        tool_name: &str,
        arguments: &serde_json::Value,
    ) -> Result<serde_json::Value, String>;

    /// List resources from connected MCP servers, optionally filtered by server.
    async fn list_resources(
        &self,
        server_name: Option<&str>,
    ) -> Result<Vec<McpResourceEntry>, String>;

    /// Read a resource from an MCP server.
    async fn read_resource(
        &self,
        server_name: &str,
        uri: &str,
    ) -> Result<Vec<McpResourceContent>, String>;
}

/// A resource entry from an MCP server.
#[derive(Debug, Clone, serde::Serialize)]
pub struct McpResourceEntry {
    pub uri: String,
    pub name: String,
    #[serde(skip_serializing_if = "Option::is_none")]
    pub mime_type: Option<String>,
    #[serde(skip_serializing_if = "Option::is_none")]
    pub description: Option<String>,
    pub server: String,
}

/// Content read from an MCP resource.
#[derive(Debug, Clone, serde::Serialize)]
pub struct McpResourceContent {
    pub uri: String,
    #[serde(skip_serializing_if = "Option::is_none")]
    pub mime_type: Option<String>,
    #[serde(skip_serializing_if = "Option::is_none")]
    pub text: Option<String>,
    #[serde(skip_serializing_if = "Option::is_none")]
    pub blob_saved_to: Option<String>,
}

/// Trait for looking up skills at runtime.
///
/// Implemented by the runtime layer (which has access to cozmio_skills)
/// and injected into ToolUseContext so that SkillTool can look up skills
/// without the tools crate depending on the skills crate.
pub trait SkillLookup: Send + Sync + std::fmt::Debug {
    /// Look up a skill by name and return its command content.
    /// Returns None if the skill is not found.
    fn find_skill(&self, skill_name: &str) -> Option<SkillInfo>;
}

/// Information about a resolved skill.
#[derive(Debug, Clone, serde::Serialize)]
pub struct SkillInfo {
    pub name: String,
    pub description: String,
    /// The skill's command/instruction content.
    pub content: String,
}

/// Mechanical facts about a successful skill tool invocation.
///
/// This is intentionally not the skills crate's evolution schema. The tools
/// crate owns only the runtime fact boundary; the host runtime maps this into
/// whatever durable ledger it has installed.
#[derive(Debug, Clone, serde::Serialize)]
pub struct SkillUsageRecord {
    pub skill_name: String,
    pub session_id: Option<String>,
    pub run_id: Option<String>,
    pub tool_use_id: Option<String>,
    pub arguments_chars: usize,
    pub content_chars: usize,
}

/// Trait for recording successful skill use at runtime.
///
/// Implemented by the runtime layer (which may have access to cozmio_skills)
/// and injected into ToolUseContext so SkillTool can emit usage facts without
/// depending on a concrete skill store or evolution ledger.
pub trait SkillUsageRecorder: Send + Sync + std::fmt::Debug {
    fn record_skill_used(&self, record: SkillUsageRecord) -> Result<(), String>;
}

/// Trait for sending messages between agents at runtime.
///
/// Implemented by the runtime layer and injected into ToolUseContext
/// so that SendMessageTool can deliver messages.
pub trait MailboxSender: Send + Sync + std::fmt::Debug {
    /// Send a message to a named agent.
    fn send(&self, to: &str, message: &str) -> Result<(), String>;
}
