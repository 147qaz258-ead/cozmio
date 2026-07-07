//! Tool execution middleware hooks.

#![allow(deprecated)]

use std::path::Path;

use serde_json::Value;

use super::permission::{GateResult, PermissionGate, PermissionSet};
use super::{BuiltTool, ToolCapability, ToolContext, ToolExecutionKind};

#[derive(Debug, Clone, PartialEq)]
pub enum MiddlewareResult {
    Continue,
    ModifyArgs(Value),
    ModifyResult(Value),
    Block(String),
}

pub trait ToolMiddleware: Send + Sync {
    fn name(&self) -> &str;
    fn before(&self, ctx: &ToolContext, tool_name: &str, args: &Value) -> MiddlewareResult;
    fn after(&self, ctx: &ToolContext, tool_name: &str, result: &Value) -> MiddlewareResult;
}

/// **Deprecated bridge layer (RP-6).**
///
/// This struct will be removed once the reactor (RP-4) migrates to calling the
/// hooks crate directly. Do not add new middleware; add hooks instead.
#[deprecated(note = "Use hooks crate directly instead. See RP-6.")]
pub struct MiddlewareChain {
    middlewares: Vec<Box<dyn ToolMiddleware>>,
}

#[allow(deprecated)]
impl MiddlewareChain {
    pub fn new(defaults: bool) -> Self {
        let mut chain = Self {
            middlewares: Vec::new(),
        };
        if defaults {
            chain.middlewares.push(Box::new(AuditMiddleware));
            chain.middlewares.push(Box::new(PathValidationMiddleware));
            chain.middlewares.push(Box::new(DangerousCommandMiddleware));
            chain.middlewares.push(Box::new(MemoryPathMiddleware));
        }
        chain
    }

    pub fn with(middlewares: Vec<Box<dyn ToolMiddleware>>) -> Self {
        Self { middlewares }
    }

    pub fn run_before(
        &self,
        ctx: &ToolContext,
        tool_name: &str,
        args: &Value,
    ) -> Result<Value, String> {
        let mut current = args.clone();
        for middleware in &self.middlewares {
            match middleware.before(ctx, tool_name, &current) {
                MiddlewareResult::Continue => {}
                MiddlewareResult::ModifyArgs(next) => current = next,
                MiddlewareResult::ModifyResult(_) => {}
                MiddlewareResult::Block(reason) => return Err(reason),
            }
        }
        Ok(current)
    }

    pub fn run_after(
        &self,
        ctx: &ToolContext,
        tool_name: &str,
        result: &Value,
    ) -> Result<Value, String> {
        let mut current = result.clone();
        for middleware in &self.middlewares {
            match middleware.after(ctx, tool_name, &current) {
                MiddlewareResult::Continue => {}
                MiddlewareResult::ModifyResult(next) => current = next,
                MiddlewareResult::ModifyArgs(_) => {}
                MiddlewareResult::Block(reason) => return Err(reason),
            }
        }
        Ok(current)
    }
}

#[deprecated(note = "Use hooks crate directly instead. See RP-6.")]
pub struct AuditMiddleware;

#[allow(deprecated)]
impl ToolMiddleware for AuditMiddleware {
    fn name(&self) -> &str {
        "audit"
    }

    fn before(&self, _ctx: &ToolContext, tool_name: &str, _args: &Value) -> MiddlewareResult {
        log::debug!("[tool_middleware] before tool={tool_name}");
        MiddlewareResult::Continue
    }

    fn after(&self, _ctx: &ToolContext, tool_name: &str, _result: &Value) -> MiddlewareResult {
        log::debug!("[tool_middleware] after tool={tool_name}");
        MiddlewareResult::Continue
    }
}

#[deprecated(note = "Use hooks crate directly instead. See RP-6.")]
pub struct PathValidationMiddleware;

#[allow(deprecated)]
impl ToolMiddleware for PathValidationMiddleware {
    fn name(&self) -> &str {
        "path_validation"
    }

    fn before(&self, ctx: &ToolContext, tool_name: &str, args: &Value) -> MiddlewareResult {
        for key in ["path", "file_path"] {
            let Some(path) = args.get(key).and_then(|value| value.as_str()) else {
                continue;
            };
            let capability = if matches!(
                tool_name,
                cozmio_core::constants::tools::WRITE_TOOL_NAME_LC
                    | cozmio_core::constants::tools::EDIT_TOOL_NAME_LC
                    | cozmio_core::constants::tools::BASH_TOOL_NAME_LC
            ) {
                "write"
            } else {
                "read"
            };
            if path.contains(".git/") || path.contains(".git\\") {
                return MiddlewareResult::Block("Path denied by middleware".to_string());
            }
            if capability == "write"
                && !ctx
                    .alias_paths()
                    .iter()
                    .any(|(alias, _)| path.starts_with(&format!("{alias}/")))
            {
                return MiddlewareResult::Continue;
            }
        }
        MiddlewareResult::Continue
    }

    fn after(&self, _ctx: &ToolContext, _tool_name: &str, _result: &Value) -> MiddlewareResult {
        MiddlewareResult::Continue
    }
}

#[deprecated(note = "Use hooks crate directly instead. See RP-6.")]
pub struct DangerousCommandMiddleware;

#[allow(deprecated)]
impl ToolMiddleware for DangerousCommandMiddleware {
    fn name(&self) -> &str {
        "dangerous_command"
    }

    fn before(&self, _ctx: &ToolContext, tool_name: &str, args: &Value) -> MiddlewareResult {
        if !matches!(
            tool_name,
            cozmio_core::constants::tools::BASH_TOOL_NAME_LC
                | "run_command"
                | "execute_command"
                | cozmio_core::constants::tools::POWERSHELL_TOOL_NAME
        ) {
            return MiddlewareResult::Continue;
        }
        let tool = BuiltTool {
            name: cozmio_core::constants::tools::BASH_TOOL_NAME_LC,
            description: "",
            spec: serde_json::json!({}),
            execution: ToolExecutionKind::Http,
            capability: ToolCapability::Write,
            model_visible: true,
            is_concurrency_safe: false,
            is_read_only: false,
        };
        let gate = PermissionGate {
            set: PermissionSet::full(),
            ..PermissionGate::default()
        };
        match gate.check(&tool, args) {
            GateResult::Allowed => MiddlewareResult::Continue,
            GateResult::NeedsConfirmation => {
                MiddlewareResult::Block("Command requires confirmation".to_string())
            }
            GateResult::Denied(reason) => MiddlewareResult::Block(reason),
        }
    }

    fn after(&self, _ctx: &ToolContext, _tool_name: &str, _result: &Value) -> MiddlewareResult {
        MiddlewareResult::Continue
    }
}

/// **Deprecated (RP-6).** Migrate to hooks crate.
///
/// Middleware that syncs write operations on `memory/` paths to the
/// memory_entries table (RP-1).
///
/// On `after()`, if the write was successful and the path starts with
/// `memory/`, the content is re-read from disk and synced to the
/// memory_entries table. Sync failure does NOT block the write operation.
#[deprecated(note = "Use hooks crate directly instead. See RP-6.")]
pub struct MemoryPathMiddleware;

#[allow(deprecated)]
impl ToolMiddleware for MemoryPathMiddleware {
    fn name(&self) -> &str {
        "memory_path_sync"
    }

    fn before(&self, _ctx: &ToolContext, _tool_name: &str, _args: &Value) -> MiddlewareResult {
        MiddlewareResult::Continue
    }

    fn after(&self, ctx: &ToolContext, tool_name: &str, result: &Value) -> MiddlewareResult {
        if tool_name != cozmio_core::constants::tools::WRITE_TOOL_NAME_LC {
            return MiddlewareResult::Continue;
        }

        // Check if the result indicates success
        let ok = result.get("ok").and_then(|v| v.as_bool()).unwrap_or(false);
        if !ok {
            return MiddlewareResult::Continue;
        }

        // Check if the path starts with "memory/"
        let path_str = match result.get("path").and_then(|v| v.as_str()) {
            Some(p) => p.to_string(),
            None => return MiddlewareResult::Continue,
        };

        if !path_str.starts_with("memory/") {
            return MiddlewareResult::Continue;
        }

        // Re-read content from the resolved file on disk
        let resolved = resolve_alias_path(ctx, &path_str);
        let content = match resolved {
            Ok(p) => std::fs::read_to_string(&p).unwrap_or_default(),
            Err(e) => {
                log::warn!("[memory_path_sync] failed to resolve path for sync: {e}");
                return MiddlewareResult::Continue;
            }
        };

        // Sync to memory_entries table
        let file_path = Path::new(&path_str);
        if let Err(e) = cozmio_memory::memory_entries_store::sync_from_write_tool(
            &ctx.data_dir,
            file_path,
            &content,
            &path_str,
        ) {
            log::warn!("[memory_path_sync] sync failed: {e}");
        }

        MiddlewareResult::Continue
    }
}

/// Resolve an alias path (e.g. "memory/USER.md") to an absolute path
/// using the capability manifest.
fn resolve_alias_path(ctx: &ToolContext, alias_path: &str) -> Result<std::path::PathBuf, String> {
    let parts: Vec<&str> = alias_path.splitn(2, '/').collect();
    if parts.len() < 2 {
        return Err(format!("invalid alias path: {alias_path}"));
    }
    let alias = parts[0];
    let relative = parts[1];

    for (a, abs_path) in ctx.alias_paths() {
        if a == alias {
            return Ok(abs_path.join(relative));
        }
    }
    Err(format!("unknown alias: {alias}"))
}

// ---------------------------------------------------------------------------
// Bridge functions (RP-6) — reactor calls these instead of MiddlewareChain
// directly.  RP-4 will swap the implementation to call the hooks crate.
// ---------------------------------------------------------------------------

/// Bridge entry for pre-tool hooks via the deprecated MiddlewareChain.
///
/// Reactor should call this instead of `chain.run_before()` directly so that
/// RP-4 can replace the body with a hooks-crate call without touching callers.
#[allow(deprecated)]
pub fn run_pre_tool_hooks_via_middleware(
    chain: &MiddlewareChain,
    ctx: &ToolContext,
    tool_name: &str,
    args: &Value,
) -> Result<Value, String> {
    chain.run_before(ctx, tool_name, args)
}

/// Bridge entry for post-tool hooks via the deprecated MiddlewareChain.
///
/// Reactor should call this instead of `chain.run_after()` directly so that
/// RP-4 can replace the body with a hooks-crate call without touching callers.
#[allow(deprecated)]
pub fn run_post_tool_hooks_via_middleware(
    chain: &MiddlewareChain,
    ctx: &ToolContext,
    tool_name: &str,
    result: &Value,
) -> Result<Value, String> {
    chain.run_after(ctx, tool_name, result)
}

#[cfg(test)]
#[allow(deprecated)]
mod tests {
    use super::*;

    struct Blocker;

    impl ToolMiddleware for Blocker {
        fn name(&self) -> &str {
            "blocker"
        }

        fn before(&self, _ctx: &ToolContext, _tool_name: &str, _args: &Value) -> MiddlewareResult {
            MiddlewareResult::Block("blocked".to_string())
        }

        fn after(&self, _ctx: &ToolContext, _tool_name: &str, _result: &Value) -> MiddlewareResult {
            MiddlewareResult::Continue
        }
    }

    struct Modify;

    impl ToolMiddleware for Modify {
        fn name(&self) -> &str {
            "modify"
        }

        fn before(&self, _ctx: &ToolContext, _tool_name: &str, args: &Value) -> MiddlewareResult {
            let mut next = args.clone();
            next["added"] = serde_json::json!(true);
            MiddlewareResult::ModifyArgs(next)
        }

        fn after(&self, _ctx: &ToolContext, _tool_name: &str, result: &Value) -> MiddlewareResult {
            let mut next = result.clone();
            next["after"] = serde_json::json!(true);
            MiddlewareResult::ModifyResult(next)
        }
    }

    fn ctx() -> (tempfile::TempDir, ToolContext) {
        let tmp = tempfile::tempdir().unwrap();
        (tmp, ToolContext::new(std::env::temp_dir()))
    }

    #[test]
    fn middleware_before_block() {
        let (_tmp, ctx) = ctx();
        let chain = MiddlewareChain::with(vec![Box::new(Blocker)]);
        let err = chain
            .run_before(&ctx, "read", &serde_json::json!({}))
            .unwrap_err();
        assert_eq!(err, "blocked");
    }

    #[test]
    fn middleware_before_modify_args() {
        let (_tmp, ctx) = ctx();
        let chain = MiddlewareChain::with(vec![Box::new(Modify)]);
        let out = chain
            .run_before(&ctx, "read", &serde_json::json!({}))
            .unwrap();
        assert_eq!(out["added"], true);
    }

    #[test]
    fn middleware_after_continue() {
        let (_tmp, ctx) = ctx();
        let chain = MiddlewareChain::with(vec![Box::new(Modify)]);
        let out = chain
            .run_after(&ctx, "read", &serde_json::json!({}))
            .unwrap();
        assert_eq!(out["after"], true);
    }

    #[test]
    fn middleware_blocks_dangerous_bash() {
        let (_tmp, ctx) = ctx();
        let chain = MiddlewareChain::new(true);
        let err = chain
            .run_before(
                &ctx,
                "bash",
                &serde_json::json!({"command": "git push --force origin main"}),
            )
            .unwrap_err();
        assert!(err.contains("Dangerous command"));
    }
}
