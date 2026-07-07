//! Tool invocation context and permission context (RP-2 / RP-14).

use std::path::PathBuf;
use std::sync::Arc;

use crate::app_state::AppState;
pub use crate::tool_runtime::{
    ContextPatch, MailboxSender, McpResourceContent, McpResourceEntry, McpToolCaller,
    ModelContextMessage, SkillInfo, SkillLookup, SkillUsageRecord, SkillUsageRecorder,
    ToolResultEnvelope,
};

/// Permission context carried alongside a tool invocation.
///
/// Simple struct for now; will be expanded in later RPs to include
/// per-tool permission overrides, TTL, and grant source.
#[derive(Debug, Clone, Default)]
pub struct ToolPermissionContext {
    /// Named permission mode in effect (e.g. "default", "plan", "autoaccept").
    pub permission_mode: String,
    /// Active permission rule identifiers.
    pub rules: Vec<String>,
}

/// Enriched context passed to every tool invocation.
///
/// Renamed from `ToolContext` (RP-2) to signal that this struct captures
/// the full per-invocation context, not just static app state.
/// A type alias `ToolContext = ToolUseContext` preserves backward compatibility.
#[derive(Clone)]
pub struct ToolUseContext {
    pub data_dir: PathBuf,
    pub manifest: Option<cozmio_memory::CapabilityManifest>,
    /// Session ID for the current conversation.
    pub session_id: Option<String>,
    /// Run ID for the current execution.
    pub run_id: Option<String>,
    /// Current working directory for path resolution.
    pub cwd: Option<PathBuf>,
    /// Permission context active for this invocation.
    pub permission_context: Option<ToolPermissionContext>,
    /// Unique identifier for this specific tool-use call.
    pub tool_use_id: Option<String>,
    /// Shared application state (tasks, teams, plan-mode, worktrees).
    /// `None` when the context is constructed outside the runtime loop.
    pub app_state: Option<Arc<AppState>>,
    /// MCP tool caller for invoking tools on MCP servers.
    /// `None` when no MCP runtime is available.
    pub mcp_caller: Option<Arc<dyn McpToolCaller>>,
    /// Skill lookup for resolving skill names to content.
    /// `None` when no skill runtime is available.
    pub skill_lookup: Option<Arc<dyn SkillLookup>>,
    /// Skill usage recorder for feeding mechanical usage facts to runtime.
    /// `None` when no skill evolution runtime is available.
    pub skill_usage_recorder: Option<Arc<dyn SkillUsageRecorder>>,
    /// Mailbox sender for inter-agent messaging.
    /// `None` when no mailbox runtime is available.
    pub mailbox_sender: Option<Arc<dyn MailboxSender>>,
}

impl std::fmt::Debug for ToolUseContext {
    fn fmt(&self, f: &mut std::fmt::Formatter<'_>) -> std::fmt::Result {
        f.debug_struct("ToolUseContext")
            .field("data_dir", &self.data_dir)
            .field("manifest", &self.manifest)
            .field("session_id", &self.session_id)
            .field("run_id", &self.run_id)
            .field("cwd", &self.cwd)
            .field("permission_context", &self.permission_context)
            .field("tool_use_id", &self.tool_use_id)
            .field("app_state", &self.app_state)
            .field("mcp_caller", &self.mcp_caller.is_some())
            .field("skill_lookup", &self.skill_lookup.is_some())
            .field("skill_usage_recorder", &self.skill_usage_recorder.is_some())
            .field("mailbox_sender", &self.mailbox_sender.is_some())
            .finish()
    }
}

/// Backward-compatible alias -- existing code can keep using `ToolContext`.
pub type ToolContext = ToolUseContext;

impl ToolUseContext {
    fn tool_results_root(&self) -> PathBuf {
        self.data_dir.join("tool_results")
    }

    pub fn new(data_dir: PathBuf) -> Self {
        Self {
            data_dir,
            manifest: None,
            session_id: None,
            run_id: None,
            cwd: None,
            permission_context: None,
            tool_use_id: None,
            app_state: None,
            mcp_caller: None,
            skill_lookup: None,
            skill_usage_recorder: None,
            mailbox_sender: None,
        }
    }

    pub fn with_manifest(data_dir: PathBuf, manifest: cozmio_memory::CapabilityManifest) -> Self {
        Self {
            data_dir,
            manifest: Some(manifest),
            session_id: None,
            run_id: None,
            cwd: None,
            permission_context: None,
            tool_use_id: None,
            app_state: None,
            mcp_caller: None,
            skill_lookup: None,
            skill_usage_recorder: None,
            mailbox_sender: None,
        }
    }

    pub fn from_data_dir(data_dir: PathBuf) -> Self {
        let app_paths = cozmio_context::paths::AppPaths::new(&data_dir);
        let roots_json = app_paths.config.root;
        let legacy_roots_json = data_dir.join("capabilities").join("roots.json");
        // Prefer config/roots.json; fall back to legacy capabilities/roots.json
        let path = if roots_json.exists() {
            &roots_json
        } else if legacy_roots_json.exists() {
            &legacy_roots_json
        } else {
            // Neither exists -- return without manifest
            return Self {
                data_dir,
                manifest: None,
                session_id: None,
                run_id: None,
                cwd: None,
                permission_context: None,
                tool_use_id: None,
                app_state: None,
                mcp_caller: None,
                skill_lookup: None,
                skill_usage_recorder: None,
                mailbox_sender: None,
            };
        };
        match cozmio_memory::workspace_bootstrap::load_capability_manifest(path) {
            Ok(Some(manifest)) => Self {
                data_dir,
                manifest: Some(manifest),
                session_id: None,
                run_id: None,
                cwd: None,
                permission_context: None,
                tool_use_id: None,
                app_state: None,
                mcp_caller: None,
                skill_lookup: None,
                skill_usage_recorder: None,
                mailbox_sender: None,
            },
            _ => Self {
                data_dir,
                manifest: None,
                session_id: None,
                run_id: None,
                cwd: None,
                permission_context: None,
                tool_use_id: None,
                app_state: None,
                mcp_caller: None,
                skill_lookup: None,
                skill_usage_recorder: None,
                mailbox_sender: None,
            },
        }
    }

    pub fn readable_roots(&self) -> Vec<PathBuf> {
        if let Some(m) = &self.manifest {
            let mut roots: Vec<PathBuf> = m
                .roots
                .iter()
                .filter(|r| r.read)
                .map(|r| PathBuf::from(&r.path))
                .collect();
            roots.push(self.tool_results_root());
            roots
        } else {
            vec![
                self.data_dir.join("state").join("world"),
                self.data_dir.join("memory"),
                self.tool_results_root(),
            ]
        }
    }

    pub fn writable_roots(&self) -> Vec<PathBuf> {
        if let Some(m) = &self.manifest {
            m.roots
                .iter()
                .filter(|r| r.write)
                .map(|r| PathBuf::from(&r.path))
                .collect()
        } else {
            vec![self.data_dir.join("memory")]
        }
    }

    pub fn alias_paths(&self) -> Vec<(String, PathBuf)> {
        if let Some(m) = &self.manifest {
            let mut aliases: Vec<(String, PathBuf)> = m
                .roots
                .iter()
                .map(|r| (r.alias.clone(), PathBuf::from(&r.path)))
                .collect();
            aliases.push(("tool_results".to_string(), self.tool_results_root()));
            aliases
        } else {
            vec![
                (
                    "world".to_string(),
                    self.data_dir.join("state").join("world"),
                ),
                ("memory".to_string(), self.data_dir.join("memory")),
                ("tool_results".to_string(), self.tool_results_root()),
            ]
        }
    }

    pub fn root_has_capability(&self, alias: &str, cap: &str) -> bool {
        if alias == "tool_results" {
            return cap == "read";
        }
        if let Some(m) = &self.manifest {
            m.roots
                .iter()
                .find(|r| r.alias == alias)
                .map(|r| match cap {
                    "read" => r.read,
                    "write" => r.write,
                    _ => false,
                })
                .unwrap_or(false)
        } else {
            match (alias, cap) {
                ("world", "read")
                | ("memory", "read")
                | ("memory", "write")
                | ("tool_results", "read") => true,
                _ => false,
            }
        }
    }

    pub fn allowed_roots(&self) -> Vec<PathBuf> {
        self.readable_roots()
    }

    /// Whether the context requires an explicit `canUseTool` permission check
    /// before allowing a tool to execute.
    ///
    /// In the TS source, this is `toolUseContext.requireCanUseTool`.
    /// Returns `true` when in a permission mode that requires explicit
    /// confirmation (e.g. "default" or "supervised").
    pub fn require_can_use_tool(&self) -> bool {
        self.permission_context
            .as_ref()
            .map(|pc| pc.permission_mode != "auto")
            .unwrap_or(true)
    }
}
