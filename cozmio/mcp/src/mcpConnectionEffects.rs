//! MCP connection effects — notification handlers, channel setup, reconnection.
//!
//! Handles the side effects of MCP server connections: registering
//! notification handlers for tools/prompts/resources changes, setting up
//! channel notification handlers, and managing automatic reconnection
//! with exponential backoff.

use std::collections::{HashMap, HashSet};
use std::sync::Arc;
use tokio::sync::RwLock;
use tokio::time::{sleep, Duration};

use super::channel_notification::{gate_channel_server, AuthProvider, ChannelGateResult, SkipKind};
use super::channel_permissions::ChannelPermissionCallbacks;
use super::connection_state::*;

/// Constants for reconnection with exponential backoff.
const MAX_RECONNECT_ATTEMPTS: u32 = 5;
const INITIAL_BACKOFF_MS: u64 = 1000;
const MAX_BACKOFF_MS: u64 = 30000;

/// Channel warning kinds that have been shown to the user.
#[derive(Debug, Clone, Copy, PartialEq, Eq, Hash)]
pub enum ChannelWarnKind {
    Disabled,
    Auth,
    Policy,
    Marketplace,
    Allowlist,
}

/// Callback for adding a notification to the UI.
pub type AddNotificationFn = Box<dyn Fn(&str, &str) + Send + Sync>;

/// Callback for enqueueing a message.
pub type EnqueueMessageFn = Box<dyn Fn(String) + Send + Sync>;

/// Manages reconnection timers for MCP servers.
pub struct ReconnectionManager {
    timers: Arc<RwLock<HashMap<String, tokio::task::JoinHandle<()>>>>,
}

impl ReconnectionManager {
    pub fn new() -> Self {
        Self {
            timers: Arc::new(RwLock::new(HashMap::new())),
        }
    }

    /// Cancel any pending reconnection attempt for a server.
    pub async fn cancel(&self, server_name: &str) {
        let mut timers = self.timers.write().await;
        if let Some(handle) = timers.remove(server_name) {
            handle.abort();
        }
    }

    /// Cancel all pending reconnection attempts.
    pub async fn cancel_all(&self) {
        let mut timers = self.timers.write().await;
        for (_, handle) in timers.drain() {
            handle.abort();
        }
    }

    /// Register a reconnection timer for a server.
    pub async fn register(&self, server_name: String, handle: tokio::task::JoinHandle<()>) {
        let mut timers = self.timers.write().await;
        if let Some(old) = timers.insert(server_name.clone(), handle) {
            old.abort();
        }
    }

    /// Remove a server's timer without aborting it.
    pub async fn remove(&self, server_name: &str) {
        let mut timers = self.timers.write().await;
        timers.remove(server_name);
    }
}

/// Result of attempting to reconnect a server.
pub struct ReconnectResult {
    pub connection: ConnectionState,
    pub tools: Vec<ToolInfo>,
    pub commands: Vec<CommandInfo>,
    pub resources: Option<Vec<ServerResource>>,
}

/// Trait for server connection operations.
#[async_trait::async_trait]
pub trait McpServerOps: Send + Sync {
    /// Reconnect an MCP server.
    async fn reconnect_server(
        &self,
        name: &str,
        config: &ScopedMcpServerConfig,
    ) -> Result<ReconnectResult, String>;

    /// Clear the server cache.
    async fn clear_cache(&self, name: &str, config: &ScopedMcpServerConfig) -> Result<(), String>;

    /// Check if a server is disabled.
    fn is_server_disabled(&self, name: &str) -> bool;

    /// Set a server enabled/disabled.
    fn set_server_enabled(&self, name: &str, enabled: bool);

    /// Get MCP tools, commands, and resources for the given configs.
    async fn get_tools_commands_and_resources(
        &self,
        configs: &HashMap<String, ScopedMcpServerConfig>,
    ) -> Result<Vec<ReconnectResult>, String>;
}

/// Handles side effects after a connection attempt.
pub struct ConnectionEffectHandler {
    pub warned_kinds: Arc<RwLock<HashSet<ChannelWarnKind>>>,
    pub channel_perm_callbacks: Option<ChannelPermissionCallbacks>,
    pub add_notification: Option<AddNotificationFn>,
    pub enqueue_message: Option<EnqueueMessageFn>,
}

impl ConnectionEffectHandler {
    pub fn new() -> Self {
        Self {
            warned_kinds: Arc::new(RwLock::new(HashSet::new())),
            channel_perm_callbacks: None,
            add_notification: None,
            enqueue_message: None,
        }
    }

    /// Handle channel server gating and notification registration.
    pub async fn handle_channel_gate(
        &self,
        server_name: &str,
        capabilities: &Option<ServerCapabilities>,
        plugin_source: Option<&str>,
        auth_provider: &dyn AuthProvider,
    ) {
        // Convert connection_state::ServerCapabilities to channel_notification::ServerCapabilities
        let channel_caps =
            capabilities
                .as_ref()
                .map(|c| super::channel_notification::ServerCapabilities {
                    experimental: c.experimental.clone(),
                });
        let gate = gate_channel_server(
            server_name,
            channel_caps.as_ref(),
            plugin_source,
            &*auth_provider,
        );

        match gate {
            ChannelGateResult::Register => {
                log::debug!("{}: Channel notifications registered", server_name);
                // In a full implementation, register the notification handler here
            }
            ChannelGateResult::Skip { kind, reason } => {
                log::debug!("{}: Channel notifications skipped: {}", server_name, reason);

                let warn_kind = match kind {
                    SkipKind::Disabled => Some(ChannelWarnKind::Disabled),
                    SkipKind::Auth => Some(ChannelWarnKind::Auth),
                    SkipKind::Policy => Some(ChannelWarnKind::Policy),
                    SkipKind::Marketplace => Some(ChannelWarnKind::Marketplace),
                    SkipKind::Allowlist => Some(ChannelWarnKind::Allowlist),
                    SkipKind::Capability | SkipKind::Session => None,
                };

                if let (Some(wk), Some(ref add_fn)) = (warn_kind, &self.add_notification) {
                    let mut warned = self.warned_kinds.write().await;
                    if !warned.contains(&wk)
                        && !matches!(kind, SkipKind::Capability | SkipKind::Session)
                    {
                        warned.insert(wk);
                        let text = match kind {
                            SkipKind::Disabled => "Channels are not currently available",
                            SkipKind::Auth => "Channels require claude.ai authentication",
                            SkipKind::Policy => "Channels are not enabled for your org",
                            _ => &reason,
                        };
                        add_fn(&format!("channels-blocked-{:?}", kind), text);
                    }
                }
            }
        }
    }
}

/// Attempt reconnection with exponential backoff.
pub async fn reconnect_with_backoff<F, Fut>(
    server_name: String,
    config: ScopedMcpServerConfig,
    reconnect_fn: F,
    is_disabled_fn: impl Fn(&str) -> bool,
    on_update: impl Fn(ConnectionState),
) where
    F: Fn(String, ScopedMcpServerConfig) -> Fut,
    Fut: std::future::Future<Output = Result<ReconnectResult, String>>,
{
    for attempt in 1..=MAX_RECONNECT_ATTEMPTS {
        // Check if server was disabled while waiting
        if is_disabled_fn(&server_name) {
            log::debug!(
                "{}: Server disabled during reconnection, stopping",
                server_name
            );
            return;
        }

        on_update(ConnectionState::Pending {
            name: server_name.clone(),
            config: config.clone(),
            reconnect_attempt: Some(attempt),
            max_reconnect_attempts: Some(MAX_RECONNECT_ATTEMPTS),
        });

        match reconnect_fn(server_name.clone(), config.clone()).await {
            Ok(result) => {
                if let ConnectionState::Connected { .. } = &result.connection {
                    log::debug!(
                        "{}: Reconnection successful (attempt {})",
                        server_name,
                        attempt
                    );
                    return;
                }

                log::debug!(
                    "{}: Reconnection attempt {} completed with status: {}",
                    server_name,
                    attempt,
                    result.connection.type_str()
                );

                if attempt == MAX_RECONNECT_ATTEMPTS {
                    on_update(result.connection);
                    return;
                }
            }
            Err(e) => {
                log::error!(
                    "{}: Reconnection attempt {} failed: {}",
                    server_name,
                    attempt,
                    e
                );

                if attempt == MAX_RECONNECT_ATTEMPTS {
                    on_update(ConnectionState::Failed {
                        name: server_name.clone(),
                        config: config.clone(),
                    });
                    return;
                }
            }
        }

        // Schedule next retry with exponential backoff
        let backoff_ms = (INITIAL_BACKOFF_MS * 2u64.pow(attempt - 1)).min(MAX_BACKOFF_MS);
        log::debug!(
            "{}: Scheduling reconnection attempt {} in {}ms",
            server_name,
            attempt + 1,
            backoff_ms
        );
        sleep(Duration::from_millis(backoff_ms)).await;
    }
}

/// Batch update manager for MCP state updates.
pub struct BatchUpdateManager {
    pending: Arc<RwLock<Vec<PendingUpdate>>>,
    flush_timer: Arc<RwLock<Option<tokio::task::JoinHandle<()>>>>,
}

impl BatchUpdateManager {
    const BATCH_FLUSH_MS: u64 = 16;

    pub fn new() -> Self {
        Self {
            pending: Arc::new(RwLock::new(Vec::new())),
            flush_timer: Arc::new(RwLock::new(None)),
        }
    }

    /// Queue a pending update for batched flushing.
    pub async fn queue(&self, update: PendingUpdate) {
        self.pending.write().await.push(update);
        let mut timer = self.flush_timer.write().await;
        if timer.is_none() {
            let pending = self.pending.clone();
            let handle = tokio::spawn(async move {
                sleep(Duration::from_millis(Self::BATCH_FLUSH_MS)).await;
                let mut pending = pending.write().await;
                let updates: Vec<PendingUpdate> = pending.drain(..).collect();
                // Apply updates would be done by the caller through a callback
                drop(updates);
            });
            *timer = Some(handle);
        }
    }

    /// Flush all pending updates immediately.
    pub async fn flush(&self) -> Vec<PendingUpdate> {
        if let Some(timer) = self.flush_timer.write().await.take() {
            timer.abort();
        }
        let mut pending = self.pending.write().await;
        pending.drain(..).collect()
    }

    /// Cancel any pending flush timer.
    pub async fn cancel(&self) {
        if let Some(timer) = self.flush_timer.write().await.take() {
            timer.abort();
        }
    }
}
