//! Write-once registry for loadSkillsDir functions that MCP skill discovery
//! needs. This module is a dependency-graph leaf: it imports nothing but types,
//! so both mcp_skills and load_skills_dir can depend on it without forming a
//! cycle.

use std::sync::RwLock;

use once_cell::sync::Lazy;

/// Trait for the two loadSkillsDir functions that MCP skill discovery needs.
/// Registration happens at load_skills_dir module init, which is eagerly
/// evaluated at startup — long before any MCP server connects.
pub trait MCPSkillBuilders: Send + Sync {
    /// Create a skill command from parsed data.
    fn create_skill_command(&self, params: CreateSkillCommandParams) -> SkillCommand;

    /// Parse skill frontmatter fields shared between file-based and MCP loading.
    fn parse_skill_frontmatter_fields(
        &self,
        frontmatter: &FrontmatterData,
        markdown_content: &str,
        resolved_name: &str,
        description_fallback_label: DescriptionFallback,
    ) -> ParsedSkillFields;
}

/// Parameters for creating a skill command.
#[derive(Debug, Clone)]
pub struct CreateSkillCommandParams {
    pub skill_name: String,
    pub display_name: Option<String>,
    pub description: String,
    pub has_user_specified_description: bool,
    pub markdown_content: String,
    pub allowed_tools: Vec<String>,
    pub argument_hint: Option<String>,
    pub argument_names: Vec<String>,
    pub when_to_use: Option<String>,
    pub version: Option<String>,
    pub model: Option<String>,
    pub disable_model_invocation: bool,
    pub user_invocable: bool,
    pub source: SkillSource,
    pub base_dir: Option<String>,
    pub loaded_from: LoadedFrom,
    pub hooks: Option<HooksSettings>,
    pub execution_context: Option<ExecutionContext>,
    pub agent: Option<String>,
    pub paths: Option<Vec<String>>,
    pub effort: Option<EffortValue>,
    pub shell: Option<FrontmatterShell>,
}

/// Result of parsing skill frontmatter fields.
#[derive(Debug, Clone)]
pub struct ParsedSkillFields {
    pub display_name: Option<String>,
    pub description: String,
    pub has_user_specified_description: bool,
    pub allowed_tools: Vec<String>,
    pub argument_hint: Option<String>,
    pub argument_names: Vec<String>,
    pub when_to_use: Option<String>,
    pub version: Option<String>,
    pub model: Option<String>,
    pub disable_model_invocation: bool,
    pub user_invocable: bool,
    pub hooks: Option<HooksSettings>,
    pub execution_context: Option<ExecutionContext>,
    pub agent: Option<String>,
    pub effort: Option<EffortValue>,
    pub shell: Option<FrontmatterShell>,
}

// ---- Shared types used across the skills module ----

/// Where a skill was loaded from.
#[derive(Debug, Clone, Copy, PartialEq, Eq, Hash, serde::Serialize)]
#[serde(rename_all = "snake_case")]
pub enum LoadedFrom {
    CommandsDeprecated,
    Skills,
    Plugin,
    Managed,
    Bundled,
    Mcp,
}

/// Source of a skill setting.
#[derive(Debug, Clone, Copy, PartialEq, Eq, Hash, serde::Serialize)]
#[serde(rename_all = "snake_case")]
pub enum SkillSource {
    PolicySettings,
    UserSettings,
    ProjectSettings,
    Builtin,
    Mcp,
    Plugin,
    Bundled,
}

/// Execution context for a skill.
#[derive(Debug, Clone, Copy, PartialEq, Eq, serde::Serialize)]
#[serde(rename_all = "snake_case")]
pub enum ExecutionContext {
    Inline,
    Fork,
}

/// Effort level for a skill.
#[derive(Debug, Clone, Copy, PartialEq, Eq, serde::Serialize)]
pub enum EffortValue {
    Low,
    Medium,
    High,
    Custom(u8),
}

/// Description fallback label.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum DescriptionFallback {
    Skill,
    CustomCommand,
}

/// A fully resolved skill command, ready for invocation.
#[derive(Debug, Clone, serde::Serialize)]
pub struct SkillCommand {
    pub name: String,
    pub description: String,
    pub has_user_specified_description: bool,
    pub allowed_tools: Vec<String>,
    pub argument_hint: Option<String>,
    pub arg_names: Option<Vec<String>>,
    pub when_to_use: Option<String>,
    pub version: Option<String>,
    pub model: Option<String>,
    pub disable_model_invocation: bool,
    pub user_invocable: bool,
    pub context: Option<ExecutionContext>,
    pub agent: Option<String>,
    pub effort: Option<EffortValue>,
    pub paths: Option<Vec<String>>,
    pub content_length: usize,
    pub is_hidden: bool,
    pub progress_message: String,
    pub source: SkillSource,
    pub loaded_from: LoadedFrom,
    pub hooks: Option<HooksSettings>,
    pub skill_root: Option<String>,
}

impl SkillCommand {
    /// Returns the user-facing name: display_name if set, otherwise skill name.
    pub fn user_facing_name(&self) -> &str {
        // display_name is not stored separately — the caller decides at
        // creation time. For now, return the skill name.
        &self.name
    }
}

/// Hooks settings for a skill (simplified from Claude Code's full schema).
#[derive(Debug, Clone, serde::Serialize, serde::Deserialize)]
pub struct HooksSettings {
    #[serde(default)]
    pub pre: Vec<HookEntry>,
    #[serde(default)]
    pub post: Vec<HookEntry>,
}

/// A single hook entry.
#[derive(Debug, Clone, serde::Serialize, serde::Deserialize)]
pub struct HookEntry {
    pub matcher: Option<String>,
    pub hooks: Vec<HookCommand>,
}

/// A hook command to execute.
#[derive(Debug, Clone, serde::Serialize, serde::Deserialize)]
pub struct HookCommand {
    #[serde(rename = "type")]
    pub hook_type: String,
    pub command: String,
}

/// Shell frontmatter configuration.
#[derive(Debug, Clone, serde::Serialize, serde::Deserialize)]
pub struct FrontmatterShell {
    pub command: String,
    #[serde(default)]
    pub args: Vec<String>,
}

/// Generic frontmatter data (key-value pairs from YAML frontmatter).
pub type FrontmatterData = serde_yaml::Mapping;

// ---- Registry ----

static BUILDERS: Lazy<RwLock<Option<Box<dyn MCPSkillBuilders>>>> = Lazy::new(|| RwLock::new(None));

/// Register the MCP skill builders. Called once at module init.
pub fn register_mcp_skill_builders(builders: Box<dyn MCPSkillBuilders>) {
    let mut guard = BUILDERS.write().expect("builders lock poisoned");
    if guard.is_none() {
        *guard = Some(builders);
    }
}

/// Execute a closure with the registered MCP skill builders.
pub fn with_mcp_skill_builders<F, R>(f: F) -> R
where
    F: FnOnce(&dyn MCPSkillBuilders) -> R,
{
    let guard = BUILDERS.read().expect("builders lock poisoned");
    let builders = guard
        .as_ref()
        .expect("MCP skill builders not registered — load_skills_dir has not been evaluated yet");
    f(builders.as_ref())
}

/// Check whether MCP skill builders have been registered (for testing).
pub fn is_mcp_skill_builders_registered() -> bool {
    BUILDERS.read().expect("builders lock poisoned").is_some()
}

/// Clear the builders registry (for testing only).
pub fn clear_mcp_skill_builders() {
    let mut guard = BUILDERS.write().expect("builders lock poisoned");
    *guard = None;
}
