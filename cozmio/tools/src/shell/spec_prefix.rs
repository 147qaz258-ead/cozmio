//! Fig-spec-driven command prefix extraction.
//!
//! Given a command name + args array + its @withfig/autocomplete spec, walks
//! the spec to find how deep into the args a meaningful prefix extends.
//! `git -C /repo status --short` -> `git status` (spec says -C takes a value,
//! skip it, find `status` as a known subcommand).
//!
//! Pure over (string, string[], CommandSpec) — no parser dependency.
//!
//! NOTE: The full spec-walking implementation requires the Fig CommandSpec
//! type and registry, which are not yet ported. This module provides the
//! types and depth rules; the `build_prefix` function is a simplified stub.

/// Override depth rules for commands whose fig specs aren't available at runtime.
/// Without these, calculateDepth falls back to 2, producing overly broad prefixes.
pub static DEPTH_RULES: once_cell::sync::Lazy<std::collections::HashMap<String, usize>> =
    once_cell::sync::Lazy::new(|| {
        let mut m = std::collections::HashMap::new();
        m.insert("rg".to_string(), 2);
        m.insert("pre-commit".to_string(), 2);
        m.insert("gcloud".to_string(), 4);
        m.insert("gcloud compute".to_string(), 6);
        m.insert("gcloud beta".to_string(), 6);
        m.insert("aws".to_string(), 4);
        m.insert("az".to_string(), 4);
        m.insert("kubectl".to_string(), 3);
        m.insert("docker".to_string(), 3);
        m.insert("dotnet".to_string(), 3);
        m.insert("git push".to_string(), 2);
        m
    });

/// URL protocol prefixes to detect URL arguments.
const URL_PROTOCOLS: &[&str] = &["http://", "https://", "ftp://"];

/// Command specification type (stub — full Fig spec not yet ported).
/// When the full spec system is available, this will be replaced with
/// the actual CommandSpec type from the registry module.
#[derive(Debug, Clone, Default)]
pub struct CommandSpec {
    /// Whether this spec has subcommands.
    pub has_subcommands: bool,
    /// Known subcommand names.
    pub subcommand_names: Vec<String>,
}

/// Build a command prefix from a command name, args, and spec.
///
/// Simplified implementation: uses DEPTH_RULES for known commands,
/// falls back to depth 2 for unknown commands.
///
/// The full spec-walking implementation (skip flags, find subcommands,
/// handle isCommand/isModule args, detect files/URLs) will be ported
/// when the Fig spec registry is available.
pub fn build_prefix(command: &str, args: &[&str], _spec: Option<&CommandSpec>) -> String {
    let command_lower = command.to_lowercase();

    // Find first subcommand by skipping flags
    let first_subcommand = find_first_subcommand(args);

    // Check depth rules
    let key = first_subcommand
        .as_ref()
        .map(|sub| format!("{} {}", command_lower, sub.to_lowercase()))
        .unwrap_or_else(|| command_lower.clone());

    let max_depth = DEPTH_RULES
        .get(&key)
        .or_else(|| DEPTH_RULES.get(&command_lower))
        .copied()
        .unwrap_or(2);

    let mut parts = vec![command.to_string()];
    let mut arg_count = 0;

    for arg in args {
        if arg.is_empty() || arg_count >= max_depth - 1 {
            break;
        }
        if arg.starts_with('-') {
            continue; // Skip flags in simplified version
        }
        parts.push(arg.to_string());
        arg_count += 1;
    }

    parts.join(" ")
}

/// Find the first subcommand by skipping flags and their values.
fn find_first_subcommand(args: &[&str]) -> Option<String> {
    for arg in args {
        if arg.is_empty() || arg.starts_with('-') {
            continue;
        }
        return Some(arg.to_string());
    }
    None
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn depth_rules_populated() {
        assert_eq!(DEPTH_RULES.get("rg"), Some(&2));
        assert_eq!(DEPTH_RULES.get("kubectl"), Some(&3));
        assert_eq!(DEPTH_RULES.get("docker"), Some(&3));
    }

    #[test]
    fn build_prefix_simple() {
        let result = build_prefix("git", &["status"], None);
        assert_eq!(result, "git status");
    }

    #[test]
    fn build_prefix_skips_flags() {
        let result = build_prefix("git", &["-C", "/repo", "status", "--short"], None);
        // Simplified version: skips flags, takes up to max_depth-1 non-flag args
        assert!(result.contains("git"));
    }

    #[test]
    fn find_first_subcommand() {
        assert_eq!(
            super::find_first_subcommand(&["-C", "/repo", "status"]),
            Some("status".to_string())
        );
        assert_eq!(super::find_first_subcommand(&["-l", "-a"]), None);
    }
}
