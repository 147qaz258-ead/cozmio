//! Generic model tool surface.
//!
//! This module is the shared registry and in-process dispatch surface for
//! read/grep/glob/write/edit/bash/web_fetch/agent. The HTTP query API remains
//! a transport layer.

pub mod agent;
pub mod app_state;
pub mod ask_user;
pub mod bash;
pub mod bash_security;
pub mod brief;
pub mod config_tool;
pub mod edit;
pub mod enter_plan_mode;
pub mod enter_worktree;
pub mod exit_plan_mode;
pub mod exit_worktree;
pub mod file_history;
pub mod get_screenshot;
pub mod glob;
pub mod grep;
pub mod list_mcp_resources;
pub mod lsp;
pub mod mcp;
pub mod mcp_auth;
pub mod memory_search;
pub mod middleware;
pub mod notebook_edit;
pub mod path_validation;
pub mod permission;
pub mod read;
pub mod read_mcp_resource;
pub mod registry;
pub mod remote_trigger;
pub mod schedule_cron;
pub mod send_message;
pub mod shared;
pub mod shell;
pub mod skill;
pub mod sleep;
pub mod synthetic_output;
pub mod task_create;
pub mod task_get;
pub mod task_list;
pub mod task_stop;
pub mod task_update;
pub mod team_create;
pub mod team_delete;
pub mod todo_write;
pub mod tool_context;
pub mod tool_def;
pub mod tool_error;
pub mod tool_result_storage;
pub mod tool_runtime;
pub mod tool_search;
pub mod web_fetch;
pub mod web_search;
pub mod write;

// RP-3: Untranslated modules from claude-code -- source files contain TypeScript,
// not Rust. Kept behind `untranslated` feature gate until ported. Do NOT remove
// the gate without first converting the .rs files to valid Rust.
#[cfg(feature = "untranslated")]
pub mod cache;
// RP-13: orchestration/ has been translated from TypeScript to Rust.
pub mod orchestration;
#[cfg(feature = "untranslated")]
pub mod storage;

// Re-exports: primary API surface
pub use app_state::{
    AppState, PlanModeState, TaskEntry, TaskStore, TeamEntry, TeamStore, WorktreeEntry,
    WorktreeStore,
};
pub use tool_context::{
    ContextPatch, MailboxSender, McpResourceContent, McpResourceEntry, McpToolCaller,
    ModelContextMessage, SkillInfo, SkillLookup, SkillUsageRecord, SkillUsageRecorder, ToolContext,
    ToolPermissionContext, ToolResultEnvelope, ToolUseContext,
};
pub use tool_def::{
    BuiltTool, McpInfo, PermissionResult, ToolCapability, ToolDef, ToolExecutionKind,
};
pub use tool_error::{map_tool_error, ToolError, WorldToolResponse};

#[cfg(test)]
mod tests {
    use std::path::PathBuf;
    use std::sync::Arc;

    use super::*;

    fn manifest_for(data_dir: &std::path::Path) -> cozmio_memory::CapabilityManifest {
        cozmio_memory::CapabilityManifest {
            roots: cozmio_memory::workspace_bootstrap::default_roots(data_dir),
        }
    }

    #[test]
    fn default_context_exposes_tool_results_as_read_only_root() {
        let tmp = tempfile::tempdir().unwrap();
        let ctx = ToolContext::new(tmp.path().to_path_buf());

        assert!(ctx.root_has_capability("tool_results", "read"));
        assert!(!ctx.root_has_capability("tool_results", "write"));
        assert!(ctx
            .alias_paths()
            .iter()
            .any(|(alias, _)| alias == "tool_results"));
        assert!(ctx
            .readable_roots()
            .iter()
            .any(|path| path.ends_with("tool_results")));
        assert!(!ctx
            .writable_roots()
            .iter()
            .any(|path| path.ends_with("tool_results")));
    }

    #[test]
    fn manifest_context_adds_tool_results_alias_without_mutating_manifest() {
        let tmp = tempfile::tempdir().unwrap();
        let data_dir = tmp.path().to_path_buf();
        let manifest = manifest_for(&data_dir);
        let ctx = ToolContext::with_manifest(data_dir, manifest.clone());

        assert_eq!(manifest.roots.len(), 4);
        assert!(ctx
            .alias_paths()
            .iter()
            .any(|(alias, _)| alias == "tool_results"));
        assert!(ctx
            .readable_roots()
            .iter()
            .any(|path| path.ends_with("tool_results")));
        assert!(!ctx
            .writable_roots()
            .iter()
            .any(|path| path.ends_with("tool_results")));
    }

    #[test]
    fn test_app_state_tasks() {
        let state = AppState::default();
        let mut ctx = ToolContext::new(PathBuf::new());
        ctx.app_state = Some(Arc::new(state));

        // Create tasks
        let create = task_create::TaskCreateTool;
        let r = create
            .execute(
                &ctx,
                &serde_json::json!({"subject": "t1", "description": "first task"}),
            )
            .expect("create t1");
        assert_eq!(r["status"], "created");

        let r = create
            .execute(
                &ctx,
                &serde_json::json!({"subject": "t2", "description": "second task"}),
            )
            .expect("create t2");
        assert_eq!(r["status"], "created");

        // List tasks
        let list = task_list::TaskListTool;
        let r = list.execute(&ctx, &serde_json::json!({})).expect("list");
        let tasks = r["tasks"].as_array().expect("tasks array");
        assert_eq!(tasks.len(), 2);
        assert_eq!(tasks[0]["status"], "pending");

        // Get task
        let get = task_get::TaskGetTool;
        let r = get
            .execute(&ctx, &serde_json::json!({"taskId": "t1"}))
            .expect("get t1");
        assert_eq!(r["id"], "t1");
        assert_eq!(r["description"], "first task");

        // Update task
        let update = task_update::TaskUpdateTool;
        let r = update
            .execute(
                &ctx,
                &serde_json::json!({"taskId": "t1", "status": "in_progress"}),
            )
            .expect("update t1");
        assert_eq!(r["status"], "updated");

        let r = get
            .execute(&ctx, &serde_json::json!({"taskId": "t1"}))
            .expect("get t1 after update");
        assert_eq!(r["status"], "in_progress");

        // Stop task
        let stop = task_stop::TaskStopTool;
        let r = stop
            .execute(&ctx, &serde_json::json!({"task_id": "t2"}))
            .expect("stop t2");
        assert_eq!(r["status"], "stopped");

        let r = get
            .execute(&ctx, &serde_json::json!({"taskId": "t2"}))
            .expect("get t2 after stop");
        assert_eq!(r["status"], "stopped");
    }
}
