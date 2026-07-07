//! Git internal path detection for PowerShell command arguments.
//!
//! Git can be weaponized for sandbox escape via two vectors:
//! 1. Bare-repo attack: if cwd contains HEAD + objects/ + refs/ but no valid
//!    .git/HEAD, Git treats cwd as a bare repository and runs hooks from cwd.
//! 2. Git-internal write + git: a compound command creates HEAD/objects/refs/
//!    hooks/ then runs git -- the git subcommand executes the freshly-created
//!    malicious hooks.

use once_cell::sync::Lazy;
use std::path::Path;

// PowerShell tokenizer dash characters: en-dash, em-dash, horizontal bar
static PS_TOKENIZER_DASH_CHARS: Lazy<std::collections::HashSet<char>> =
    Lazy::new(|| ['\u{2013}', '\u{2014}', '\u{2015}'].into_iter().collect());

const GIT_INTERNAL_PREFIXES: &[&str] = &["head", "objects", "refs", "hooks"];

/// If a normalized path starts with `../<cwd-basename>/`, it re-enters cwd
/// via the parent -- resolve it to the cwd-relative form.
fn resolve_cwd_reentry(normalized: &str, cwd: &Path) -> String {
    if !normalized.starts_with("../") {
        return normalized.to_string();
    }
    let cwd_base = cwd
        .file_name()
        .map(|n| n.to_string_lossy().to_lowercase())
        .unwrap_or_default();
    if cwd_base.is_empty() {
        return normalized.to_string();
    }
    let prefix = format!("../{}/", cwd_base);
    let mut s = normalized;
    while s.starts_with(&prefix) {
        s = &s[prefix.len()..];
    }
    if s == format!("../{}", cwd_base) {
        return ".".to_string();
    }
    s.to_string()
}

/// Normalize PS arg text to canonical path for git-internal matching.
/// Order matters: structural strips first, then NTFS trailing-strip,
/// then posix.normalize, then case-fold.
fn normalize_git_path_arg(arg: &str) -> String {
    let mut s = arg.to_string();

    // Normalize parameter prefixes: dash chars and forward-slash (PS 5.1)
    if !s.is_empty() {
        let first = s.chars().next().unwrap();
        if PS_TOKENIZER_DASH_CHARS.contains(&first) || first == '/' {
            if let Some(c) = s[1..].find(':') {
                s = s[c + 2..].to_string();
            }
        }
    }

    // Strip surrounding quotes
    s = s
        .strip_prefix('\'')
        .or_else(|| s.strip_prefix('"'))
        .unwrap_or(&s)
        .to_string();
    let s = s
        .strip_suffix('\'')
        .or_else(|| s.strip_suffix('"'))
        .unwrap_or(&s);
    let mut s = s.to_string();

    // Remove backtick escapes
    s = s.replace('`', "");

    // PS provider-qualified path: FileSystem::hooks/pre-commit -> hooks/pre-commit
    // Also handles fully-qualified form: Microsoft.PowerShell.Core\FileSystem::path
    if let Some(i) = s.rfind("FileSystem::") {
        s = s[i + "FileSystem::".len()..].to_string();
    }

    // Drive-relative C:foo (no separator after colon) is cwd-relative
    let re = regex::Regex::new(r"^[A-Za-z]:(?![/\\])").unwrap();
    s = re.replace(&s, "").to_string();

    s = s.replace('\\', "/");

    // Win32 per-component trailing strip: spaces then dots
    let components: Vec<String> = s
        .split('/')
        .map(|c| {
            if c.is_empty() {
                return c.to_string();
            }
            let mut comp = c.to_string();
            loop {
                let prev = comp.clone();
                comp = regex::Regex::new(r" +$")
                    .unwrap()
                    .replace(&comp, "")
                    .to_string();
                if comp == "." || comp == ".." {
                    return comp;
                }
                comp = regex::Regex::new(r"\.+$")
                    .unwrap()
                    .replace(&comp, "")
                    .to_string();
                if comp == prev {
                    break;
                }
            }
            if comp.is_empty() {
                ".".to_string()
            } else {
                comp
            }
        })
        .collect();

    let mut result = components.join("/");
    // Simple normalize: collapse //, resolve ./ and ../
    // (posix.normalize equivalent)
    result = simple_posix_normalize(&result);
    if result.starts_with("./") {
        result = result[2..].to_string();
    }
    result.to_lowercase()
}

fn simple_posix_normalize(path: &str) -> String {
    let mut parts: Vec<&str> = Vec::new();
    for comp in path.split('/') {
        match comp {
            "" => {
                if parts.is_empty() {
                    parts.push("");
                }
            }
            "." => {}
            ".." => {
                if !parts.is_empty() && *parts.last().unwrap() != ".." && *parts.last().unwrap() != ""
                {
                    parts.pop();
                } else {
                    parts.push("..");
                }
            }
            other => parts.push(other),
        }
    }
    let result = parts.join("/");
    if result.is_empty() {
        ".".to_string()
    } else {
        result
    }
}

/// Resolve a normalized path that escapes cwd against the actual cwd,
/// then check if it lands back INSIDE cwd. Returns the cwd-relative
/// remainder, or None if it lands outside.
fn resolve_escaping_path_to_cwd_relative(n: &str, cwd: &Path) -> Option<String> {
    let abs = cwd.join(n);
    let abs_lower = abs.to_string_lossy().to_lowercase();
    let cwd_lower = cwd.to_string_lossy().to_lowercase();
    let cwd_with_sep = if cwd_lower.ends_with('/') || cwd_lower.ends_with('\\') {
        cwd_lower.clone()
    } else {
        format!("{}/", cwd_lower)
    };
    if abs_lower == cwd_lower {
        return Some(".".to_string());
    }
    if !abs_lower.starts_with(&cwd_with_sep) {
        return None;
    }
    Some(
        abs.to_string_lossy()[cwd_with_sep.len()..]
            .replace('\\', "/")
            .to_lowercase(),
    )
}

fn matches_git_internal_prefix(n: &str) -> bool {
    if n == "head" || n == ".git" {
        return true;
    }
    if n.starts_with(".git/") {
        return true;
    }
    let re = regex::Regex::new(r"^git~\d+($|/)").unwrap();
    if re.is_match(n) {
        return true;
    }
    for p in GIT_INTERNAL_PREFIXES {
        if *p == "head" {
            continue;
        }
        if n == *p || n.starts_with(&format!("{}/", p)) {
            return true;
        }
    }
    false
}

/// True if arg (raw PS arg text) resolves to a git-internal path in cwd.
/// Covers both bare-repo paths (hooks/, refs/) and standard-repo paths
/// (.git/hooks/, .git/config).
pub fn is_git_internal_path_ps(arg: &str, cwd: &Path) -> bool {
    let n = resolve_cwd_reentry(&normalize_git_path_arg(arg), cwd);
    if matches_git_internal_prefix(&n) {
        return true;
    }
    // SECURITY: leading `../` or absolute paths that couldn't be fully resolved
    if n.starts_with("../") || n.starts_with('/') || regex::Regex::new(r"^[a-z]:").unwrap().is_match(&n) {
        if let Some(rel) = resolve_escaping_path_to_cwd_relative(&n, cwd) {
            if matches_git_internal_prefix(&rel) {
                return true;
            }
        }
    }
    false
}

/// True if arg resolves to a path inside .git/ (standard-repo metadata dir).
/// Unlike is_git_internal_path_ps, does NOT match bare-repo-style root-level
/// `hooks/`, `refs/` etc. -- those are common project directory names.
pub fn is_dot_git_path_ps(arg: &str, cwd: &Path) -> bool {
    let n = resolve_cwd_reentry(&normalize_git_path_arg(arg), cwd);
    if matches_dot_git_prefix(&n) {
        return true;
    }
    if n.starts_with("../") || n.starts_with('/') || regex::Regex::new(r"^[a-z]:").unwrap().is_match(&n) {
        if let Some(rel) = resolve_escaping_path_to_cwd_relative(&n, cwd) {
            if matches_dot_git_prefix(&rel) {
                return true;
            }
        }
    }
    false
}

fn matches_dot_git_prefix(n: &str) -> bool {
    if n == ".git" || n.starts_with(".git/") {
        return true;
    }
    // NTFS 8.3 short names: .git becomes GIT~1
    let re = regex::Regex::new(r"^git~\d+($|/)").unwrap();
    re.is_match(n)
}

#[cfg(test)]
mod tests {
    use super::*;
    use std::path::PathBuf;

    #[test]
    fn test_git_internal_head() {
        let cwd = PathBuf::from("/project");
        assert!(is_git_internal_path_ps("HEAD", &cwd));
        assert!(is_git_internal_path_ps("head", &cwd));
        assert!(is_git_internal_path_ps(".git", &cwd));
        assert!(is_git_internal_path_ps("hooks/pre-commit", &cwd));
        assert!(is_git_internal_path_ps("refs/heads/main", &cwd));
        assert!(is_git_internal_path_ps("objects/pack/abc", &cwd));
    }

    #[test]
    fn test_dot_git_path() {
        let cwd = PathBuf::from("/project");
        assert!(is_dot_git_path_ps(".git", &cwd));
        assert!(is_dot_git_path_ps(".git/config", &cwd));
        assert!(!is_dot_git_path_ps("hooks/pre-commit", &cwd));
        assert!(!is_dot_git_path_ps("HEAD", &cwd));
    }
}
