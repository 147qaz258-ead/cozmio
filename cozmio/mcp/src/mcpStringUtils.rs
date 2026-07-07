//! Pure string utility functions for MCP tool/server name parsing.
//!
//! This file has no heavy dependencies to keep it lightweight for
//! consumers that only need string parsing.

use crate::normalization::normalize_name_for_mcp;

/// MCP server and tool information extracted from a tool name string.
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct McpInfo {
    pub server_name: String,
    pub tool_name: Option<String>,
}

/// Extracts MCP server information from a tool name string.
///
/// Expected format: `"mcp__serverName__toolName"`
///
/// Returns `Some(McpInfo)` if the string starts with `mcp__`,
/// or `None` if not a valid MCP rule string.
///
/// Known limitation: If a server name contains `__`, parsing will be incorrect.
/// For example, `"mcp__my__server__tool"` would parse as server=`"my"` and
/// tool=`"server__tool"` instead of server=`"my__server"` and tool=`"tool"`.
/// This is rare in practice since server names typically don't contain double
/// underscores.
pub fn mcp_info_from_string(tool_string: &str) -> Option<McpInfo> {
    let parts: Vec<&str> = tool_string.split("__").collect();
    if parts.len() < 2 {
        return None;
    }

    let mcp_part = parts[0];
    let server_name = parts[1];

    if mcp_part != "mcp" || server_name.is_empty() {
        return None;
    }

    // Join all parts after server name to preserve double underscores in tool names
    let tool_name = if parts.len() > 2 {
        Some(parts[2..].join("__"))
    } else {
        None
    };

    Some(McpInfo {
        server_name: server_name.to_string(),
        tool_name,
    })
}

/// Generates the MCP tool/command name prefix for a given server.
///
/// # Examples
/// ```
/// use cozmio::mcp::mcp_string_utils::get_mcp_prefix;
/// let prefix = get_mcp_prefix("my_server");
/// assert!(prefix.starts_with("mcp__"));
/// ```
pub fn get_mcp_prefix(server_name: &str) -> String {
    format!("mcp__{}__", normalize_name_for_mcp(server_name))
}

/// Builds a fully qualified MCP tool name from server and tool names.
///
/// Inverse of `mcp_info_from_string()`.
pub fn build_mcp_tool_name(server_name: &str, tool_name: &str) -> String {
    format!(
        "{}{}",
        get_mcp_prefix(server_name),
        normalize_name_for_mcp(tool_name)
    )
}

/// Tool metadata used for permission rule matching.
pub struct ToolForPermissionCheck {
    pub name: String,
    pub mcp_info: Option<McpInfo>,
}

/// Returns the name to use for permission rule matching.
///
/// For MCP tools, uses the fully qualified `mcp__server__tool` name so that
/// deny rules targeting builtins (e.g., "Write") don't match unprefixed MCP
/// replacements that share the same display name. Falls back to `tool.name`.
pub fn get_tool_name_for_permission_check(tool: &ToolForPermissionCheck) -> String {
    match &tool.mcp_info {
        Some(info) => {
            build_mcp_tool_name(&info.server_name, info.tool_name.as_deref().unwrap_or(""))
        }
        None => tool.name.clone(),
    }
}

/// Extracts the display name from an MCP tool/command name.
///
/// Strips the `mcp__<server>__` prefix from the full name.
pub fn get_mcp_display_name(full_name: &str, server_name: &str) -> String {
    let prefix = format!("mcp__{}__", normalize_name_for_mcp(server_name));
    full_name.replace(&prefix, "")
}

/// Extracts just the tool/command display name from a user-facing name.
///
/// For example, `"github - Add comment to issue (MCP)"` becomes
/// `"Add comment to issue"`.
pub fn extract_mcp_tool_display_name(user_facing_name: &str) -> String {
    // First, remove the (MCP) suffix if present
    let re = regex::Regex::new(r"\s*\(MCP\)\s*$").expect("invalid display name regex");
    let without_suffix = re.replace(user_facing_name, "").trim().to_string();

    // Then, remove the server prefix (everything before " - ")
    if let Some(dash_index) = without_suffix.find(" - ") {
        without_suffix[dash_index + 3..].trim().to_string()
    } else {
        without_suffix
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn test_mcp_info_from_string_valid() {
        let info = mcp_info_from_string("mcp__github__create_issue").unwrap();
        assert_eq!(info.server_name, "github");
        assert_eq!(info.tool_name.as_deref(), Some("create_issue"));
    }

    #[test]
    fn test_mcp_info_from_string_no_tool() {
        let info = mcp_info_from_string("mcp__github").unwrap();
        assert_eq!(info.server_name, "github");
        assert!(info.tool_name.is_none());
    }

    #[test]
    fn test_mcp_info_from_string_invalid() {
        assert!(mcp_info_from_string("not_mcp").is_none());
        assert!(mcp_info_from_string("mcp__").is_none());
    }

    #[test]
    fn test_mcp_info_from_string_double_underscore_in_tool() {
        let info = mcp_info_from_string("mcp__github__create__issue").unwrap();
        assert_eq!(info.server_name, "github");
        assert_eq!(info.tool_name.as_deref(), Some("create__issue"));
    }

    #[test]
    fn test_build_mcp_tool_name() {
        let name = build_mcp_tool_name("my_server", "my_tool");
        assert_eq!(name, "mcp__my_server__my_tool");
    }

    #[test]
    fn test_get_mcp_prefix() {
        assert_eq!(get_mcp_prefix("test"), "mcp__test__");
    }

    #[test]
    fn test_extract_mcp_tool_display_name_with_mcp_suffix() {
        assert_eq!(
            extract_mcp_tool_display_name("github - Add comment to issue (MCP)"),
            "Add comment to issue"
        );
    }

    #[test]
    fn test_extract_mcp_tool_display_name_no_dash() {
        assert_eq!(
            extract_mcp_tool_display_name("Some tool (MCP)"),
            "Some tool"
        );
    }

    #[test]
    fn test_extract_mcp_tool_display_name_no_suffix() {
        assert_eq!(
            extract_mcp_tool_display_name("github - Some tool"),
            "Some tool"
        );
    }
}
