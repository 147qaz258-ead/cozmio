//! Parse permission rules from string format.
//!
//! Handles the format `"ToolName"` or `"ToolName(content)"` with escaped
//! parentheses in the content portion. Also provides legacy tool name
//! normalization (e.g., `Task` -> `Agent`).

// Re-export the canonical PermissionRuleValue from permission_rule instead of
// re-defining it here.
pub use super::permission_rule::PermissionRuleValue;

// ---------------------------------------------------------------------------
// Legacy tool name aliases
// ---------------------------------------------------------------------------

/// Maps legacy tool names to their current canonical names.
/// When a tool is renamed, add old -> new here so permission rules,
/// hooks, and persisted wire names resolve to the canonical name.
const LEGACY_TOOL_NAME_ALIASES: &[(&str, &str)] = &[
    ("Task", "Agent"),
    ("KillShell", "TaskStop"),
    ("AgentOutputTool", "TaskOutput"),
    ("BashOutputTool", "TaskOutput"),
    ("Brief", "BriefTool"),
];

/// Normalize a legacy tool name to its canonical form.
pub fn normalize_legacy_tool_name(name: &str) -> String {
    for &(legacy, canonical) in LEGACY_TOOL_NAME_ALIASES {
        if name == legacy {
            return canonical.to_string();
        }
    }
    name.to_string()
}

/// Get all legacy names that map to a given canonical name.
pub fn get_legacy_tool_names(canonical_name: &str) -> Vec<&'static str> {
    let mut result = Vec::new();
    for &(legacy, canonical) in LEGACY_TOOL_NAME_ALIASES {
        if canonical == canonical_name {
            result.push(legacy);
        }
    }
    result
}

// ---------------------------------------------------------------------------
// Escaping / unescaping
// ---------------------------------------------------------------------------

/// Escapes special characters in rule content for safe storage in permission
/// rules. Permission rules use the format `Tool(content)`, so parentheses
/// in content must be escaped.
///
/// Escaping order matters:
/// 1. Escape existing backslashes first (`\` -> `\\`)
/// 2. Then escape parentheses (`(` -> `\(`, `)` -> `\)`)
pub fn escape_rule_content(content: &str) -> String {
    content
        .replace('\\', "\\\\")
        .replace('(', "\\(")
        .replace(')', "\\)")
}

/// Unescapes special characters in rule content after parsing from permission
/// rules. This reverses the escaping done by `escape_rule_content`.
///
/// Unescaping order matters (reverse of escaping):
/// 1. Unescape parentheses first (`\(` -> `(`, `\)` -> `)`)
/// 2. Then unescape backslashes (`\\` -> `\`)
pub fn unescape_rule_content(content: &str) -> String {
    content
        .replace("\\(", "(")
        .replace("\\)", ")")
        .replace("\\\\", "\\")
}

// ---------------------------------------------------------------------------
// Parsing
// ---------------------------------------------------------------------------

/// Parses a permission rule string into its components.
/// Handles escaped parentheses in the content portion.
///
/// Format: `"ToolName"` or `"ToolName(content)"`
/// Content may contain escaped parentheses: `\(` and `\)`
pub fn permission_rule_value_from_string(rule_string: &str) -> PermissionRuleValue {
    // Find the first unescaped opening parenthesis
    let open_paren_index = find_first_unescaped_char(rule_string, '(');
    if open_paren_index.is_none() {
        // No parenthesis found - this is just a tool name
        return PermissionRuleValue {
            tool_name: normalize_legacy_tool_name(rule_string),
            rule_content: None,
        };
    }
    let open_idx = open_paren_index.unwrap();

    // Find the last unescaped closing parenthesis
    let close_paren_index = find_last_unescaped_char(rule_string, ')');
    if close_paren_index.is_none() {
        return PermissionRuleValue {
            tool_name: normalize_legacy_tool_name(rule_string),
            rule_content: None,
        };
    }
    let close_idx = close_paren_index.unwrap();

    if close_idx <= open_idx {
        // No matching closing paren or malformed - treat as tool name
        return PermissionRuleValue {
            tool_name: normalize_legacy_tool_name(rule_string),
            rule_content: None,
        };
    }

    // Ensure the closing paren is at the end
    if close_idx != rule_string.len() - 1 {
        // Content after closing paren - treat as tool name
        return PermissionRuleValue {
            tool_name: normalize_legacy_tool_name(rule_string),
            rule_content: None,
        };
    }

    let tool_name = &rule_string[..open_idx];
    let raw_content = &rule_string[open_idx + 1..close_idx];

    // Missing toolName (e.g., "(foo)") is malformed - treat whole string as tool name
    if tool_name.is_empty() {
        return PermissionRuleValue {
            tool_name: normalize_legacy_tool_name(rule_string),
            rule_content: None,
        };
    }

    // Empty content (e.g., "Bash()") or standalone wildcard (e.g., "Bash(*)")
    // should be treated as just the tool name (tool-wide rule)
    if raw_content.is_empty() || raw_content == "*" {
        return PermissionRuleValue {
            tool_name: normalize_legacy_tool_name(tool_name),
            rule_content: None,
        };
    }

    // Unescape the content
    let rule_content = unescape_rule_content(raw_content);
    PermissionRuleValue {
        tool_name: normalize_legacy_tool_name(tool_name),
        rule_content: Some(rule_content),
    }
}

/// Converts a permission rule value to its string representation.
/// Escapes parentheses in the content to prevent parsing issues.
pub fn permission_rule_value_to_string(rule_value: &PermissionRuleValue) -> String {
    match &rule_value.rule_content {
        None => rule_value.tool_name.clone(),
        Some(content) => {
            let escaped = escape_rule_content(content);
            format!("{}({})", rule_value.tool_name, escaped)
        }
    }
}

// ---------------------------------------------------------------------------
// Internal helpers: unescaped-char search
// ---------------------------------------------------------------------------

/// Find the index of the first unescaped occurrence of a character.
/// A character is escaped if preceded by an odd number of backslashes.
fn find_first_unescaped_char(s: &str, target: char) -> Option<usize> {
    let chars: Vec<char> = s.chars().collect();
    for i in 0..chars.len() {
        if chars[i] == target {
            // Count preceding backslashes
            let mut backslash_count = 0usize;
            let mut j = i;
            loop {
                if j == 0 {
                    break;
                }
                j -= 1;
                if chars[j] == '\\' {
                    backslash_count += 1;
                } else {
                    break;
                }
            }
            // If even number of backslashes, the char is unescaped
            if backslash_count % 2 == 0 {
                return Some(i);
            }
        }
    }
    None
}

/// Find the index of the last unescaped occurrence of a character.
/// A character is escaped if preceded by an odd number of backslashes.
fn find_last_unescaped_char(s: &str, target: char) -> Option<usize> {
    let chars: Vec<char> = s.chars().collect();
    for i in (0..chars.len()).rev() {
        if chars[i] == target {
            // Count preceding backslashes
            let mut backslash_count = 0usize;
            let mut j = i;
            loop {
                if j == 0 {
                    break;
                }
                j -= 1;
                if chars[j] == '\\' {
                    backslash_count += 1;
                } else {
                    break;
                }
            }
            // If even number of backslashes, the char is unescaped
            if backslash_count % 2 == 0 {
                return Some(i);
            }
        }
    }
    None
}

// ---------------------------------------------------------------------------
// Tests
// ---------------------------------------------------------------------------

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn test_escape_unescape_roundtrip() {
        let cases = vec![
            "simple",
            "with()parens",
            "with\\backslash",
            "complex\\(\\)\\",
            "psycopg2.connect()",
            r#"echo "test\nvalue""#,
        ];
        for case in cases {
            assert_eq!(unescape_rule_content(&escape_rule_content(case)), case);
        }
    }

    #[test]
    fn test_parse_tool_name_only() {
        let v = permission_rule_value_from_string("Bash");
        assert_eq!(v.tool_name, "Bash");
        assert!(v.rule_content.is_none());
    }

    #[test]
    fn test_parse_tool_name_with_content() {
        let v = permission_rule_value_from_string("Bash(npm install)");
        assert_eq!(v.tool_name, "Bash");
        assert_eq!(v.rule_content.as_deref(), Some("npm install"));
    }

    #[test]
    fn test_parse_escaped_parens() {
        let v = permission_rule_value_from_string(r#"Bash(python -c "print\(1\)")"#);
        assert_eq!(v.tool_name, "Bash");
        assert_eq!(v.rule_content.as_deref(), Some(r#"python -c "print(1)""#));
    }

    #[test]
    fn test_parse_empty_content() {
        let v = permission_rule_value_from_string("Bash()");
        assert_eq!(v.tool_name, "Bash");
        assert!(v.rule_content.is_none());
    }

    #[test]
    fn test_parse_wildcard_content() {
        let v = permission_rule_value_from_string("Bash(*)");
        assert_eq!(v.tool_name, "Bash");
        assert!(v.rule_content.is_none());
    }

    #[test]
    fn test_parse_malformed_no_close() {
        let v = permission_rule_value_from_string("Bash(foo");
        assert_eq!(v.tool_name, "Bash(foo");
        assert!(v.rule_content.is_none());
    }

    #[test]
    fn test_parse_malformed_empty_tool() {
        let v = permission_rule_value_from_string("(foo)");
        assert_eq!(v.tool_name, "(foo)");
        assert!(v.rule_content.is_none());
    }

    #[test]
    fn test_parse_malformed_trailing_content() {
        let v = permission_rule_value_from_string("Bash(foo)bar");
        assert_eq!(v.tool_name, "Bash(foo)bar");
        assert!(v.rule_content.is_none());
    }

    #[test]
    fn test_legacy_tool_name_normalization() {
        assert_eq!(normalize_legacy_tool_name("Task"), "Agent");
        assert_eq!(normalize_legacy_tool_name("KillShell"), "TaskStop");
        assert_eq!(normalize_legacy_tool_name("AgentOutputTool"), "TaskOutput");
        assert_eq!(normalize_legacy_tool_name("BashOutputTool"), "TaskOutput");
        assert_eq!(normalize_legacy_tool_name("Bash"), "Bash");
    }

    #[test]
    fn test_get_legacy_tool_names() {
        let names = get_legacy_tool_names("TaskOutput");
        assert!(names.contains(&"AgentOutputTool"));
        assert!(names.contains(&"BashOutputTool"));
    }

    #[test]
    fn test_to_string_roundtrip() {
        let cases = vec![
            PermissionRuleValue {
                tool_name: "Bash".into(),
                rule_content: None,
            },
            PermissionRuleValue {
                tool_name: "Bash".into(),
                rule_content: Some("npm install".into()),
            },
            PermissionRuleValue {
                tool_name: "Bash".into(),
                rule_content: Some(r#"python -c "print(1)""#.into()),
            },
        ];
        for case in cases {
            let s = permission_rule_value_to_string(&case);
            let parsed = permission_rule_value_from_string(&s);
            assert_eq!(parsed, case);
        }
    }
}
