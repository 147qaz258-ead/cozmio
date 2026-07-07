//! MCP client: connection lifecycle, tool discovery, and tool invocation.
//!
//! Manages connections to MCP servers via stdio/SSE/HTTP/WebSocket transports.
//! Discovers available tools and resources, and invokes them on behalf of the agent.

use std::collections::HashMap;
use std::path::PathBuf;
use std::sync::Arc;
use std::time::Duration;

use serde::{Deserialize, Serialize};
use tokio::sync::RwLock;

use super::config::McpConfig;
use super::types::{McpServerConfig, SerializedTool, ServerResource, Transport};

// ---------------------------------------------------------------------------
// Client state
// ---------------------------------------------------------------------------

/// Status of an MCP server connection.
#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize)]
#[serde(rename_all = "snake_case")]
pub enum McpConnectionStatus {
    Connected,
    Failed,
    NeedsAuth,
    Pending,
    Disabled,
}

/// Information about a connected MCP server.
#[derive(Debug, Clone)]
pub struct McpServerConnection {
    pub name: String,
    pub config: McpServerConfig,
    pub status: McpConnectionStatus,
    pub tools: Vec<SerializedTool>,
    pub resources: Vec<ServerResource>,
    pub error_message: Option<String>,
}

/// The MCP client that manages all server connections.
pub struct McpClient {
    /// Server name → connection state
    connections: Arc<RwLock<HashMap<String, McpServerConnection>>>,
    /// Configuration
    config: McpConfig,
    /// Data directory for auth tokens etc.
    data_dir: PathBuf,
}

// ---------------------------------------------------------------------------
// McpClient implementation
// ---------------------------------------------------------------------------

impl McpClient {
    /// Create a new MCP client with the given configuration.
    pub fn new(config: McpConfig, data_dir: PathBuf) -> Self {
        Self {
            connections: Arc::new(RwLock::new(HashMap::new())),
            config,
            data_dir,
        }
    }

    /// Connect to all configured MCP servers.
    pub async fn connect_all(&self) -> Result<(), McpClientError> {
        for (name, scoped) in &self.config.servers {
            if let Err(e) = self.connect_server(name, &scoped.config).await {
                tracing::warn!("MCP server '{}' connection failed: {}", name, e);
                let mut conns = self.connections.write().await;
                conns.insert(
                    name.clone(),
                    McpServerConnection {
                        name: name.clone(),
                        config: scoped.config.clone(),
                        status: McpConnectionStatus::Failed,
                        tools: vec![],
                        resources: vec![],
                        error_message: Some(e.to_string()),
                    },
                );
            }
        }
        Ok(())
    }

    /// Connect to a single MCP server.
    pub async fn connect_server(
        &self,
        name: &str,
        config: &McpServerConfig,
    ) -> Result<(), McpClientError> {
        // TODO: implement transport-specific connection
        // - Stdio: spawn child process
        // - SSE: connect to SSE endpoint
        // - HTTP: connect to streamable HTTP endpoint
        // - WebSocket: connect to WS endpoint
        // - SDK: in-process connection
        // After connecting, list tools and resources

        let connection = McpServerConnection {
            name: name.to_string(),
            config: config.clone(),
            status: McpConnectionStatus::Connected,
            tools: vec![],     // TODO: fetch via list_tools
            resources: vec![], // TODO: fetch via list_resources
            error_message: None,
        };

        let mut conns = self.connections.write().await;
        conns.insert(name.to_string(), connection);
        Ok(())
    }

    /// Disconnect from a specific MCP server.
    pub async fn disconnect_server(&self, name: &str) -> Result<(), McpClientError> {
        let mut conns = self.connections.write().await;
        conns.remove(name);
        Ok(())
    }

    /// Disconnect from all MCP servers.
    pub async fn disconnect_all(&self) {
        let mut conns = self.connections.write().await;
        conns.clear();
    }

    /// List all tools from all connected MCP servers.
    pub async fn list_all_tools(&self) -> Vec<SerializedTool> {
        let conns = self.connections.read().await;
        conns
            .values()
            .filter(|c| c.status == McpConnectionStatus::Connected)
            .flat_map(|c| c.tools.clone())
            .collect()
    }

    /// Call a tool on an MCP server.
    pub async fn call_tool(
        &self,
        server_name: &str,
        tool_name: &str,
        arguments: &serde_json::Value,
    ) -> Result<serde_json::Value, McpClientError> {
        let conns = self.connections.read().await;
        let conn = conns
            .get(server_name)
            .ok_or_else(|| McpClientError::ServerNotFound(server_name.to_string()))?;

        if conn.status != McpConnectionStatus::Connected {
            return Err(McpClientError::NotConnected(server_name.to_string()));
        }

        // TODO: implement actual tool call via transport
        Err(McpClientError::NotImplemented("call_tool".to_string()))
    }

    /// Get connection status for a specific server.
    pub async fn get_status(&self, name: &str) -> Option<McpConnectionStatus> {
        let conns = self.connections.read().await;
        conns.get(name).map(|c| c.status.clone())
    }

    /// Get all server statuses.
    pub async fn get_all_statuses(&self) -> HashMap<String, McpConnectionStatus> {
        let conns = self.connections.read().await;
        conns
            .iter()
            .map(|(k, v)| (k.clone(), v.status.clone()))
            .collect()
    }
}

// ---------------------------------------------------------------------------
// Error type
// ---------------------------------------------------------------------------

#[derive(Debug, thiserror::Error)]
pub enum McpClientError {
    #[error("Server not found: {0}")]
    ServerNotFound(String),
    #[error("Not connected: {0}")]
    NotConnected(String),
    #[error("Connection failed: {0}")]
    ConnectionFailed(String),
    #[error("Tool call failed: {0}")]
    ToolCallFailed(String),
    #[error("Auth required: {0}")]
    AuthRequired(String),
    #[error("Timeout: {0}")]
    Timeout(String),
    #[error("Not implemented: {0}")]
    NotImplemented(String),
    #[error("Transport error: {0}")]
    Transport(String),
}
