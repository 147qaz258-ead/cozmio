//! Shared permission rule matching utilities for shell tools.
//!
//! Extracts common logic for:
//! - Parsing permission rules (exact, prefix, wildcard)
//! - Matching commands against rules
//! - Generating permission suggestions

use once_cell::sync::Lazy;
use regex::Regex;

use super::permission_update_types::{
    PermissionBehavior, PermissionRuleValue, PermissionUpdate, PermissionUpdateDestination,
};

// ---------------------------------------------------------------------------
// Null-byte sentinel placeholders for wildcard pattern escaping
// ---------------------------------------------------------------------------

/// Placeholder for an escaped `*` in a pattern.
const ESCAPED_STAR_PLACEHOLDER: &str = "\x00ESCAPED_STAR\x00";
/// Placeholder for an escaped `\` in a pattern.
const ESCAPED_BACKSLASH_PLACEHOLDER: &str = "\x00ESCAPED_BACKSLASH\x00";

// Pre-compiled regexes for placeholder replacement.
static ESCAPED_STAR_RE: Lazy<Regex> =
    Lazy::new(|| Regex::new(ESCAPED_STAR_PLACEHOLDER).expect("valid placeholder regex"));
static ESCAPED_BACKSLASH_RE: Lazy<Regex> =
    Lazy::new(|| Regex::new(ESCAPED_BACKSLASH_PLACEHOLDER).expect("valid placeholder regex"));
/// Regex that escapes all regex-special characters except `*`.
static REGEX_SPECIAL_RE: Lazy<Regex> =
    Lazy::new(|| Regex::new(r#"[.+?^${}()|[\]\\'\"]"#).expect("valid special-char regex"));
/// Regex that counts unescaped `*` in a processed pattern.
static UNESCAPED_STAR_COUNT_RE: Lazy<Regex> =
    Lazy::new(|| Regex::new(r"\*").expect("valid star-count regex"));

// ---------------------------------------------------------------------------
// ShellPermissionRule
// ---------------------------------------------------------------------------

/// Parsed permission rule discriminated union.
#[derive(Debug, Clone, PartialEq, Eq)]
pub enum ShellPermissionRule {
    /// Exact command match.
    Exact { command: String },
    /// Prefix match (legacy `:*` syntax, e.g. `"npm:*"` -> prefix `"npm"`).
    Prefix { prefix: String },
    /// Wildcard pattern match (new `*` syntax).
    Wildcard { pattern: String },
}

// ---------------------------------------------------------------------------
// Prefix extraction
// ---------------------------------------------------------------------------

/// Extract prefix from legacy `:*` syntax (e.g. `"npm:*"` -> `"npm"`).
///
/// Returns `None` if the rule does not use the legacy prefix syntax.
pub fn permission_rule_extract_prefix(permission_rule: &str) -> Option<&str> {
    if permission_rule.ends_with(":*") {
        let prefix = &permission_rule[..permission_rule.len() - 2];
        if !prefix.is_empty() {
            return Some(prefix);
        }
    }
    None
}

// ---------------------------------------------------------------------------
// Wildcard detection
// ---------------------------------------------------------------------------

/// Check if a pattern contains unescaped wildcards (not legacy `:*` syntax).
///
/// Returns `true` if the pattern contains `*` that are not escaped with a backslash
/// or part of `:*` at the end.
pub fn has_wildcards(pattern: &str) -> bool {
    // If it ends with :*, it is legacy prefix syntax, not wildcard.
    if pattern.ends_with(":*") {
        return false;
    }

    let bytes = pattern.as_bytes();
    let mut i = 0usize;
    while i < bytes.len() {
        if bytes[i] == b'*' {
            // Count backslashes before this asterisk.
            let mut backslash_count = 0usize;
            let mut j = i;
            loop {
                if j == 0 {
                    break;
                }
                j -= 1;
                if bytes[j] == b'\\' {
                    backslash_count += 1;
                } else {
                    break;
                }
            }
            // If even number of backslashes (including 0), the asterisk is unescaped.
            if backslash_count % 2 == 0 {
                return true;
            }
        }
        i += 1;
    }
    false
}

// ---------------------------------------------------------------------------
// Wildcard matching
// ---------------------------------------------------------------------------

/// Match a command against a wildcard pattern.
///
/// Wildcards (`*`) match any sequence of characters.
/// Use a backslash before `*` to match a literal asterisk.
/// Use `\\` to match a literal backslash.
///
/// When a pattern ends with ` *` (space + unescaped wildcard) AND the
/// trailing wildcard is the ONLY unescaped wildcard, the trailing
/// space-and-args portion is made optional so `"git *"` matches both
/// `"git add"` and bare `"git"`. This aligns wildcard matching with
/// prefix rule semantics (`git:*`). Multi-wildcard patterns like
/// `"* run *"` are excluded.
pub fn match_wildcard_pattern(pattern: &str, command: &str, case_insensitive: bool) -> bool {
    let trimmed = pattern.trim();

    // Process the pattern to handle escape sequences: \* and \\
    let mut processed = String::with_capacity(trimmed.len() * 2);
    let mut i = 0usize;
    let bytes = trimmed.as_bytes();
    while i < bytes.len() {
        let ch = bytes[i];
        if ch == b'\\' && i + 1 < bytes.len() {
            let next = bytes[i + 1];
            if next == b'*' {
                processed.push_str(ESCAPED_STAR_PLACEHOLDER);
                i += 2;
                continue;
            } else if next == b'\\' {
                processed.push_str(ESCAPED_BACKSLASH_PLACEHOLDER);
                i += 2;
                continue;
            }
        }
        processed.push(ch as char);
        i += 1;
    }

    // Escape regex special characters except *.
    let escaped = REGEX_SPECIAL_RE.replace_all(&processed, r"\$0");

    // Convert unescaped * to .* for wildcard matching.
    let with_wildcards = escaped.replace('*', ".*");

    // Convert placeholders back to escaped regex literals.
    let mut regex_pattern = ESCAPED_STAR_RE
        .replace_all(&with_wildcards, r"\*")
        .to_string();
    regex_pattern = ESCAPED_BACKSLASH_RE
        .replace_all(&regex_pattern, r"\\")
        .to_string();

    // When a pattern ends with ' *' (space + unescaped wildcard) AND the
    // trailing wildcard is the ONLY unescaped wildcard, make the trailing
    // space-and-args optional so "git *" matches both "git add" and bare "git".
    let unescaped_star_count = UNESCAPED_STAR_COUNT_RE.find_iter(&processed).count();
    if regex_pattern.ends_with(" .*") && unescaped_star_count == 1 {
        let len = regex_pattern.len();
        regex_pattern = format!("{}( .*)?", &regex_pattern[..len - 3]);
    }

    // Build regex. The `s` flag (dotAll) makes `.` match newlines so wildcards
    // match commands containing embedded newlines.
    let flags = if case_insensitive { "(?si)" } else { "(?s)" };
    let full_pattern = format!("{}^{}$", flags, regex_pattern);

    match Regex::new(&full_pattern) {
        Ok(re) => re.is_match(command),
        Err(_) => false,
    }
}

// ---------------------------------------------------------------------------
// Rule parsing
// ---------------------------------------------------------------------------

/// Parse a permission rule string into a structured rule object.
pub fn parse_permission_rule(permission_rule: &str) -> ShellPermissionRule {
    // Check for legacy :* prefix syntax first (backwards compatibility).
    if let Some(prefix) = permission_rule_extract_prefix(permission_rule) {
        return ShellPermissionRule::Prefix {
            prefix: prefix.to_string(),
        };
    }

    // Check for new wildcard syntax (contains * but not :* at end).
    if has_wildcards(permission_rule) {
        return ShellPermissionRule::Wildcard {
            pattern: permission_rule.to_string(),
        };
    }

    // Otherwise, it is an exact match.
    ShellPermissionRule::Exact {
        command: permission_rule.to_string(),
    }
}

// ---------------------------------------------------------------------------
// Permission update suggestions
// ---------------------------------------------------------------------------

/// Generate a permission update suggestion for an exact command match.
pub fn suggestion_for_exact_command(tool_name: &str, command: &str) -> Vec<PermissionUpdate> {
    vec![PermissionUpdate::AddRules {
        rules: vec![PermissionRuleValue {
            tool_name: tool_name.to_string(),
            rule_content: Some(command.to_string()),
        }],
        behavior: PermissionBehavior::Allow,
        destination: PermissionUpdateDestination::LocalSettings,
    }]
}

/// Generate a permission update suggestion for a prefix match.
pub fn suggestion_for_prefix(tool_name: &str, prefix: &str) -> Vec<PermissionUpdate> {
    vec![PermissionUpdate::AddRules {
        rules: vec![PermissionRuleValue {
            tool_name: tool_name.to_string(),
            rule_content: Some(format!("{}:*", prefix)),
        }],
        behavior: PermissionBehavior::Allow,
        destination: PermissionUpdateDestination::LocalSettings,
    }]
}

// ---------------------------------------------------------------------------
// ShellRuleMatching facade (re-exported by mod.rs)
// ---------------------------------------------------------------------------

/// Facade struct re-exported as `ShellRuleMatching` from the permissions module.
///
/// Groups the static helper functions into a namespace matching the original
/// TypeScript module shape so that `pub use shell_rule_matching::ShellRuleMatching`
/// in `mod.rs` compiles.
pub struct ShellRuleMatching;

impl ShellRuleMatching {
    pub fn permission_rule_extract_prefix(rule: &str) -> Option<&str> {
        permission_rule_extract_prefix(rule)
    }

    pub fn has_wildcards(pattern: &str) -> bool {
        has_wildcards(pattern)
    }

    pub fn match_wildcard_pattern(pattern: &str, command: &str, case_insensitive: bool) -> bool {
        match_wildcard_pattern(pattern, command, case_insensitive)
    }

    pub fn parse_permission_rule(rule: &str) -> ShellPermissionRule {
        parse_permission_rule(rule)
    }

    pub fn suggestion_for_exact_command(tool_name: &str, command: &str) -> Vec<PermissionUpdate> {
        suggestion_for_exact_command(tool_name, command)
    }

    pub fn suggestion_for_prefix(tool_name: &str, prefix: &str) -> Vec<PermissionUpdate> {
        suggestion_for_prefix(tool_name, prefix)
    }
}
