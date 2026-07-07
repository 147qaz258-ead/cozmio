//! MCP connection state types.
//!
//! Defines the core state types used by the MCP connection manager:
//! connection lifecycle states, server state, and the overall MCP state.

use serde::{Deserialize, Serialize};
use std::collections::HashMap;

use super::channel_permissions::ChannelPermissionCallbacks;

/// Connection state for an MCP server.
#[derive(Serialize, Deserialize)]
#[serde(tag = "type", rename_all = "camelCase")]
pub enum ConnectionState {
    /// Server is connected and ready.
    Connected {
        name: String,
        config: ScopedMcpServerConfig,
        capabilities: Option<ServerCapabilities>,
        #[serde(skip)]
        channel_perm_callbacks: Option<ChannelPermissionCallbacks>,
    },
    /// Server is pending connection.
    Pending {
        name: String,
        config: ScopedMcpServerConfig,
        reconnect_attempt: Option<u32>,
        max_reconnect_attempts: Option<u32>,
    },
    /// Server connection failed.
    Failed {
        name: String,
        config: ScopedMcpServerConfig,
    },
    /// Server requires authentication.
    NeedsAuth {
        name: String,
        config: ScopedMcpServerConfig,
    },
    /// Server is disabled by the user.
    Disabled {
        name: String,
        config: ScopedMcpServerConfig,
    },
}

impl std::fmt::Debug for ConnectionState {
    fn fmt(&self, f: &mut std::fmt::Formatter<'_>) -> std::fmt::Result {
        match self {
            Self::Connected {
                name,
                config,
                capabilities,
                ..
            } => f
                .debug_struct("Connected")
                .field("name", name)
                .field("config", config)
                .field("capabilities", capabilities)
                .finish(),
            Self::Pending {
                name,
                config,
                reconnect_attempt,
                max_reconnect_attempts,
            } => f
                .debug_struct("Pending")
                .field("name", name)
                .field("config", config)
                .field("reconnect_attempt", reconnect_attempt)
                .field("max_reconnect_attempts", max_reconnect_attempts)
                .finish(),
            Self::Failed { name, config } => f
                .debug_struct("Failed")
                .field("name", name)
                .field("config", config)
                .finish(),
            Self::NeedsAuth { name, config } => f
                .debug_struct("NeedsAuth")
                .field("name", name)
                .field("config", config)
                .finish(),
            Self::Disabled { name, config } => f
                .debug_struct("Disabled")
                .field("name", name)
                .field("config", config)
                .finish(),
        }
    }
}

impl Clone for ConnectionState {
    fn clone(&self) -> Self {
        match self {
            Self::Connected {
                name,
                config,
                capabilities,
                ..
            } => Self::Connected {
                name: name.clone(),
                config: config.clone(),
                capabilities: capabilities.clone(),
                channel_perm_callbacks: None,
            },
            Self::Pending {
                name,
                config,
                reconnect_attempt,
                max_reconnect_attempts,
            } => Self::Pending {
                name: name.clone(),
                config: config.clone(),
                reconnect_attempt: *reconnect_attempt,
                max_reconnect_attempts: *max_reconnect_attempts,
            },
            Self::Failed { name, config } => Self::Failed {
                name: name.clone(),
                config: config.clone(),
            },
            Self::NeedsAuth { name, config } => Self::NeedsAuth {
                name: name.clone(),
                config: config.clone(),
            },
            Self::Disabled { name, config } => Self::Disabled {
                name: name.clone(),
                config: config.clone(),
            },
        }
    }
}

impl PartialEq for ConnectionState {
    fn eq(&self, other: &Self) -> bool {
        match (self, other) {
            (
                Self::Connected {
                    name,
                    config,
                    capabilities,
                    ..
                },
                Self::Connected {
                    name: o,
                    config: c,
                    capabilities: cap,
                    ..
                },
            ) => name == o && config == c && capabilities == cap,
            (
                Self::Pending {
                    name,
                    config,
                    reconnect_attempt,
                    max_reconnect_attempts,
                },
                Self::Pending {
                    name: o,
                    config: c,
                    reconnect_attempt: r,
                    max_reconnect_attempts: m,
                },
            ) => name == o && config == c && reconnect_attempt == r && max_reconnect_attempts == m,
            (Self::Failed { name, config }, Self::Failed { name: o, config: c }) => {
                name == o && config == c
            }
            (Self::NeedsAuth { name, config }, Self::NeedsAuth { name: o, config: c }) => {
                name == o && config == c
            }
            (Self::Disabled { name, config }, Self::Disabled { name: o, config: c }) => {
                name == o && config == c
            }
            _ => false,
        }
    }
}

impl ConnectionState {
    /// Returns the server name.
    pub fn name(&self) -> &str {
        match self {
            Self::Connected { name, .. } => name,
            Self::Pending { name, .. } => name,
            Self::Failed { name, .. } => name,
            Self::NeedsAuth { name, .. } => name,
            Self::Disabled { name, .. } => name,
        }
    }

    /// Returns the server config.
    pub fn config(&self) -> &ScopedMcpServerConfig {
        match self {
            Self::Connected { config, .. } => config,
            Self::Pending { config, .. } => config,
            Self::Failed { config, .. } => config,
            Self::NeedsAuth { config, .. } => config,
            Self::Disabled { config, .. } => config,
        }
    }

    /// Returns the connection type as a string.
    pub fn type_str(&self) -> &'static str {
        match self {
            Self::Connected { .. } => "connected",
            Self::Pending { .. } => "pending",
            Self::Failed { .. } => "failed",
            Self::NeedsAuth { .. } => "needs-auth",
            Self::Disabled { .. } => "disabled",
        }
    }
}

/// MCP server capabilities (simplified).
#[derive(Debug, Clone, Default, PartialEq, Serialize, Deserialize)]
pub struct ServerCapabilities {
    pub tools: Option<CapabilityList>,
    pub prompts: Option<CapabilityList>,
    pub resources: Option<CapabilityList>,
    pub experimental: Option<HashMap<String, serde_json::Value>>,
}

/// A capability with optional list-changed support.
#[derive(Debug, Clone, PartialEq, Serialize, Deserialize)]
pub struct CapabilityList {
    pub list_changed: Option<bool>,
}

/// Scope of an MCP server configuration.
#[derive(Debug, Clone, PartialEq, Serialize, Deserialize)]
#[serde(rename_all = "camelCase")]
pub enum ConfigScope {
    Enterprise,
    User,
    Project,
    Local,
    Dynamic,
    ClaudeAi,
}

/// Scoped MCP server configuration.
#[derive(Debug, Clone, PartialEq, Serialize, Deserialize)]
pub struct ScopedMcpServerConfig {
    #[serde(rename = "type")]
    pub config_type: Option<String>,
    pub url: Option<String>,
    pub scope: ConfigScope,
    pub plugin_source: Option<String>,
    #[serde(flatten)]
    pub extra: serde_json::Value,
}

/// A server resource (simplified).
#[derive(Debug, Clone, PartialEq, Serialize, Deserialize)]
pub struct ServerResource {
    pub uri: String,
    pub name: String,
    #[serde(default)]
    pub description: Option<String>,
}

/// A pending state update for an MCP server.
#[derive(Debug)]
pub struct PendingUpdate {
    pub connection: ConnectionState,
    pub tools: Option<Vec<ToolInfo>>,
    pub commands: Option<Vec<CommandInfo>>,
    pub resources: Option<Vec<ServerResource>>,
}

/// Simplified tool info.
#[derive(Debug, Clone, PartialEq, Serialize, Deserialize)]
pub struct ToolInfo {
    pub name: String,
    #[serde(default)]
    pub description: Option<String>,
}

/// Simplified command info.
#[derive(Debug, Clone, PartialEq, Serialize, Deserialize)]
pub struct CommandInfo {
    pub name: String,
    #[serde(default)]
    pub description: Option<String>,
}

/// Plugin error for UI display.
#[derive(Debug, Clone, PartialEq, Serialize, Deserialize)]
pub struct PluginError {
    pub error_type: String,
    pub source: String,
    pub plugin: Option<String>,
}

/// Overall MCP state.
#[derive(Debug, Default)]
pub struct McpState {
    pub clients: Vec<ConnectionState>,
    pub tools: Vec<ToolInfo>,
    pub commands: Vec<CommandInfo>,
    pub resources: HashMap<String, Vec<ServerResource>>,
    pub plugin_reconnect_key: u64,
}

impl McpState {
    /// Finds a client by name.
    pub fn find_client(&self, name: &str) -> Option<&ConnectionState> {
        self.clients.iter().find(|c| c.name() == name)
    }

    /// Finds a mutable client by name.
    pub fn find_client_mut(&mut self, name: &str) -> Option<&mut ConnectionState> {
        self.clients.iter_mut().find(|c| c.name() == name)
    }

    /// Removes tools belonging to a server (identified by MCP prefix).
    pub fn remove_tools_for_prefix(&mut self, prefix: &str) {
        self.tools.retain(|t| !t.name.starts_with(prefix));
    }

    /// Removes resources belonging to a server.
    pub fn remove_resources_for_server(&mut self, server_name: &str) {
        self.resources.remove(server_name);
    }

    /// Applies a pending update to the state.
    pub fn apply_update(&mut self, update: PendingUpdate) {
        let prefix = super::mcp_string_utils::get_mcp_prefix(update.connection.name());
        let conn_name = update.connection.name().to_string();

        // Update or insert the client
        if let Some(idx) = self.clients.iter().position(|c| c.name() == conn_name) {
            self.clients[idx] = update.connection;
        } else {
            self.clients.push(update.connection);
        }

        let is_inactive = matches!(
            self.clients.iter().find(|c| c.name() == conn_name),
            Some(ConnectionState::Disabled { .. } | ConnectionState::Failed { .. })
        );

        // Update tools
        if let Some(tools) = update.tools {
            let tools = if is_inactive { vec![] } else { tools };
            self.remove_tools_for_prefix(&prefix);
            self.tools.extend(tools);
        }

        // Update commands
        if let Some(commands) = update.commands {
            let commands = if is_inactive { vec![] } else { commands };
            self.commands.retain(|c| !c.name.starts_with(&prefix));
            self.commands.extend(commands);
        }

        // Update resources
        if let Some(resources) = update.resources {
            let resources = if is_inactive { vec![] } else { resources };
            let server_name = self
                .clients
                .iter()
                .find(|c| c.name() == conn_name)
                .map(|c| c.name().to_string())
                .unwrap_or_default();
            if resources.is_empty() {
                self.resources.remove(&server_name);
            } else {
                self.resources.insert(server_name, resources);
            }
        }
    }
}

/// Transport display name helper.
pub fn get_transport_display_name(config_type: &str) -> &'static str {
    match config_type {
        "http" => "HTTP",
        "ws" | "ws-ide" => "WebSocket",
        _ => "SSE",
    }
}

/// Create a unique deduplication key for a plugin error.
pub fn get_error_key(error: &PluginError) -> String {
    let plugin = error.plugin.as_deref().unwrap_or("no-plugin");
    format!("{}:{}:{}", error.error_type, error.source, plugin)
}

/// Add errors to a list, deduplicating by key.
pub fn dedupe_errors(existing: &[PluginError], new: &[PluginError]) -> Vec<PluginError> {
    let existing_keys: std::collections::HashSet<String> =
        existing.iter().map(get_error_key).collect();
    new.iter()
        .filter(|e| !existing_keys.contains(&get_error_key(e)))
        .cloned()
        .collect()
}
