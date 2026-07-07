//! MCP type definitions: server configs, connection states, tool/resource types.

use serde::{Deserialize, Serialize};
use std::collections::HashMap;

// ---------------------------------------------------------------------------
// Config scope
// ---------------------------------------------------------------------------

#[derive(Debug, Clone, PartialEq, Eq, Hash, Serialize, Deserialize)]
#[serde(rename_all = "lowercase")]
pub enum ConfigScope {
    Local,
    User,
    Project,
    Dynamic,
    Enterprise,
    Claudeai,
    Managed,
}

// ---------------------------------------------------------------------------
// Transport types
// ---------------------------------------------------------------------------

#[derive(Debug, Clone, PartialEq, Eq, Hash, Serialize, Deserialize)]
#[serde(rename_all = "kebab-case")]
pub enum Transport {
    Stdio,
    Sse,
    #[serde(rename = "sse-ide")]
    SseIde,
    Http,
    Ws,
    #[serde(rename = "ws-ide")]
    WsIde,
    Sdk,
    #[serde(rename = "claudeai-proxy")]
    ClaudeaiProxy,
}

// ---------------------------------------------------------------------------
// OAuth / XAA config
// ---------------------------------------------------------------------------

#[derive(Debug, Clone, Serialize, Deserialize)]
pub struct McpOAuthConfig {
    #[serde(skip_serializing_if = "Option::is_none")]
    pub client_id: Option<String>,
    #[serde(skip_serializing_if = "Option::is_none")]
    pub callback_port: Option<u16>,
    #[serde(skip_serializing_if = "Option::is_none")]
    pub auth_server_metadata_url: Option<String>,
    #[serde(skip_serializing_if = "Option::is_none")]
    pub xaa: Option<bool>,
}

// ---------------------------------------------------------------------------
// Server config variants (discriminated union via `type` tag)
// ---------------------------------------------------------------------------

#[derive(Debug, Clone, Serialize, Deserialize)]
#[serde(tag = "type", rename_all = "kebab-case")]
pub enum McpServerConfig {
    #[serde(rename = "stdio")]
    Stdio(McpStdioServerConfig),
    Sse(McpSseServerConfig),
    #[serde(rename = "sse-ide")]
    SseIde(McpSseIdeServerConfig),
    #[serde(rename = "ws-ide")]
    WsIde(McpWsIdeServerConfig),
    Http(McpHttpServerConfig),
    Ws(McpWsServerConfig),
    Sdk(McpSdkServerConfig),
    #[serde(rename = "claudeai-proxy")]
    ClaudeaiProxy(McpClaudeaiProxyServerConfig),
}

/// Internal helper so callers can match on the transport kind without
/// destructuring the full config variant.
impl McpServerConfig {
    pub fn transport(&self) -> Transport {
        match self {
            Self::Stdio(_) => Transport::Stdio,
            Self::Sse(_) => Transport::Sse,
            Self::SseIde(_) => Transport::SseIde,
            Self::WsIde(_) => Transport::WsIde,
            Self::Http(_) => Transport::Http,
            Self::Ws(_) => Transport::Ws,
            Self::Sdk(_) => Transport::Sdk,
            Self::ClaudeaiProxy(_) => Transport::ClaudeaiProxy,
        }
    }

    pub fn url(&self) -> Option<&str> {
        match self {
            Self::Sse(c) => Some(&c.url),
            Self::SseIde(c) => Some(&c.url),
            Self::WsIde(c) => Some(&c.url),
            Self::Http(c) => Some(&c.url),
            Self::Ws(c) => Some(&c.url),
            Self::ClaudeaiProxy(c) => Some(&c.url),
            Self::Stdio(_) | Self::Sdk(_) => None,
        }
    }

    pub fn command(&self) -> Option<&str> {
        match self {
            Self::Stdio(c) => Some(&c.command),
            _ => None,
        }
    }
}

#[derive(Debug, Clone, Serialize, Deserialize)]
pub struct McpStdioServerConfig {
    pub command: String,
    #[serde(default)]
    pub args: Vec<String>,
    #[serde(skip_serializing_if = "Option::is_none")]
    pub env: Option<HashMap<String, String>>,
}

#[derive(Debug, Clone, Serialize, Deserialize)]
pub struct McpSseServerConfig {
    pub url: String,
    #[serde(skip_serializing_if = "Option::is_none")]
    pub headers: Option<HashMap<String, String>>,
    #[serde(skip_serializing_if = "Option::is_none")]
    pub headers_helper: Option<String>,
    #[serde(skip_serializing_if = "Option::is_none")]
    pub oauth: Option<McpOAuthConfig>,
}

#[derive(Debug, Clone, Serialize, Deserialize)]
pub struct McpSseIdeServerConfig {
    pub url: String,
    pub ide_name: String,
    #[serde(skip_serializing_if = "Option::is_none")]
    pub ide_running_in_windows: Option<bool>,
}

#[derive(Debug, Clone, Serialize, Deserialize)]
pub struct McpWsIdeServerConfig {
    pub url: String,
    pub ide_name: String,
    #[serde(skip_serializing_if = "Option::is_none")]
    pub auth_token: Option<String>,
    #[serde(skip_serializing_if = "Option::is_none")]
    pub ide_running_in_windows: Option<bool>,
}

#[derive(Debug, Clone, Serialize, Deserialize)]
pub struct McpHttpServerConfig {
    pub url: String,
    #[serde(skip_serializing_if = "Option::is_none")]
    pub headers: Option<HashMap<String, String>>,
    #[serde(skip_serializing_if = "Option::is_none")]
    pub headers_helper: Option<String>,
    #[serde(skip_serializing_if = "Option::is_none")]
    pub oauth: Option<McpOAuthConfig>,
}

#[derive(Debug, Clone, Serialize, Deserialize)]
pub struct McpWsServerConfig {
    pub url: String,
    #[serde(skip_serializing_if = "Option::is_none")]
    pub headers: Option<HashMap<String, String>>,
    #[serde(skip_serializing_if = "Option::is_none")]
    pub headers_helper: Option<String>,
}

#[derive(Debug, Clone, Serialize, Deserialize)]
pub struct McpSdkServerConfig {
    pub name: String,
}

#[derive(Debug, Clone, Serialize, Deserialize)]
pub struct McpClaudeaiProxyServerConfig {
    pub url: String,
    pub id: String,
}

// ---------------------------------------------------------------------------
// Scoped config (server config + scope metadata)
// ---------------------------------------------------------------------------

#[derive(Debug, Clone, Serialize, Deserialize)]
pub struct ScopedMcpServerConfig {
    #[serde(flatten)]
    pub config: McpServerConfig,
    pub scope: ConfigScope,
    #[serde(skip_serializing_if = "Option::is_none")]
    pub plugin_source: Option<String>,
}

// ---------------------------------------------------------------------------
// .mcp.json envelope
// ---------------------------------------------------------------------------

#[derive(Debug, Clone, Serialize, Deserialize)]
pub struct McpJsonConfig {
    pub mcp_servers: HashMap<String, McpServerConfig>,
}

// ---------------------------------------------------------------------------
// Server connection states
// ---------------------------------------------------------------------------

/// Capabilities reported by the server after a successful handshake.
#[derive(Debug, Clone, Default, Serialize, Deserialize)]
pub struct ServerCapabilities {
    #[serde(skip_serializing_if = "Option::is_none")]
    pub tools: Option<serde_json::Value>,
    #[serde(skip_serializing_if = "Option::is_none")]
    pub prompts: Option<serde_json::Value>,
    #[serde(skip_serializing_if = "Option::is_none")]
    pub resources: Option<ResourcesCapability>,
}

#[derive(Debug, Clone, Serialize, Deserialize)]
pub struct ResourcesCapability {
    #[serde(skip_serializing_if = "Option::is_none")]
    pub subscribe: Option<bool>,
}

#[derive(Debug, Clone, Serialize, Deserialize)]
pub struct ServerInfo {
    pub name: String,
    pub version: String,
}

/// A fully connected MCP server with a live client handle.
pub struct ConnectedMcpServer {
    pub name: String,
    pub capabilities: ServerCapabilities,
    pub server_info: Option<ServerInfo>,
    pub instructions: Option<String>,
    pub config: ScopedMcpServerConfig,
}

/// Connection failed during handshake.
pub struct FailedMcpServer {
    pub name: String,
    pub config: ScopedMcpServerConfig,
    pub error: Option<String>,
}

/// Server requires authentication before connecting.
pub struct NeedsAuthMcpServer {
    pub name: String,
    pub config: ScopedMcpServerConfig,
}

/// Connection is pending / reconnecting.
pub struct PendingMcpServer {
    pub name: String,
    pub config: ScopedMcpServerConfig,
    pub reconnect_attempt: Option<u32>,
    pub max_reconnect_attempts: Option<u32>,
}

/// Server has been explicitly disabled by the user.
pub struct DisabledMcpServer {
    pub name: String,
    pub config: ScopedMcpServerConfig,
}

/// Union over the possible connection states for an MCP server.
pub enum McpServerConnection {
    Connected(ConnectedMcpServer),
    Failed(FailedMcpServer),
    NeedsAuth(NeedsAuthMcpServer),
    Pending(PendingMcpServer),
    Disabled(DisabledMcpServer),
}

impl McpServerConnection {
    pub fn name(&self) -> &str {
        match self {
            Self::Connected(c) => &c.name,
            Self::Failed(c) => &c.name,
            Self::NeedsAuth(c) => &c.name,
            Self::Pending(c) => &c.name,
            Self::Disabled(c) => &c.name,
        }
    }

    pub fn config(&self) -> &ScopedMcpServerConfig {
        match self {
            Self::Connected(c) => &c.config,
            Self::Failed(c) => &c.config,
            Self::NeedsAuth(c) => &c.config,
            Self::Pending(c) => &c.config,
            Self::Disabled(c) => &c.config,
        }
    }

    pub fn is_connected(&self) -> bool {
        matches!(self, Self::Connected(_))
    }
}

// ---------------------------------------------------------------------------
// Resource types
// ---------------------------------------------------------------------------

#[derive(Debug, Clone, Serialize, Deserialize)]
pub struct ServerResource {
    pub uri: String,
    #[serde(skip_serializing_if = "Option::is_none")]
    pub name: Option<String>,
    #[serde(skip_serializing_if = "Option::is_none")]
    pub description: Option<String>,
    #[serde(skip_serializing_if = "Option::is_none")]
    pub mime_type: Option<String>,
    /// The MCP server that owns this resource.
    pub server: String,
}

// ---------------------------------------------------------------------------
// Serialized / CLI-state types
// ---------------------------------------------------------------------------

/// JSON Schema for a tool's input, as reported by the MCP server.
#[derive(Debug, Clone, Serialize, Deserialize)]
pub struct InputJsonSchema {
    #[serde(rename = "type")]
    pub schema_type: String, // always "object"
    #[serde(skip_serializing_if = "Option::is_none")]
    pub properties: Option<serde_json::Map<String, serde_json::Value>>,
}

#[derive(Debug, Clone, Serialize, Deserialize)]
pub struct SerializedTool {
    pub name: String,
    #[serde(skip_serializing_if = "Option::is_none")]
    pub description: Option<String>,
    #[serde(skip_serializing_if = "Option::is_none")]
    pub input_json_schema: Option<InputJsonSchema>,
    #[serde(skip_serializing_if = "Option::is_none")]
    pub is_mcp: Option<bool>,
    /// Original (unnormalized) tool name from the MCP server.
    #[serde(skip_serializing_if = "Option::is_none")]
    pub original_tool_name: Option<String>,
}

#[derive(Debug, Clone, Serialize, Deserialize)]
pub struct SerializedClient {
    pub name: String,
    #[serde(rename = "type")]
    pub conn_type: ConnectionType,
    #[serde(skip_serializing_if = "Option::is_none")]
    pub capabilities: Option<ServerCapabilities>,
}

#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize)]
#[serde(rename_all = "kebab-case")]
pub enum ConnectionType {
    Connected,
    Failed,
    NeedsAuth,
    Pending,
    Disabled,
}

#[derive(Debug, Clone, Default, Serialize, Deserialize)]
pub struct McpCliState {
    pub clients: Vec<SerializedClient>,
    pub configs: HashMap<String, ScopedMcpServerConfig>,
    pub tools: Vec<SerializedTool>,
    pub resources: HashMap<String, Vec<ServerResource>>,
    /// Maps normalized tool names to original names.
    #[serde(skip_serializing_if = "Option::is_none")]
    pub normalized_names: Option<HashMap<String, String>>,
}
