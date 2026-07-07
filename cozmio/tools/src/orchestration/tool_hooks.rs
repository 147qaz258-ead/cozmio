//! Tool hook execution -- re-exports from sub-modules.
//!
//! The original `toolHooks.ts` (651 lines) is split into:
//! - `tool_hooks_pre` -- `runPreToolUseHooks`
//! - `tool_hooks_post` -- `runPostToolUseHooks`, `runPostToolUseFailureHooks`
//! - `tool_hooks_resolve` -- `resolveHookPermissionDecision`

pub use super::tool_hooks_post::{
    run_post_tool_use_failure_hooks, run_post_tool_use_hooks, PostHookResult,
};
pub use super::tool_hooks_pre::{run_pre_tool_use_hooks, PreHookResult};
pub use super::tool_hooks_resolve::{resolve_hook_permission_decision, ResolvedPermissionDecision};
