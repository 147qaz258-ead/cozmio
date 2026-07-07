//! MCP server name normalization.
//!
//! Pure utility — no dependencies to avoid circular imports.

/// Claude.ai server names are prefixed with this string.
const CLAUDEAI_SERVER_PREFIX: &str = "claude.ai ";

/// Normalize a server name so it is compatible with the API pattern
/// `^[a-zA-Z0-9_-]{1,64}$`. Replaces any invalid characters (including dots
/// and spaces) with underscores.
///
/// For claude.ai servers (names starting with `"claude.ai "`), also collapses
/// consecutive underscores and strips leading/trailing underscores to prevent
/// interference with the `__` delimiter used in MCP tool names.
pub fn normalize_name_for_mcp(name: &str) -> String {
    let mut normalized: String = name
        .chars()
        .map(|c| {
            if c.is_ascii_alphanumeric() || c == '_' || c == '-' {
                c
            } else {
                '_'
            }
        })
        .collect();

    if name.starts_with(CLAUDEAI_SERVER_PREFIX) {
        // Collapse consecutive underscores, then trim leading/trailing.
        let mut prev_underscore = false;
        normalized = normalized
            .chars()
            .filter(|&c| {
                if c == '_' {
                    if prev_underscore {
                        false
                    } else {
                        prev_underscore = true;
                        true
                    }
                } else {
                    prev_underscore = false;
                    true
                }
            })
            .collect();
        normalized = normalized.trim_matches('_').to_string();
    }

    normalized
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn simple_name_unchanged() {
        assert_eq!(normalize_name_for_mcp("my_server"), "my_server");
    }

    #[test]
    fn replaces_dots_and_spaces() {
        assert_eq!(normalize_name_for_mcp("my.server name"), "my_server_name");
    }

    #[test]
    fn claudeai_prefix_collapses_underscores() {
        assert_eq!(
            normalize_name_for_mcp("claude.ai My Server"),
            "claude_ai_My_Server"
        );
    }

    #[test]
    fn empty_string() {
        assert_eq!(normalize_name_for_mcp(""), "");
    }
}
