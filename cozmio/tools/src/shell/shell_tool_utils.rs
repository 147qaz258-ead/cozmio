//! Shell tool utility functions.
//!
//! Runtime gates and constants shared across shell tool implementations.

use super::shell_provider::ShellType;

/// Tool names for shell tools — re-exported from cozmio_core.
pub use cozmio_core::constants::tools::{BASH_TOOL_NAME, POWERSHELL_TOOL_NAME, SHELL_TOOL_NAMES};

/// Runtime gate for PowerShellTool. Windows-only.
///
/// On Windows, Ant users default to enabled (opt-out via env=0);
/// external users default to disabled (opt-in via env=1).
/// On non-Windows platforms, always returns false.
pub fn is_power_shell_tool_enabled() -> bool {
    if !cfg!(target_os = "windows") {
        return false;
    }
    // Check user type for ant vs external default
    match std::env::var("USER_TYPE").as_deref() {
        Ok("ant") => !is_env_defined_falsy("CLAUDE_CODE_USE_POWERSHELL_TOOL"),
        _ => is_env_truthy("CLAUDE_CODE_USE_POWERSHELL_TOOL"),
    }
}

/// Check if an env var is defined and set to a falsy value ("0", "false", "no").
fn is_env_defined_falsy(key: &str) -> bool {
    match std::env::var(key) {
        Ok(val) => matches!(val.to_lowercase().as_str(), "0" | "false" | "no" | ""),
        Err(_) => false,
    }
}

/// Check if an env var is defined and set to a truthy value.
fn is_env_truthy(key: &str) -> bool {
    match std::env::var(key) {
        Ok(val) => {
            let lower = val.to_lowercase();
            matches!(lower.as_str(), "1" | "true" | "yes")
        }
        Err(_) => false,
    }
}

/// Resolve a shell type from its string name.
pub fn shell_type_from_str(s: &str) -> Option<ShellType> {
    match s.to_lowercase().as_str() {
        "bash" => Some(ShellType::Bash),
        "powershell" | "pwsh" => Some(ShellType::PowerShell),
        _ => None,
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn shell_type_from_str_variants() {
        assert_eq!(shell_type_from_str("bash"), Some(ShellType::Bash));
        assert_eq!(
            shell_type_from_str("PowerShell"),
            Some(ShellType::PowerShell)
        );
        assert_eq!(shell_type_from_str("pwsh"), Some(ShellType::PowerShell));
        assert_eq!(shell_type_from_str("unknown"), None);
    }
}
