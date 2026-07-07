//! Pattern matching logic for filesystem permissions.

use std::collections::{HashMap, HashSet};

use super::{expand_path, windows_path_to_posix_path};
use crate::permission_types::{
    PermissionBehavior, PermissionRule, PermissionRuleSource, PermissionRuleValue,
    ToolPermissionContext,
};

// ---------------------------------------------------------------------------
// Path helpers
// ---------------------------------------------------------------------------

pub fn relative_path(from: &str, to: &str) -> String {
    let from_posix = to_posix_path(from);
    let to_posix = to_posix_path(to);
    let fp: Vec<&str> = from_posix.split('/').filter(|s| !s.is_empty()).collect();
    let tp: Vec<&str> = to_posix.split('/').filter(|s| !s.is_empty()).collect();
    let mut prefix_count = 0;
    for (a, b) in fp.iter().zip(tp.iter()) {
        if a != b {
            break;
        }
        prefix_count += 1;
    }
    let common = prefix_count;
    let mut r = String::new();
    for _ in common..fp.len() {
        if !r.is_empty() {
            r.push('/');
        }
        r.push_str("..");
    }
    for p in &tp[common..] {
        if !r.is_empty() {
            r.push('/');
        }
        r.push_str(p);
    }
    r
}

pub fn to_posix_path(path: &str) -> String {
    #[cfg(target_os = "windows")]
    {
        windows_path_to_posix_path(path)
    }
    #[cfg(not(target_os = "windows"))]
    {
        path.replace('\\', "/")
    }
}

pub fn prepend_dir_sep(path: &str) -> String {
    format!("/{}", path.trim_start_matches('/'))
}

pub fn root_path_for_source(source: &PermissionRuleSource) -> String {
    match source {
        PermissionRuleSource::CliArg
        | PermissionRuleSource::Command
        | PermissionRuleSource::Session => std::env::current_dir()
            .map(|c| c.to_string_lossy().to_string())
            .unwrap_or_else(|_| ".".into()),
        _ => dirs::config_dir()
            .map(|d| d.to_string_lossy().to_string())
            .unwrap_or_else(|| ".".into()),
    }
}

// ---------------------------------------------------------------------------
// Pattern normalization
// ---------------------------------------------------------------------------

pub fn normalize_pattern_to_path(
    pattern_root: &str,
    pattern: &str,
    root_path: &str,
) -> Option<String> {
    let full = if pattern_root == "/" && pattern.starts_with('/') {
        pattern.to_string()
    } else if pattern_root == "/" {
        format!("/{}", pattern)
    } else if pattern.starts_with('/') {
        format!("{}{}", pattern_root, pattern)
    } else {
        format!("{}/{}", pattern_root, pattern)
    };

    if pattern_root == root_path {
        Some(prepend_dir_sep(pattern))
    } else if full.starts_with(&format!("{}/", root_path)) {
        Some(prepend_dir_sep(
            full[root_path.len()..].trim_start_matches('/'),
        ))
    } else {
        let rel = relative_path(root_path, pattern_root);
        if rel.is_empty() || rel.starts_with("../") || rel == ".." {
            None
        } else {
            let p = if pattern.is_empty() {
                rel
            } else {
                format!("{}/{}", rel, pattern)
            };
            Some(prepend_dir_sep(&p))
        }
    }
}

pub fn normalize_patterns_to_path(
    by_root: &HashMap<Option<String>, Vec<String>>,
    root: &str,
) -> Vec<String> {
    let mut res: HashSet<String> = HashSet::new();
    if let Some(nulls) = by_root.get(&None) {
        for p in nulls {
            res.insert(p.clone());
        }
    }
    for (pr, pats) in by_root {
        if let Some(pr) = pr {
            for p in pats {
                if let Some(n) = normalize_pattern_to_path(pr, p, root) {
                    res.insert(n);
                }
            }
        }
    }
    res.into_iter().collect()
}

// ---------------------------------------------------------------------------
// Pattern-with-root resolution
// ---------------------------------------------------------------------------

pub struct PatternWithRoot {
    pub relative_pattern: String,
    pub root: Option<String>,
}

pub fn pattern_with_root(pattern: &str, source: &PermissionRuleSource) -> PatternWithRoot {
    if pattern.starts_with("//") {
        let rest = &pattern[1..];
        #[cfg(target_os = "windows")]
        {
            if rest.len() >= 3 {
                let b = rest.as_bytes();
                if b[0] == b'/' && b[1].is_ascii_alphabetic() && b[2] == b'/' {
                    return PatternWithRoot {
                        relative_pattern: rest[3..].to_string(),
                        root: Some(format!("{}:\\", b[1].to_ascii_uppercase() as char)),
                    };
                }
            }
        }
        return PatternWithRoot {
            relative_pattern: rest.to_string(),
            root: Some("/".into()),
        };
    }
    if pattern.starts_with("~/") {
        if let Some(h) = dirs::home_dir() {
            return PatternWithRoot {
                relative_pattern: pattern[1..].to_string(),
                root: Some(h.to_string_lossy().to_string()),
            };
        }
        return PatternWithRoot {
            relative_pattern: pattern[2..].to_string(),
            root: None,
        };
    }
    if pattern.starts_with('/') {
        return PatternWithRoot {
            relative_pattern: pattern.to_string(),
            root: Some(root_path_for_source(source)),
        };
    }
    let np = if pattern.starts_with("./") {
        pattern[2..].to_string()
    } else {
        pattern.to_string()
    };
    PatternWithRoot {
        relative_pattern: np,
        root: None,
    }
}

// ---------------------------------------------------------------------------
// Rule collection by root
// ---------------------------------------------------------------------------

pub fn get_patterns_by_root(
    ctx: &ToolPermissionContext,
    tool_type: &str,
    behavior: &str,
) -> HashMap<Option<String>, HashMap<String, PermissionRule>> {
    let tool_name = match tool_type {
        "edit" => "FileEdit",
        "read" => "Read",
        _ => "Unknown",
    };
    let rules = get_rules_for_tool(ctx, tool_name, behavior);
    let mut result: HashMap<Option<String>, HashMap<String, PermissionRule>> = HashMap::new();
    for (pat, rule) in rules {
        let resolved = pattern_with_root(&pat, &rule.source);
        result
            .entry(resolved.root)
            .or_insert_with(HashMap::new)
            .insert(resolved.relative_pattern, rule);
    }
    result
}

fn get_rules_for_tool(
    ctx: &ToolPermissionContext,
    tool_name: &str,
    behavior: &str,
) -> HashMap<String, PermissionRule> {
    let mut result = HashMap::new();
    let rule_strs = match behavior {
        "allow" => &ctx.always_allow_rules,
        "deny" => &ctx.always_deny_rules,
        "ask" => &ctx.always_ask_rules,
        _ => return result,
    };
    for (_src, rules) in rule_strs {
        for rs in rules {
            if let Some(parsed) = parse_rule(rs) {
                if parsed.0 == tool_name {
                    if let Some(content) = parsed.1 {
                        result.insert(
                            content.clone(),
                            PermissionRule {
                                rule_value: PermissionRuleValue {
                                    tool_name: parsed.0,
                                    rule_content: Some(content),
                                },
                                source: PermissionRuleSource::Session,
                                rule_behavior: match behavior {
                                    "allow" => PermissionBehavior::Allow,
                                    "deny" => PermissionBehavior::Deny,
                                    "ask" => PermissionBehavior::Ask,
                                    _ => PermissionBehavior::Allow,
                                },
                            },
                        );
                    }
                }
            }
        }
    }
    result
}

fn parse_rule(s: &str) -> Option<(String, Option<String>)> {
    if let Some(open) = s.find('(') {
        if s.ends_with(')') {
            return Some((
                s[..open].to_string(),
                Some(s[open + 1..s.len() - 1].to_string()),
            ));
        }
    }
    Some((s.to_string(), None))
}

// ---------------------------------------------------------------------------
// File read ignore patterns
// ---------------------------------------------------------------------------

pub fn get_file_read_ignore_patterns(
    ctx: &ToolPermissionContext,
) -> HashMap<Option<String>, Vec<String>> {
    let by_root = get_patterns_by_root(ctx, "read", "deny");
    by_root
        .into_iter()
        .map(|(k, v)| (k, v.keys().cloned().collect()))
        .collect()
}

// ---------------------------------------------------------------------------
// Matching rule for input
// ---------------------------------------------------------------------------

pub fn matching_rule_for_input(
    path: &str,
    ctx: &ToolPermissionContext,
    tool_type: &str,
    behavior: &str,
) -> Option<PermissionRule> {
    let mut fap = expand_path(path);
    #[cfg(target_os = "windows")]
    {
        if fap.contains('\\') {
            fap = windows_path_to_posix_path(&fap);
        }
    }
    #[cfg(not(target_os = "windows"))]
    {
        fap = fap.replace('\\', "/");
    }
    let by_root = get_patterns_by_root(ctx, tool_type, behavior);
    for (root, pmap) in &by_root {
        let adjusted: Vec<String> = pmap
            .keys()
            .map(|p| {
                if p.ends_with("/**") {
                    p[..p.len() - 3].to_string()
                } else {
                    p.clone()
                }
            })
            .collect();
        let cwd = std::env::current_dir()
            .map(|c| c.to_string_lossy().to_string())
            .unwrap_or_else(|_| ".".into());
        let base = root.as_deref().unwrap_or(&cwd);
        let rel = relative_path(base, &fap);
        if rel.starts_with("../") || rel.is_empty() {
            continue;
        }
        for (orig, adj) in pmap.keys().zip(adjusted.iter()) {
            if gitignore_match(adj, &rel) {
                let wc = format!("{}/**", orig);
                if pmap.contains_key(&wc) {
                    return pmap.get(&wc).cloned();
                }
                return pmap.get(orig).cloned();
            }
        }
    }
    None
}

// ---------------------------------------------------------------------------
// Simple gitignore-style matcher
// ---------------------------------------------------------------------------

fn gitignore_match(pattern: &str, path: &str) -> bool {
    if pattern.starts_with('!') {
        return !gitignore_match(&pattern[1..], path);
    }
    let pattern = pattern.trim_start_matches('/');
    if pattern.contains("**") {
        return match_doublestar(pattern, path);
    }
    if pattern.contains('*') {
        return match_star(pattern, path);
    }
    let pl = pattern.to_lowercase();
    let pathl = path.to_lowercase();
    pathl == pl || pathl.ends_with(&format!("/{}", pl)) || pathl.starts_with(&format!("{}/", pl))
}

fn match_doublestar(pattern: &str, path: &str) -> bool {
    let parts: Vec<&str> = pattern.split("**").collect();
    let prefix = parts[0].trim_end_matches('/');
    let suffix = parts.last().unwrap().trim_start_matches('/');
    let pathl = path.to_lowercase();
    let pl = prefix.to_lowercase();
    let sl = suffix.to_lowercase();
    if prefix.is_empty() && suffix.is_empty() {
        return true;
    }
    if prefix.is_empty() {
        return pathl.ends_with(&sl) || pathl.contains(&format!("/{}", sl));
    }
    if suffix.is_empty() {
        return pathl.starts_with(&pl) || pathl.contains(&format!("/{}", pl));
    }
    (pathl.starts_with(&pl) || pathl.contains(&format!("/{}", pl)))
        && (pathl.ends_with(&sl) || pathl.contains(&format!("/{}", sl)))
}

fn match_star(pattern: &str, path: &str) -> bool {
    let pl = pattern.to_lowercase();
    let pathl = path.to_lowercase();
    let pp: Vec<&str> = pathl.split('/').collect();
    for i in 0..pp.len() {
        if glob_match(&pl, &pp[i..].join("/")) {
            return true;
        }
    }
    glob_match(&pl, &pathl)
}

fn glob_match(pattern: &str, text: &str) -> bool {
    let (mut pi, mut ti) = (0, 0);
    let (mut spi, mut sti) = (usize::MAX, 0);
    let pb = pattern.as_bytes();
    let tb = text.as_bytes();
    while ti < text.len() {
        if pi < pattern.len() {
            if pb[pi] == b'*' {
                spi = pi;
                sti = ti;
                pi += 1;
                continue;
            }
            if pb[pi] == tb[ti] || pb[pi] == b'?' {
                pi += 1;
                ti += 1;
                continue;
            }
        }
        if spi != usize::MAX {
            pi = spi + 1;
            sti += 1;
            ti = sti;
            continue;
        }
        return false;
    }
    while pi < pattern.len() && pb[pi] == b'*' {
        pi += 1;
    }
    pi == pattern.len()
}
