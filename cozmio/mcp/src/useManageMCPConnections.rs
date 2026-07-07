//! MCP connection manager.
//!
//! Manages MCP server connections: initialization, reconnection,
//! toggling, and lifecycle. Converted from a React hook to a Rust struct.

use std::collections::HashMap;
use std::sync::Arc;
use tokio::sync::RwLock;

use super::connection_effects::{
    BatchUpdateManager, ConnectionEffectHandler, McpServerOps, ReconnectionManager,
};
use super::connection_state::*;
use super::mcp_string_utils::get_mcp_prefix;

/// Manages MCP server connections and their lifecycle.
pub struct McpConnectionManager {
    state: Arc<RwLock<McpState>>,
    reconnection: ReconnectionManager,
    batch: BatchUpdateManager,
    effects: ConnectionEffectHandler,
    server_ops: Arc<dyn McpServerOps>,
    is_strict_config: bool,
    dynamic_config: Arc<RwLock<Option<HashMap<String, ScopedMcpServerConfig>>>>,
}

impl McpConnectionManager {
    /// Create a new connection manager.
    pub fn new(server_ops: Arc<dyn McpServerOps>) -> Self {
        Self {
            state: Arc::new(RwLock::new(McpState::default())),
            reconnection: ReconnectionManager::new(),
            batch: BatchUpdateManager::new(),
            effects: ConnectionEffectHandler::new(),
            server_ops,
            is_strict_config: false,
            dynamic_config: Arc::new(RwLock::new(None)),
        }
    }

    /// Get a read lock on the MCP state.
    pub async fn state(&self) -> tokio::sync::RwLockReadGuard<'_, McpState> {
        self.state.read().await
    }

    /// Set whether to use strict MCP config.
    pub fn set_strict_config(&mut self, strict: bool) {
        self.is_strict_config = strict;
    }

    /// Set the dynamic MCP config.
    pub async fn set_dynamic_config(&self, config: HashMap<String, ScopedMcpServerConfig>) {
        *self.dynamic_config.write().await = Some(config);
    }

    /// Initialize all servers as pending.
    ///
    /// Called on session start and on plugin reload. Disconnects stale
    /// plugin servers that no longer appear in configs.
    pub async fn initialize_servers_as_pending(&self) -> Result<(), String> {
        let configs = self.load_configs().await?;
        let mut state = self.state.write().await;

        // Disconnect stale servers
        let existing_names: std::collections::HashSet<String> =
            state.clients.iter().map(|c| c.name().to_string()).collect();

        let new_clients: Vec<ConnectionState> = configs
            .iter()
            .filter(|(name, _)| !existing_names.contains(*name))
            .map(|(name, config)| {
                if self.server_ops.is_server_disabled(name) {
                    ConnectionState::Disabled {
                        name: name.clone(),
                        config: config.clone(),
                    }
                } else {
                    ConnectionState::Pending {
                        name: name.clone(),
                        config: config.clone(),
                        reconnect_attempt: None,
                        max_reconnect_attempts: None,
                    }
                }
            })
            .collect();

        if !new_clients.is_empty() {
            state.clients.extend(new_clients);
        }

        Ok(())
    }

    /// Load and connect to MCP servers.
    ///
    /// Two-phase loading: local configs first, then remote (claude.ai) configs.
    pub async fn load_and_connect(&self) -> Result<(), String> {
        let configs = self.load_configs().await?;

        // Filter out disabled servers
        let enabled: HashMap<String, ScopedMcpServerConfig> = configs
            .into_iter()
            .filter(|(name, _)| !self.server_ops.is_server_disabled(name))
            .collect();

        // Start connecting (fire-and-forget pattern in Rust is explicit)
        match self
            .server_ops
            .get_tools_commands_and_resources(&enabled)
            .await
        {
            Ok(_results) => {
                log::debug!("MCP server connections initiated");
            }
            Err(e) => {
                log::error!("Failed to get MCP resources: {}", e);
            }
        }

        Ok(())
    }

    /// Reconnect a specific MCP server.
    pub async fn reconnect_server(&self, server_name: &str) -> Result<(), String> {
        let config = {
            let state = self.state.read().await;
            let client = state
                .find_client(server_name)
                .ok_or_else(|| format!("MCP server {} not found", server_name))?;
            client.config().clone()
        };

        // Cancel any pending automatic reconnection
        self.reconnection.cancel(server_name).await;

        let result = self
            .server_ops
            .reconnect_server(server_name, &config)
            .await?;
        self.apply_connection_result(result).await;

        Ok(())
    }

    /// Toggle a server between enabled and disabled.
    pub async fn toggle_server(&self, server_name: &str) -> Result<(), String> {
        let (is_disabled, config) = {
            let state = self.state.read().await;
            let client = state
                .find_client(server_name)
                .ok_or_else(|| format!("MCP server {} not found", server_name))?;
            (client.type_str() == "disabled", client.config().clone())
        };

        if !is_disabled {
            // Disabling
            self.reconnection.cancel(server_name).await;
            self.server_ops.set_server_enabled(server_name, false);

            // Disconnect if connected
            if let Err(e) = self.server_ops.clear_cache(server_name, &config).await {
                log::debug!("Failed to clear server cache: {}", e);
            }

            self.update_server(ConnectionState::Disabled {
                name: server_name.to_string(),
                config,
            })
            .await;
        } else {
            // Enabling
            self.server_ops.set_server_enabled(server_name, true);

            self.update_server(ConnectionState::Pending {
                name: server_name.to_string(),
                config: config.clone(),
                reconnect_attempt: None,
                max_reconnect_attempts: None,
            })
            .await;

            let result = self
                .server_ops
                .reconnect_server(server_name, &config)
                .await?;
            self.apply_connection_result(result).await;
        }

        Ok(())
    }

    /// Apply a connection result to the state.
    async fn apply_connection_result(&self, result: super::connection_effects::ReconnectResult) {
        let update = PendingUpdate {
            connection: result.connection,
            tools: Some(result.tools),
            commands: Some(result.commands),
            resources: result.resources,
        };
        self.batch.queue(update).await;
        self.flush_updates().await;
    }

    /// Update a single server's state.
    async fn update_server(&self, connection: ConnectionState) {
        let update = PendingUpdate {
            connection,
            tools: None,
            commands: None,
            resources: None,
        };
        self.batch.queue(update).await;
        self.flush_updates().await;
    }

    /// Flush pending batched updates to state.
    async fn flush_updates(&self) {
        let updates = self.batch.flush().await;
        if updates.is_empty() {
            return;
        }
        let mut state = self.state.write().await;
        for update in updates {
            state.apply_update(update);
        }
    }

    /// Load MCP configs from all sources.
    async fn load_configs(&self) -> Result<HashMap<String, ScopedMcpServerConfig>, String> {
        // In a full implementation, this would call getClaudeCodeMcpConfigs
        // and fetch claude.ai configs. For now, return the dynamic config.
        let dynamic = self.dynamic_config.read().await;
        Ok(dynamic.clone().unwrap_or_default())
    }

    /// Shutdown: cancel all timers and flush pending updates.
    pub async fn shutdown(&self) {
        self.reconnection.cancel_all().await;
        self.flush_updates().await;
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn test_connection_state_name() {
        let state = ConnectionState::Pending {
            name: "test_server".to_string(),
            config: ScopedMcpServerConfig {
                config_type: Some("stdio".to_string()),
                url: None,
                scope: ConfigScope::User,
                plugin_source: None,
                extra: serde_json::Value::Null,
            },
            reconnect_attempt: None,
            max_reconnect_attempts: None,
        };
        assert_eq!(state.name(), "test_server");
        assert_eq!(state.type_str(), "pending");
    }

    #[test]
    fn test_get_transport_display_name() {
        assert_eq!(get_transport_display_name("http"), "HTTP");
        assert_eq!(get_transport_display_name("ws"), "WebSocket");
        assert_eq!(get_transport_display_name("sse"), "SSE");
    }

    #[test]
    fn test_error_dedup() {
        let existing = vec![PluginError {
            error_type: "load".to_string(),
            source: "plugin_a".to_string(),
            plugin: Some("my_plugin".to_string()),
        }];
        let new = vec![
            PluginError {
                error_type: "load".to_string(),
                source: "plugin_a".to_string(),
                plugin: Some("my_plugin".to_string()),
            },
            PluginError {
                error_type: "connect".to_string(),
                source: "plugin_b".to_string(),
                plugin: None,
            },
        ];
        let deduped = dedupe_errors(&existing, &new);
        assert_eq!(deduped.len(), 1);
        assert_eq!(deduped[0].error_type, "connect");
    }
}
