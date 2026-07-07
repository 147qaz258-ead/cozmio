//! Query loop dependencies (injectable for testing).
//!
//! The query loop depends on external services (model API, tool execution,
//! permission checks, etc.). These are injected via QueryDeps so the loop
//! can be tested in isolation.

use std::path::PathBuf;

/// Dependencies injected into the query loop.
pub struct QueryDeps {
    /// Working directory for the query.
    pub cwd: PathBuf,
}

/// Result from a model API call.
pub enum CallModelResult {
    Stream(Box<dyn std::any::Any>),
    Error(String),
}

/// Result from a tool execution.
pub struct ToolExecResult {
    pub output: String,
    pub is_error: bool,
}

/// Result from a permission check.
pub enum PermissionResult {
    Allowed,
    Denied { reason: String },
    Ask { message: String },
}
