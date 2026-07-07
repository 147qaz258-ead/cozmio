//! GitHub CLI (gh) read-only command definitions.
//!
//! Ant-only gh CLI commands (network-dependent). All commands include
//! the `ghIsDangerousCallback` to prevent network exfiltration via
//! `--repo HOST/OWNER/REPO` or positional URL arguments.

use super::git_shared_flags::merge_flags;
use super::types::{ExternalCommandConfig, FlagArgType};

/// Shared callback for all gh commands to prevent network exfiltration.
///
/// gh's repo argument accepts `[HOST/]OWNER/REPO` — when HOST is present
/// (3 segments), gh connects to that host's API. A prompt-injected model
/// can encode secrets as the OWNER segment and exfiltrate via DNS/HTTP.
///
/// Rejects:
/// - Any token with 2+ slashes (HOST/OWNER/REPO format)
/// - Any token with `://` (URL)
/// - Any token with `@` (SSH-style)
fn gh_is_dangerous_callback(_raw_command: &str, args: &[&str]) -> bool {
    for token in args {
        if token.is_empty() {
            continue;
        }
        // For flag tokens, extract the VALUE after `=` for inspection
        let value = if token.starts_with('-') {
            if let Some(eq_idx) = token.find('=') {
                let v = &token[eq_idx + 1..];
                if v.is_empty() {
                    continue;
                }
                v
            } else {
                continue; // flag without inline value
            }
        } else {
            token
        };

        // Skip values clearly not repo specs
        if !value.contains('/') && !value.contains("://") && !value.contains('@') {
            continue;
        }
        // URL schemes
        if value.contains("://") {
            return true;
        }
        // SSH-style: git@host:owner/repo
        if value.contains('@') {
            return true;
        }
        // 3+ segments = HOST/OWNER/REPO (normal is OWNER/REPO, 1 slash)
        let slash_count = value.matches('/').count();
        if slash_count >= 2 {
            return true;
        }
    }
    false
}

/// Returns the complete map of gh read-only command configurations.
pub fn gh_read_only_commands() -> Vec<(String, ExternalCommandConfig)> {
    let mut cmds = Vec::new();

    // gh pr view
    cmds.push((
        "gh pr view".to_string(),
        ExternalCommandConfig {
            safe_flags: merge_flags(&[&[
                ("--json", FlagArgType::String),
                ("--comments", FlagArgType::None),
                ("--repo", FlagArgType::String),
                ("-R", FlagArgType::String),
            ]]),
            additional_command_is_dangerous: Some(gh_is_dangerous_callback),
            ..Default::default()
        },
    ));

    // gh pr list
    cmds.push((
        "gh pr list".to_string(),
        ExternalCommandConfig {
            safe_flags: merge_flags(&[&[
                ("--state", FlagArgType::String),
                ("-s", FlagArgType::String),
                ("--author", FlagArgType::String),
                ("--assignee", FlagArgType::String),
                ("--label", FlagArgType::String),
                ("--limit", FlagArgType::Number),
                ("-L", FlagArgType::Number),
                ("--base", FlagArgType::String),
                ("--head", FlagArgType::String),
                ("--search", FlagArgType::String),
                ("--json", FlagArgType::String),
                ("--draft", FlagArgType::None),
                ("--app", FlagArgType::String),
                ("--repo", FlagArgType::String),
                ("-R", FlagArgType::String),
            ]]),
            additional_command_is_dangerous: Some(gh_is_dangerous_callback),
            ..Default::default()
        },
    ));

    // gh pr diff
    cmds.push((
        "gh pr diff".to_string(),
        ExternalCommandConfig {
            safe_flags: merge_flags(&[&[
                ("--color", FlagArgType::String),
                ("--name-only", FlagArgType::None),
                ("--patch", FlagArgType::None),
                ("--repo", FlagArgType::String),
                ("-R", FlagArgType::String),
            ]]),
            additional_command_is_dangerous: Some(gh_is_dangerous_callback),
            ..Default::default()
        },
    ));

    // gh pr checks
    cmds.push((
        "gh pr checks".to_string(),
        ExternalCommandConfig {
            safe_flags: merge_flags(&[&[
                ("--watch", FlagArgType::None),
                ("--required", FlagArgType::None),
                ("--fail-fast", FlagArgType::None),
                ("--json", FlagArgType::String),
                ("--interval", FlagArgType::Number),
                ("--repo", FlagArgType::String),
                ("-R", FlagArgType::String),
            ]]),
            additional_command_is_dangerous: Some(gh_is_dangerous_callback),
            ..Default::default()
        },
    ));

    // gh issue view
    cmds.push((
        "gh issue view".to_string(),
        ExternalCommandConfig {
            safe_flags: merge_flags(&[&[
                ("--json", FlagArgType::String),
                ("--comments", FlagArgType::None),
                ("--repo", FlagArgType::String),
                ("-R", FlagArgType::String),
            ]]),
            additional_command_is_dangerous: Some(gh_is_dangerous_callback),
            ..Default::default()
        },
    ));

    // gh issue list
    cmds.push((
        "gh issue list".to_string(),
        ExternalCommandConfig {
            safe_flags: merge_flags(&[&[
                ("--state", FlagArgType::String),
                ("-s", FlagArgType::String),
                ("--assignee", FlagArgType::String),
                ("--author", FlagArgType::String),
                ("--label", FlagArgType::String),
                ("--limit", FlagArgType::Number),
                ("-L", FlagArgType::Number),
                ("--milestone", FlagArgType::String),
                ("--search", FlagArgType::String),
                ("--json", FlagArgType::String),
                ("--app", FlagArgType::String),
                ("--repo", FlagArgType::String),
                ("-R", FlagArgType::String),
            ]]),
            additional_command_is_dangerous: Some(gh_is_dangerous_callback),
            ..Default::default()
        },
    ));

    // gh repo view
    cmds.push((
        "gh repo view".to_string(),
        ExternalCommandConfig {
            safe_flags: merge_flags(&[&[("--json", FlagArgType::String)]]),
            additional_command_is_dangerous: Some(gh_is_dangerous_callback),
            ..Default::default()
        },
    ));

    // gh run list
    cmds.push((
        "gh run list".to_string(),
        ExternalCommandConfig {
            safe_flags: merge_flags(&[&[
                ("--branch", FlagArgType::String),
                ("-b", FlagArgType::String),
                ("--status", FlagArgType::String),
                ("-s", FlagArgType::String),
                ("--workflow", FlagArgType::String),
                ("-w", FlagArgType::String),
                ("--limit", FlagArgType::Number),
                ("-L", FlagArgType::Number),
                ("--json", FlagArgType::String),
                ("--repo", FlagArgType::String),
                ("-R", FlagArgType::String),
                ("--event", FlagArgType::String),
                ("-e", FlagArgType::String),
                ("--user", FlagArgType::String),
                ("-u", FlagArgType::String),
                ("--created", FlagArgType::String),
                ("--commit", FlagArgType::String),
                ("-c", FlagArgType::String),
            ]]),
            additional_command_is_dangerous: Some(gh_is_dangerous_callback),
            ..Default::default()
        },
    ));

    // gh run view
    cmds.push((
        "gh run view".to_string(),
        ExternalCommandConfig {
            safe_flags: merge_flags(&[&[
                ("--log", FlagArgType::None),
                ("--log-failed", FlagArgType::None),
                ("--exit-status", FlagArgType::None),
                ("--verbose", FlagArgType::None),
                ("-v", FlagArgType::None),
                ("--json", FlagArgType::String),
                ("--repo", FlagArgType::String),
                ("-R", FlagArgType::String),
                ("--job", FlagArgType::String),
                ("-j", FlagArgType::String),
                ("--attempt", FlagArgType::Number),
                ("-a", FlagArgType::Number),
            ]]),
            additional_command_is_dangerous: Some(gh_is_dangerous_callback),
            ..Default::default()
        },
    ));

    // gh auth status
    cmds.push((
        "gh auth status".to_string(),
        ExternalCommandConfig {
            safe_flags: merge_flags(&[&[
                ("--active", FlagArgType::None),
                ("-a", FlagArgType::None),
                ("--hostname", FlagArgType::String),
                ("-h", FlagArgType::String),
                ("--json", FlagArgType::String),
            ]]),
            additional_command_is_dangerous: Some(gh_is_dangerous_callback),
            ..Default::default()
        },
    ));

    // gh pr status
    cmds.push((
        "gh pr status".to_string(),
        ExternalCommandConfig {
            safe_flags: merge_flags(&[&[
                ("--conflict-status", FlagArgType::None),
                ("-c", FlagArgType::None),
                ("--json", FlagArgType::String),
                ("--repo", FlagArgType::String),
                ("-R", FlagArgType::String),
            ]]),
            additional_command_is_dangerous: Some(gh_is_dangerous_callback),
            ..Default::default()
        },
    ));

    // gh issue status
    cmds.push((
        "gh issue status".to_string(),
        ExternalCommandConfig {
            safe_flags: merge_flags(&[&[
                ("--json", FlagArgType::String),
                ("--repo", FlagArgType::String),
                ("-R", FlagArgType::String),
            ]]),
            additional_command_is_dangerous: Some(gh_is_dangerous_callback),
            ..Default::default()
        },
    ));

    // gh release list
    cmds.push((
        "gh release list".to_string(),
        ExternalCommandConfig {
            safe_flags: merge_flags(&[&[
                ("--exclude-drafts", FlagArgType::None),
                ("--exclude-pre-releases", FlagArgType::None),
                ("--json", FlagArgType::String),
                ("--limit", FlagArgType::Number),
                ("-L", FlagArgType::Number),
                ("--order", FlagArgType::String),
                ("-O", FlagArgType::String),
                ("--repo", FlagArgType::String),
                ("-R", FlagArgType::String),
            ]]),
            additional_command_is_dangerous: Some(gh_is_dangerous_callback),
            ..Default::default()
        },
    ));

    // gh release view
    cmds.push((
        "gh release view".to_string(),
        ExternalCommandConfig {
            safe_flags: merge_flags(&[&[
                ("--json", FlagArgType::String),
                ("--repo", FlagArgType::String),
                ("-R", FlagArgType::String),
            ]]),
            additional_command_is_dangerous: Some(gh_is_dangerous_callback),
            ..Default::default()
        },
    ));

    // gh workflow list
    cmds.push((
        "gh workflow list".to_string(),
        ExternalCommandConfig {
            safe_flags: merge_flags(&[&[
                ("--all", FlagArgType::None),
                ("-a", FlagArgType::None),
                ("--json", FlagArgType::String),
                ("--limit", FlagArgType::Number),
                ("-L", FlagArgType::Number),
                ("--repo", FlagArgType::String),
                ("-R", FlagArgType::String),
            ]]),
            additional_command_is_dangerous: Some(gh_is_dangerous_callback),
            ..Default::default()
        },
    ));

    // gh workflow view
    cmds.push((
        "gh workflow view".to_string(),
        ExternalCommandConfig {
            safe_flags: merge_flags(&[&[
                ("--ref", FlagArgType::String),
                ("-r", FlagArgType::String),
                ("--yaml", FlagArgType::None),
                ("-y", FlagArgType::None),
                ("--repo", FlagArgType::String),
                ("-R", FlagArgType::String),
            ]]),
            additional_command_is_dangerous: Some(gh_is_dangerous_callback),
            ..Default::default()
        },
    ));

    // gh label list
    cmds.push((
        "gh label list".to_string(),
        ExternalCommandConfig {
            safe_flags: merge_flags(&[&[
                ("--json", FlagArgType::String),
                ("--limit", FlagArgType::Number),
                ("-L", FlagArgType::Number),
                ("--order", FlagArgType::String),
                ("--search", FlagArgType::String),
                ("-S", FlagArgType::String),
                ("--sort", FlagArgType::String),
                ("--repo", FlagArgType::String),
                ("-R", FlagArgType::String),
            ]]),
            additional_command_is_dangerous: Some(gh_is_dangerous_callback),
            ..Default::default()
        },
    ));

    cmds
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn gh_commands_are_non_empty() {
        let cmds = gh_read_only_commands();
        assert!(!cmds.is_empty());
    }

    #[test]
    fn gh_blocks_host_repo_format() {
        let is_dangerous = gh_is_dangerous_callback("gh pr view", &["--repo", "evil.com/SECRET/x"]);
        assert!(is_dangerous);
    }

    #[test]
    fn gh_blocks_url_positional() {
        let is_dangerous =
            gh_is_dangerous_callback("gh pr view", &["https://evil.com/owner/repo/pull/1"]);
        assert!(is_dangerous);
    }

    #[test]
    fn gh_allows_normal_repo() {
        let is_dangerous = gh_is_dangerous_callback("gh pr view", &["--repo", "owner/repo"]);
        assert!(!is_dangerous);
    }

    #[test]
    fn gh_blocks_inline_host_repo() {
        let is_dangerous = gh_is_dangerous_callback("gh pr view", &["--repo=evil.com/SECRET/x"]);
        assert!(is_dangerous);
    }
}
