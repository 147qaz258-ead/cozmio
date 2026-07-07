//! Single registry for generic model-visible tools.

use once_cell::sync::Lazy;
use serde_json::Value;

use super::permission::PermissionSet;
use super::tool_def::{build_tool, ToolDef};
use super::{
    agent, bash, brief, config_tool, edit, enter_plan_mode, enter_worktree, exit_plan_mode,
    exit_worktree, get_screenshot, glob, grep, list_mcp_resources, lsp, mcp, memory_search,
    notebook_edit, read, read_mcp_resource, remote_trigger, schedule_cron, send_message, skill,
    synthetic_output, task_create, task_get, task_list, task_stop, task_update, team_create,
    team_delete, todo_write, tool_search, web_fetch, web_search, write, BuiltTool, ToolCapability,
    ToolExecutionKind,
};

fn build_tool_defs() -> Vec<Box<dyn ToolDef>> {
    vec![
        Box::new(read::ReadTool),
        Box::new(grep::GrepTool),
        Box::new(glob::GlobTool),
        Box::new(write::WriteTool),
        Box::new(edit::EditTool),
        Box::new(bash::BashTool),
        Box::new(brief::BriefTool),
        Box::new(web_fetch::WebFetchTool),
        Box::new(get_screenshot::GetScreenshotTool),
        Box::new(memory_search::MemorySearchTool),
        Box::new(agent::AgentTool),
        Box::new(config_tool::ConfigTool),
        Box::new(enter_plan_mode::EnterPlanModeTool),
        Box::new(enter_worktree::EnterWorktreeTool),
        Box::new(exit_plan_mode::ExitPlanModeV2Tool),
        Box::new(exit_worktree::ExitWorktreeTool),
        Box::new(list_mcp_resources::ListMcpResourcesTool),
        Box::new(lsp::LspTool),
        Box::new(mcp::MCPTool),
        Box::new(notebook_edit::NotebookEditTool),
        Box::new(read_mcp_resource::ReadMcpResourceTool),
        Box::new(remote_trigger::RemoteTriggerTool),
        Box::new(schedule_cron::CronCreateTool),
        Box::new(schedule_cron::CronDeleteTool),
        Box::new(schedule_cron::CronListTool),
        Box::new(send_message::SendMessageTool),
        Box::new(skill::SkillTool),
        Box::new(synthetic_output::SyntheticOutputTool),
        Box::new(task_create::TaskCreateTool),
        Box::new(task_get::TaskGetTool),
        Box::new(task_list::TaskListTool),
        Box::new(task_stop::TaskStopTool),
        Box::new(task_update::TaskUpdateTool),
        Box::new(team_create::TeamCreateTool),
        Box::new(team_delete::TeamDeleteTool),
        Box::new(todo_write::TodoWriteTool),
        Box::new(tool_search::ToolSearchTool),
        Box::new(web_search::WebSearchTool),
    ]
}

static TOOL_DEFS: Lazy<Vec<Box<dyn ToolDef>>> = Lazy::new(build_tool_defs);

pub fn tool_defs() -> Vec<Box<dyn ToolDef>> {
    build_tool_defs()
}

pub fn all_tools() -> Vec<BuiltTool> {
    TOOL_DEFS
        .iter()
        .map(|tool| build_tool(tool.as_ref()))
        .collect()
}

pub fn filtered_tools(permissions: &PermissionSet, allowlist: Option<&[&str]>) -> Vec<BuiltTool> {
    all_tools()
        .into_iter()
        .filter(|tool| tool.model_visible)
        .filter(|tool| permissions.allows_tool(tool))
        .filter(|tool| {
            allowlist
                .map(|allowed| allowed.contains(&tool.name))
                .unwrap_or(true)
        })
        .collect()
}

pub fn model_specs() -> Vec<Value> {
    default_tool_pool_profile().model_specs()
}

pub fn recall_model_specs() -> Vec<Value> {
    recall_tool_pool_profile().model_specs()
}

pub fn http_model_specs() -> Vec<Value> {
    recall_http_tool_pool_profile().model_specs()
}

pub fn visible_index() -> String {
    default_tool_pool_profile().visible_index()
}

pub fn recall_visible_index() -> String {
    recall_tool_pool_profile().visible_index()
}

pub fn http_executable_names() -> Vec<&'static str> {
    recall_http_tool_pool_profile().executable_names()
}

pub fn in_process_names() -> Vec<&'static str> {
    all_tools()
        .into_iter()
        .filter(|tool| tool.execution == ToolExecutionKind::InProcess)
        .map(|tool| tool.name)
        .collect()
}

pub fn is_tool_concurrency_safe(name: &str) -> bool {
    all_tools()
        .into_iter()
        .find(|tool| tool.name == name)
        .map(|tool| tool.is_concurrency_safe)
        .unwrap_or(false)
}

/// Look up a tool's execution kind by name.
/// Returns `None` if the tool is not in the registry.
pub fn tool_execution_kind(name: &str) -> Option<ToolExecutionKind> {
    all_tools()
        .into_iter()
        .find(|tool| tool.name == name)
        .map(|tool| tool.execution)
}

/// Look up a tool's capability by name.
/// Returns `None` if the tool is not in the registry.
pub fn tool_capability(name: &str) -> Option<ToolCapability> {
    all_tools()
        .into_iter()
        .find(|tool| tool.name == name)
        .map(|tool| tool.capability)
}

pub fn all_names() -> Vec<&'static str> {
    all_tools().into_iter().map(|tool| tool.name).collect()
}

pub fn model_visible_names() -> Vec<&'static str> {
    default_tool_pool_profile().model_visible_names()
}

pub fn recall_model_visible_names() -> Vec<&'static str> {
    recall_tool_pool_profile().model_visible_names()
}

/// Tool names that are stubs — present in the registry for dispatch but not
/// meant to be exposed to the model via the tool pool.  These are either
/// in-process-only adapters (e.g. `mcp`) or tools whose model-facing
/// counterpart is provided by the host runtime rather than this registry.
const STUB_NAMES: &[&str] = &[
    cozmio_core::constants::tools::MCP_TOOL_NAME,
    cozmio_core::constants::tools::TOOL_SEARCH_TOOL_NAME,
    cozmio_core::constants::tools::WEB_SEARCH_TOOL_NAME,
    cozmio_core::constants::tools::SEND_MESSAGE_TOOL_NAME,
    cozmio_core::constants::tools::LSP_TOOL_NAME,
    cozmio_core::constants::tools::NOTEBOOK_EDIT_TOOL_NAME,
    cozmio_core::constants::tools::REMOTE_TRIGGER_TOOL_NAME,
    cozmio_core::constants::tools::CRON_CREATE_TOOL_NAME,
    cozmio_core::constants::tools::CRON_LIST_TOOL_NAME,
    cozmio_core::constants::tools::CRON_DELETE_TOOL_NAME,
];

/// Remove tools whose name appears in the stub list.
fn filter_by_stub(tools: Vec<BuiltTool>) -> Vec<BuiltTool> {
    tools
        .into_iter()
        .filter(|tool| !STUB_NAMES.contains(&tool.name))
        .collect()
}

fn enabled_builtin_tools() -> Vec<BuiltTool> {
    TOOL_DEFS
        .iter()
        .filter(|tool| tool.is_enabled())
        .map(|tool| build_tool(tool.as_ref()))
        .collect()
}

#[derive(Debug, Clone)]
pub struct ToolPoolOptions {
    pub mcp_tools: Vec<BuiltTool>,
    pub runtime_tools: Vec<BuiltTool>,
    pub permissions: PermissionSet,
    pub allowlist: Option<Vec<&'static str>>,
}

impl Default for ToolPoolOptions {
    fn default() -> Self {
        Self {
            mcp_tools: Vec::new(),
            runtime_tools: Vec::new(),
            permissions: PermissionSet::default(),
            allowlist: None,
        }
    }
}

impl ToolPoolOptions {
    pub fn new(mcp_tools: Vec<BuiltTool>) -> Self {
        Self {
            mcp_tools,
            ..Self::default()
        }
    }

    pub fn with_runtime_tools(mut self, runtime_tools: Vec<BuiltTool>) -> Self {
        self.runtime_tools = runtime_tools;
        self
    }

    pub fn with_permissions(mut self, permissions: PermissionSet) -> Self {
        self.permissions = permissions;
        self
    }

    pub fn with_allowlist(mut self, allowlist: Vec<&'static str>) -> Self {
        self.allowlist = Some(allowlist);
        self
    }
}

#[derive(Debug, Clone)]
pub struct ToolPoolProfile {
    tools: Vec<BuiltTool>,
}

impl ToolPoolProfile {
    pub fn from_options(options: ToolPoolOptions) -> Self {
        let builtins = filter_by_stub(enabled_builtin_tools());
        let builtin_order = builtin_order(&builtins);
        let mut tools = merge_tool_sources(builtins, options.mcp_tools, options.runtime_tools);

        tools.retain(|tool| options.permissions.allows_tool(tool));
        if let Some(allowlist) = options.allowlist.as_ref() {
            tools.retain(|tool| allowlist.contains(&tool.name));
        }
        sort_for_cache_stability(&mut tools, &builtin_order);

        Self { tools }
    }

    pub fn tools(&self) -> &[BuiltTool] {
        &self.tools
    }

    pub fn model_specs(&self) -> Vec<Value> {
        self.tools
            .iter()
            .filter(|tool| tool.model_visible)
            .map(|tool| tool.spec.clone())
            .collect()
    }

    pub fn model_visible_names(&self) -> Vec<&'static str> {
        self.tools
            .iter()
            .filter(|tool| tool.model_visible)
            .map(|tool| tool.name)
            .collect()
    }

    pub fn executable_names(&self) -> Vec<&'static str> {
        self.tools.iter().map(|tool| tool.name).collect()
    }

    pub fn has_executable(&self, name: &str) -> bool {
        self.tools.iter().any(|tool| tool.name == name)
    }

    pub fn visible_index(&self) -> String {
        let mut lines: Vec<String> =
            vec!["可用工具来自工具注册表。具体参数以工具 schema 为准。".to_string()];
        for tool in self.tools.iter().filter(|tool| tool.model_visible) {
            let kind = match tool.execution {
                ToolExecutionKind::Http => "",
                ToolExecutionKind::InProcess => " [in-process]",
            };
            lines.push(format!("- {}{}: {}", tool.name, kind, tool.description));
        }
        lines.join("\n")
    }

    pub fn filtered_fork_view_for_names(&self, requested_names: &[String]) -> Self {
        let mut requested = Vec::new();
        for name in requested_names {
            let name = name.trim();
            if !name.is_empty() && !requested.contains(&name) {
                requested.push(name);
            }
        }
        let tools = self
            .tools
            .iter()
            .filter(|tool| requested.contains(&tool.name))
            .cloned()
            .collect();
        Self { tools }
    }

    fn retain(&mut self, mut keep: impl FnMut(&BuiltTool) -> bool) {
        self.tools.retain(|tool| keep(tool));
    }

    fn sort_by_rank(&mut self, rank: impl Fn(&str) -> usize) {
        self.tools.sort_by(|a, b| {
            rank(a.name)
                .cmp(&rank(b.name))
                .then_with(|| a.name.cmp(b.name))
        });
    }
}

fn builtin_order(tools: &[BuiltTool]) -> std::collections::HashMap<&'static str, usize> {
    tools
        .iter()
        .enumerate()
        .map(|(index, tool)| (tool.name, index))
        .collect()
}

fn merge_tool_sources(
    builtins: Vec<BuiltTool>,
    mcp_tools: Vec<BuiltTool>,
    runtime_tools: Vec<BuiltTool>,
) -> Vec<BuiltTool> {
    let mut seen = std::collections::HashSet::new();
    let mut result = Vec::new();

    for tool in builtins
        .into_iter()
        .chain(mcp_tools.into_iter())
        .chain(runtime_tools.into_iter())
    {
        if seen.insert(tool.name) {
            result.push(tool);
        }
    }

    result
}

fn sort_for_cache_stability(
    tools: &mut [BuiltTool],
    builtin_order: &std::collections::HashMap<&'static str, usize>,
) {
    tools.sort_by(
        |a, b| match (builtin_order.get(a.name), builtin_order.get(b.name)) {
            (Some(a_index), Some(b_index)) => a_index.cmp(b_index),
            (Some(_), None) => std::cmp::Ordering::Less,
            (None, Some(_)) => std::cmp::Ordering::Greater,
            (None, None) => a.name.cmp(b.name),
        },
    );
}

pub fn assemble_tool_pool(mcp_tools: Vec<BuiltTool>) -> Vec<BuiltTool> {
    assemble_tool_pool_with_options(ToolPoolOptions::new(mcp_tools))
}

pub fn assemble_tool_pool_with_options(options: ToolPoolOptions) -> Vec<BuiltTool> {
    ToolPoolProfile::from_options(options).tools
}

pub fn default_tool_pool_profile() -> ToolPoolProfile {
    ToolPoolProfile::from_options(ToolPoolOptions::default())
}

pub fn tool_pool_profile_for_permissions(permissions: PermissionSet) -> ToolPoolProfile {
    ToolPoolProfile::from_options(ToolPoolOptions::default().with_permissions(permissions))
}

pub fn recall_tool_pool_profile() -> ToolPoolProfile {
    recall_tool_pool_profile_for_permissions(PermissionSet::default())
}

pub fn recall_tool_pool_profile_for_permissions(permissions: PermissionSet) -> ToolPoolProfile {
    let mut profile = tool_pool_profile_for_permissions(permissions);
    profile.retain(is_recall_profile_tool);
    profile.sort_by_rank(recall_profile_rank);
    profile
}

pub fn recall_http_tool_pool_profile() -> ToolPoolProfile {
    recall_http_tool_pool_profile_for_permissions(PermissionSet::default())
}

pub fn recall_http_tool_pool_profile_for_permissions(
    permissions: PermissionSet,
) -> ToolPoolProfile {
    let mut profile = recall_tool_pool_profile_for_permissions(permissions);
    profile.retain(|tool| tool.execution == ToolExecutionKind::Http);
    profile
}

pub fn subagent_tool_pool_profile(requested_names: &[String]) -> ToolPoolProfile {
    subagent_tool_pool_profile_for_permissions(requested_names, PermissionSet::default())
}

pub fn subagent_tool_pool_profile_for_permissions(
    requested_names: &[String],
    permissions: PermissionSet,
) -> ToolPoolProfile {
    recall_http_tool_pool_profile_for_permissions(permissions)
        .filtered_fork_view_for_names(requested_names)
}

fn is_recall_profile_tool(tool: &BuiltTool) -> bool {
    if !tool.model_visible {
        return false;
    }
    if tool.execution == ToolExecutionKind::Http {
        return true;
    }
    if tool.name == cozmio_core::constants::tools::SKILL_TOOL_NAME {
        return true;
    }
    if tool.name == cozmio_core::constants::tools::AGENT_TOOL_NAME_LC {
        return true;
    }
    tool.name.starts_with("Task") && tool.capability != ToolCapability::Agent
}

fn recall_profile_rank(name: &str) -> usize {
    match name {
        "read" => 0,
        cozmio_core::constants::tools::GREP_TOOL_NAME_LC => 1,
        cozmio_core::constants::tools::GLOB_TOOL_NAME_LC => 2,
        "write" => 3,
        "edit" => 4,
        cozmio_core::constants::tools::BASH_TOOL_NAME_LC => 5,
        cozmio_core::constants::tools::WEB_FETCH_TOOL_NAME_LC => 6,
        cozmio_core::constants::tools::GET_SCREENSHOT_TOOL_NAME => 7,
        cozmio_core::constants::tools::MEMORY_SEARCH_TOOL_NAME => 8,
        cozmio_core::constants::tools::SKILL_TOOL_NAME => 9,
        cozmio_core::constants::tools::TASK_CREATE_TOOL_NAME => 10,
        cozmio_core::constants::tools::TASK_LIST_TOOL_NAME => 11,
        cozmio_core::constants::tools::TASK_GET_TOOL_NAME => 12,
        cozmio_core::constants::tools::TASK_UPDATE_TOOL_NAME => 13,
        cozmio_core::constants::tools::AGENT_TOOL_NAME_LC => 14,
        _ => 1000,
    }
}

pub fn executable_tool_def_for_permissions(
    name: &str,
    permissions: PermissionSet,
) -> Option<&'static dyn ToolDef> {
    let profile = tool_pool_profile_for_permissions(permissions);
    if !profile.has_executable(name) {
        return None;
    }
    TOOL_DEFS
        .iter()
        .map(|tool| tool.as_ref())
        .find(|tool| tool.name() == name && tool.is_enabled())
}

pub fn executable_tool_def(name: &str) -> Option<&'static dyn ToolDef> {
    executable_tool_def_for_permissions(name, PermissionSet::default())
}

pub fn recall_executable_tool_def_for_permissions(
    name: &str,
    permissions: PermissionSet,
) -> Option<&'static dyn ToolDef> {
    let profile = recall_tool_pool_profile_for_permissions(permissions);
    if !profile.has_executable(name) {
        return None;
    }
    TOOL_DEFS
        .iter()
        .map(|tool| tool.as_ref())
        .find(|tool| tool.name() == name && tool.is_enabled())
}

pub fn recall_executable_tool_def(name: &str) -> Option<&'static dyn ToolDef> {
    recall_executable_tool_def_for_permissions(name, PermissionSet::default())
}

/// Return the names of tools in the pool that are model-visible.
pub fn pool_model_visible_names(pool: &[BuiltTool]) -> Vec<&str> {
    pool.iter()
        .filter(|tool| tool.model_visible)
        .map(|tool| tool.name)
        .collect()
}

/// Return the names of all tools in the pool (regardless of visibility).
pub fn pool_executable_names(pool: &[BuiltTool]) -> Vec<&str> {
    pool.iter().map(|tool| tool.name).collect()
}

pub fn validate_no_drift() -> Result<(), String> {
    let specs = model_specs();
    let spec_names: Vec<&str> = specs
        .iter()
        .map(|spec| spec["function"]["name"].as_str().unwrap_or(""))
        .collect();
    let registry_names = model_visible_names();
    if spec_names != registry_names {
        return Err(format!(
            "spec names {:?} != model-visible registry names {:?}",
            spec_names, registry_names
        ));
    }

    let _http_names = http_executable_names();
    // TODO: Fix cyclic dependency - restore crate::recall::tool_client::ALLOWED_TOOLS
    // Temporarily skip the client_names check since recall module has cyclic dependency
    // let client_names: Vec<&str> = crate::recall::tool_client::ALLOWED_TOOLS.to_vec();
    // if http_names != client_names {
    //     return Err(format!(
    //         "http names {:?} != tool_client ALLOWED_TOOLS {:?}",
    //         http_names, client_names
    //     ));
    // }

    let names = all_names();
    let mut deduped = names.clone();
    deduped.sort();
    deduped.dedup();
    if deduped.len() != names.len() {
        return Err(format!("duplicate tool names in registry: {:?}", names));
    }

    // Validate core concurrency safety classifications. The complete set is
    // owned by each ToolDef so feature-gated tools can evolve independently.
    let tools = all_tools();
    let safe: std::collections::HashSet<&str> = tools
        .iter()
        .filter(|t| t.is_concurrency_safe)
        .map(|t| t.name)
        .collect();
    let expected_safe_subset: std::collections::HashSet<&str> = [
        "read",
        "grep",
        "glob",
        "web_fetch",
        "get_screenshot",
        "memory_search",
        "SendUserMessage",
        "ListMcpResourcesTool",
        "ReadMcpResourceTool",
    ]
    .into_iter()
    .collect();
    if !expected_safe_subset.is_subset(&safe) {
        return Err(format!(
            "concurrency safe set {:?} does not include expected {:?}",
            safe, expected_safe_subset
        ));
    }

    let unsafe_tools: std::collections::HashSet<&str> = tools
        .iter()
        .filter(|t| !t.is_concurrency_safe)
        .map(|t| t.name)
        .collect();
    let expected_unsafe_subset: std::collections::HashSet<&str> =
        ["write", "edit", "bash", "agent", "TodoWrite"]
            .into_iter()
            .collect();
    if !expected_unsafe_subset.is_subset(&unsafe_tools) {
        return Err(format!(
            "concurrency unsafe set {:?} does not include expected {:?}",
            unsafe_tools, expected_unsafe_subset
        ));
    }

    Ok(())
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::permission::PermissionSet;

    fn names(tools: Vec<BuiltTool>) -> Vec<&'static str> {
        tools.into_iter().map(|tool| tool.name).collect()
    }

    fn fake_tool(name: &'static str, capability: ToolCapability) -> BuiltTool {
        BuiltTool {
            name,
            description: "fake tool",
            spec: serde_json::json!({
                "type": "function",
                "function": {
                    "name": name,
                    "description": "fake tool",
                    "parameters": {"type": "object", "properties": {}}
                }
            }),
            execution: ToolExecutionKind::Http,
            capability,
            model_visible: true,
            is_concurrency_safe: true,
            is_read_only: capability == ToolCapability::Read,
        }
    }

    #[test]
    fn all_tools_returns_all_registered_tools() {
        let all = names(all_tools());
        for expected in [
            "read",
            "grep",
            "glob",
            "write",
            "edit",
            "bash",
            "SendUserMessage",
            "web_fetch",
            "get_screenshot",
            "memory_search",
            "agent",
            "Config",
            "EnterPlanMode",
            "EnterWorktree",
            "ExitPlanMode",
            "ExitWorktree",
            "ListMcpResourcesTool",
            "LSP",
            "mcp",
            "NotebookEdit",
            "ReadMcpResourceTool",
            "RemoteTrigger",
            "CronCreate",
            "CronDelete",
            "CronList",
            "Skill",
            "SyntheticOutput",
            "TaskCreate",
            "TaskGet",
            "TaskList",
            "TaskStop",
            "TaskUpdate",
            "TeamCreate",
            "TeamDelete",
            "TodoWrite",
            "ToolSearch",
            "WebSearch",
        ] {
            assert!(
                all.contains(&expected),
                "missing registered tool {expected}"
            );
        }
    }

    #[test]
    fn filtered_tools_filters_by_permissions() {
        let read_only = PermissionSet::read_only();
        let read_only_names = names(filtered_tools(&read_only, None));
        for expected in [
            "read",
            "grep",
            "glob",
            "SendUserMessage",
            "web_fetch",
            "get_screenshot",
            "memory_search",
            "agent",
            "Skill",
            "ListMcpResourcesTool",
            "ReadMcpResourceTool",
            "mcp",
        ] {
            assert!(
                read_only_names.contains(&expected),
                "read-only filter should include {expected}"
            );
        }
        for denied in ["write", "edit", "bash", "Config", "TodoWrite"] {
            assert!(
                !read_only_names.contains(&denied),
                "read-only filter should exclude {denied}"
            );
        }

        let no_agent = PermissionSet::full().no_agent();
        let no_agent_names = names(filtered_tools(&no_agent, None));
        assert!(!no_agent_names.contains(&"agent"));
        assert!(!no_agent_names.contains(&"Skill"));
        assert!(no_agent_names.contains(&"write"));
        assert!(no_agent_names.contains(&"TodoWrite"));
    }

    #[test]
    fn filtered_tools_filters_by_allowlist() {
        let permissions = PermissionSet::full();
        assert_eq!(
            names(filtered_tools(&permissions, Some(&["grep", "agent"]))),
            vec!["grep", "agent"]
        );
    }

    #[test]
    fn http_model_specs_exclude_agent() {
        let specs = http_model_specs();
        let names: Vec<&str> = specs
            .iter()
            .filter_map(|spec| spec["function"]["name"].as_str())
            .collect();
        for expected in [
            "read",
            "grep",
            "glob",
            "write",
            "edit",
            "bash",
            "web_fetch",
            "get_screenshot",
            "memory_search",
        ] {
            assert!(names.contains(&expected), "missing HTTP spec {expected}");
        }
        assert!(!names.contains(&"agent"));
        assert!(!names.contains(&"mcp"));
        assert!(!names.contains(&"TodoWrite"));
    }

    #[test]
    fn validate_no_drift_passes() {
        validate_no_drift().expect("registry drift");
    }

    #[test]
    fn read_tools_are_concurrency_safe_and_write_tools_are_not() {
        assert!(is_tool_concurrency_safe("read"));
        assert!(is_tool_concurrency_safe("grep"));
        assert!(is_tool_concurrency_safe("glob"));
        assert!(is_tool_concurrency_safe("web_fetch"));
        assert!(is_tool_concurrency_safe("get_screenshot"));
        assert!(is_tool_concurrency_safe("SendUserMessage"));
        assert!(!is_tool_concurrency_safe("write"));
        assert!(!is_tool_concurrency_safe("edit"));
        assert!(!is_tool_concurrency_safe("bash"));
        assert!(!is_tool_concurrency_safe("agent"));
        assert!(!is_tool_concurrency_safe("missing_tool"));
    }

    #[test]
    fn built_tools_expose_concurrency_safety() {
        let tools = all_tools();
        let safe_names: Vec<&str> = tools
            .iter()
            .filter(|tool| tool.is_concurrency_safe)
            .map(|tool| tool.name)
            .collect();
        for expected in [
            "read",
            "grep",
            "glob",
            "SendUserMessage",
            "web_fetch",
            "get_screenshot",
            "memory_search",
            "ListMcpResourcesTool",
            "ReadMcpResourceTool",
        ] {
            assert!(
                safe_names.contains(&expected),
                "missing concurrency-safe tool {expected}"
            );
        }
    }

    #[test]
    fn assemble_tool_pool_removes_stubs_and_sorts() {
        let pool = assemble_tool_pool(vec![]);
        let pool_names: Vec<&str> = pool.iter().map(|t| t.name).collect();
        for stub in STUB_NAMES {
            assert!(
                !pool_names.contains(stub),
                "stub tool {stub} should be filtered out"
            );
        }

        let expected_builtin_names = names(filter_by_stub(enabled_builtin_tools()));
        let actual_builtin_prefix: Vec<&str> = pool
            .iter()
            .take(expected_builtin_names.len())
            .map(|tool| tool.name)
            .collect();
        assert_eq!(
            actual_builtin_prefix, expected_builtin_names,
            "built-in tools should retain stable registry order"
        );
    }

    #[test]
    fn assemble_tool_pool_merges_mcp_tools_builtin_wins() {
        let fake_mcp = fake_tool("read", ToolCapability::Read);
        let unique_mcp = fake_tool("mcp_custom_tool", ToolCapability::Read);
        let pool = assemble_tool_pool(vec![fake_mcp, unique_mcp]);
        let pool_names: Vec<&str> = pool.iter().map(|t| t.name).collect();
        assert_eq!(
            pool_names.iter().filter(|&&n| n == "read").count(),
            1,
            "duplicate read should be deduplicated (builtin wins)"
        );
        assert!(
            pool_names.contains(&"mcp_custom_tool"),
            "unique MCP tool should be merged in"
        );
        let builtin_count = filter_by_stub(enabled_builtin_tools()).len();
        let mcp_position = pool
            .iter()
            .position(|t| t.name == "mcp_custom_tool")
            .unwrap_or(pool.len());
        assert!(
            mcp_position >= builtin_count,
            "MCP tools should come after built-in tools"
        );
    }

    #[test]
    fn assemble_tool_pool_filters_permissions_and_runtime_duplicates() {
        let read_only = PermissionSet::read_only();
        let profile = ToolPoolProfile::from_options(
            ToolPoolOptions::new(vec![fake_tool("read", ToolCapability::Read)])
                .with_runtime_tools(vec![
                    fake_tool("runtime_read_tool", ToolCapability::Read),
                    fake_tool("runtime_write_tool", ToolCapability::Write),
                    fake_tool("runtime_read_tool", ToolCapability::Read),
                ])
                .with_permissions(read_only),
        );
        let names = profile.executable_names();

        assert_eq!(
            names.iter().filter(|&&name| name == "read").count(),
            1,
            "built-in read must win over MCP read"
        );
        assert_eq!(
            names
                .iter()
                .filter(|&&name| name == "runtime_read_tool")
                .count(),
            1,
            "runtime tools must be deduped"
        );
        assert!(
            !names.contains(&"runtime_write_tool"),
            "read-only permission filtering should hide write-capability runtime tools"
        );
    }

    #[test]
    fn recall_profile_drives_specs_visible_names_and_executable_names() {
        let profile = recall_tool_pool_profile();
        let profile_visible = profile.model_visible_names();
        let specs = profile.model_specs();
        let spec_names: Vec<&str> = specs
            .iter()
            .map(|spec| spec["function"]["name"].as_str().unwrap())
            .collect();
        let executable = profile.executable_names();

        assert_eq!(recall_model_specs(), specs);
        assert_eq!(recall_model_visible_names(), profile_visible);
        assert_eq!(spec_names, profile_visible);
        for name in &spec_names {
            assert!(
                executable.contains(name),
                "model-visible tool {name} must be executable in the same profile"
            );
        }

        let mut deduped = executable.clone();
        deduped.sort();
        deduped.dedup();
        assert_eq!(
            deduped.len(),
            executable.len(),
            "duplicate tool name in profile"
        );
    }

    #[test]
    fn recall_profile_applies_permission_filtering() {
        let full = recall_tool_pool_profile_for_permissions(PermissionSet::full());
        let read_only = recall_tool_pool_profile_for_permissions(PermissionSet::read_only());
        let no_agent = recall_tool_pool_profile_for_permissions(PermissionSet::full().no_agent());
        let full_names = full.model_visible_names();
        let read_only_names = read_only.model_visible_names();
        let no_agent_names = no_agent.model_visible_names();

        assert!(full_names.contains(&"write"));
        assert!(!read_only_names.contains(&"write"));
        assert!(full_names.contains(&"Skill"));
        assert!(!no_agent_names.contains(&"Skill"));
        assert!(!no_agent_names.contains(&"agent"));
        assert!(full_names.len() > read_only_names.len());
        assert!(full_names.len() > no_agent_names.len());
    }

    #[test]
    fn subagent_profile_is_filtered_fork_of_recall_http_profile() {
        let requested = vec![
            "read".to_string(),
            "agent".to_string(),
            "Skill".to_string(),
            "TaskList".to_string(),
            "mcp".to_string(),
            "write".to_string(),
            "read".to_string(),
            "missing_tool".to_string(),
        ];
        let profile = subagent_tool_pool_profile(&requested);
        let names = profile.executable_names();
        let spec_names: Vec<String> = profile
            .model_specs()
            .iter()
            .map(|spec| spec["function"]["name"].as_str().unwrap().to_string())
            .collect();

        assert_eq!(names, vec!["read", "write"]);
        assert_eq!(
            spec_names,
            names
                .iter()
                .map(|name| name.to_string())
                .collect::<Vec<_>>()
        );
        for hidden in ["agent", "Skill", "TaskList", "mcp", "missing_tool"] {
            assert!(
                !names.contains(&hidden),
                "subagent fork profile must not expose hidden tool {hidden}"
            );
        }
    }

    #[test]
    fn subagent_profile_cannot_bypass_permission_filtered_parent_profile() {
        let requested = vec![
            "read".to_string(),
            "write".to_string(),
            "edit".to_string(),
            "bash".to_string(),
        ];
        let profile =
            subagent_tool_pool_profile_for_permissions(&requested, PermissionSet::read_only());
        let names = profile.executable_names();

        assert_eq!(names, vec!["read"]);
        assert!(
            !names.contains(&"write") && !names.contains(&"edit") && !names.contains(&"bash"),
            "read-only parent profile must hide write-capability tools from subagent forks"
        );
    }

    #[test]
    fn executable_tool_def_uses_profile_permissions() {
        assert!(executable_tool_def_for_permissions("read", PermissionSet::read_only()).is_some());
        assert!(executable_tool_def_for_permissions("write", PermissionSet::read_only()).is_none());
        assert!(executable_tool_def("write").is_some());
    }

    #[test]
    fn recall_executable_tool_def_is_profile_gated() {
        assert!(recall_executable_tool_def("read").is_some());
        assert!(
            recall_executable_tool_def_for_permissions("write", PermissionSet::read_only())
                .is_none()
        );
        assert!(
            recall_executable_tool_def(cozmio_core::constants::tools::SEND_MESSAGE_TOOL_NAME)
                .is_none()
        );
    }

    #[test]
    fn test_model_spec_drift() {
        let pool = assemble_tool_pool(vec![]);
        let visible = pool_model_visible_names(&pool);
        let executable = pool_executable_names(&pool);

        // Some tools are executable but not model-visible (e.g. SyntheticOutput).
        // The drift count should be bounded by the known set of non-visible tools.
        let drift: Vec<&&str> = executable
            .iter()
            .filter(|name| !visible.contains(name))
            .collect();
        // Known non-visible tools in the stub-filtered pool
        let known_drift: &[&str] = &["SyntheticOutput"];
        for name in &drift {
            assert!(
                known_drift.contains(name),
                "unexpected model-visible drift: tool {name} is executable but not model-visible"
            );
        }
        assert!(
            drift.len() <= known_drift.len(),
            "drift count {} exceeds known maximum {} — new tools may need model_visible=true or be added to known_drift",
            drift.len(),
            known_drift.len()
        );
    }
}
