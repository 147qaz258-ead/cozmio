//! Default shell resolution.
//!
//! Resolution order: settings.default_shell -> "bash".
//! Platform default is "bash" everywhere — we do NOT auto-flip Windows to
//! PowerShell (would break existing Windows users with bash hooks).

use super::shell_provider::ShellType;

/// Resolve the default shell for input-box `!` commands.
///
/// Currently always returns `ShellType::Bash`. When a settings layer is
/// available, this function will consult `settings.default_shell` first.
pub fn resolve_default_shell() -> ShellType {
    // TODO: integrate with cozmio settings when available
    // let settings = get_initial_settings();
    // settings.default_shell.unwrap_or(ShellType::Bash)
    ShellType::Bash
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn default_shell_is_bash() {
        assert_eq!(resolve_default_shell(), ShellType::Bash);
    }
}
