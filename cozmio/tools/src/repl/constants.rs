//! REPL mode constants and feature gate.
//!
//! REPL mode is default-on for interactive CLI usage. SDK entrypoints
//! are NOT defaulted on -- SDK consumers script direct tool calls and
//! REPL mode would hide those tools.

use once_cell::sync::Lazy;
use std::collections::HashSet;

pub const REPL_TOOL_NAME: &str = cozmio_core::constants::tools::REPL_TOOL_NAME;

/// Tool names that are hidden from direct model use when REPL mode is on,
/// forcing the model to use REPL for batch operations.
pub static REPL_ONLY_TOOLS: Lazy<HashSet<&'static str>> = Lazy::new(|| {
    [
        cozmio_core::constants::tools::READ_TOOL_NAME_LC,
        cozmio_core::constants::tools::WRITE_TOOL_NAME_LC,
        cozmio_core::constants::tools::EDIT_TOOL_NAME_LC,
        cozmio_core::constants::tools::GLOB_TOOL_NAME_LC,
        cozmio_core::constants::tools::GREP_TOOL_NAME_LC,
        cozmio_core::constants::tools::BASH_TOOL_NAME_LC,
        cozmio_core::constants::tools::NOTEBOOK_EDIT_TOOL_NAME,
        cozmio_core::constants::tools::AGENT_TOOL_NAME_LC,
    ]
    .into_iter()
    .collect()
});

/// Whether REPL mode is enabled.
///
/// REPL mode is default-on for ants in the interactive CLI (opt out with
/// `CLAUDE_CODE_REPL=0`). The legacy `CLAUDE_REPL_MODE=1` also forces it on.
///
/// SDK entrypoints are NOT defaulted on -- SDK consumers script direct
/// tool calls and REPL mode would hide those tools.
pub fn is_repl_mode_enabled() -> bool {
    // Explicit opt-out via env var.
    if let Ok(v) = std::env::var("CLAUDE_CODE_REPL") {
        if v == "0" || v.to_lowercase() == "false" {
            return false;
        }
    }
    // Legacy opt-in.
    if let Ok(v) = std::env::var("CLAUDE_REPL_MODE") {
        if v == "1" || v.to_lowercase() == "true" {
            return true;
        }
    }
    // Default on for CLI entrypoints.
    std::env::var("CLAUDE_CODE_ENTRYPOINT").map(|e| e == "cli").unwrap_or(false)
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn repl_only_tools_contains_expected_names() {
        assert!(REPL_ONLY_TOOLS.contains("read"));
        assert!(REPL_ONLY_TOOLS.contains("write"));
        assert!(REPL_ONLY_TOOLS.contains("bash"));
        assert!(REPL_ONLY_TOOLS.contains("agent"));
    }
}
