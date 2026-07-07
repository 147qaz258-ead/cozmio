//! VSCode SDK MCP integration.
//!
//! Sets up bidirectional communication between the VSCode extension and
//! the MCP system using notifications.

use serde::{Deserialize, Serialize};
use serde_json::Value;
use tokio::sync::mpsc;
use tracing::debug;

/// Log event notification schema from VSCode.
#[derive(Debug, Clone, Serialize, Deserialize)]
pub struct LogEventNotification {
    pub method: String,
    pub params: LogEventParams,
}

#[derive(Debug, Clone, Serialize, Deserialize)]
pub struct LogEventParams {
    pub event_name: String,
    pub event_data: Value,
}

/// File updated notification payload.
#[derive(Debug, Clone, Serialize, Deserialize)]
pub struct FileUpdatedParams {
    pub file_path: String,
    pub old_content: Option<String>,
    pub new_content: Option<String>,
}

/// Experiment gates notification payload.
#[derive(Debug, Clone, Serialize, Deserialize)]
pub struct ExperimentGatesParams {
    pub gates: Value,
}

/// Message types for the VSCode MCP channel.
#[derive(Debug, Clone)]
pub enum VscodeMcpMessage {
    /// A file was updated.
    FileUpdated(FileUpdatedParams),
    /// Experiment gates should be sent.
    SendExperimentGates,
    /// A log event was received from VSCode.
    LogEvent {
        event_name: String,
        event_data: Value,
    },
}

/// Manages the VSCode MCP client connection and message routing.
pub struct VscodeSdkMcp {
    /// Channel for sending messages to the VSCode client.
    notification_tx: mpsc::Sender<VscodeMcpMessage>,
    /// Whether the VSCode MCP client is connected.
    connected: bool,
    /// Experiment gates to send on connection.
    experiment_gates: Value,
}

impl VscodeSdkMcp {
    pub fn new(notification_tx: mpsc::Sender<VscodeMcpMessage>) -> Self {
        Self {
            notification_tx,
            connected: false,
            experiment_gates: Value::Object(serde_json::Map::new()),
        }
    }

    /// Set up the VSCode SDK MCP connection. Call when the VSCode client connects.
    pub async fn setup(&mut self, experiment_gates: Value) {
        self.connected = true;
        self.experiment_gates = experiment_gates;

        // Send experiment gates immediately on connection.
        let _ = self
            .notification_tx
            .send(VscodeMcpMessage::SendExperimentGates)
            .await;
    }

    /// Send a file_updated notification to the VSCode MCP server.
    pub async fn notify_file_updated(
        &self,
        file_path: String,
        old_content: Option<String>,
        new_content: Option<String>,
    ) {
        if !self.connected {
            return;
        }

        let msg = VscodeMcpMessage::FileUpdated(FileUpdatedParams {
            file_path,
            old_content,
            new_content,
        });

        if self.notification_tx.send(msg).await.is_err() {
            debug!("[VSCode] Failed to send file_updated notification: channel closed");
        }
    }

    /// Handle a log event notification received from VSCode.
    pub async fn handle_log_event(&self, event_name: String, event_data: Value) {
        let msg = VscodeMcpMessage::LogEvent {
            event_name,
            event_data,
        };
        if self.notification_tx.send(msg).await.is_err() {
            debug!("[VSCode] Failed to forward log event: channel closed");
        }
    }

    /// Check if the VSCode MCP client is connected.
    pub fn is_connected(&self) -> bool {
        self.connected
    }

    /// Get the current experiment gates.
    pub fn experiment_gates(&self) -> &Value {
        &self.experiment_gates
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[tokio::test]
    async fn test_notify_file_updated_when_not_connected() {
        let (tx, mut rx) = mpsc::channel(16);
        let mcp = VscodeSdkMcp::new(tx);

        // Should not send when not connected.
        mcp.notify_file_updated("test.rs".into(), None, None).await;

        assert!(rx.try_recv().is_err());
    }

    #[tokio::test]
    async fn test_notify_file_updated_when_connected() {
        let (tx, mut rx) = mpsc::channel(16);
        let mut mcp = VscodeSdkMcp::new(tx);

        mcp.setup(Value::Object(serde_json::Map::new())).await;

        mcp.notify_file_updated("test.rs".into(), None, Some("hello".into()))
            .await;

        let msg = rx.try_recv().unwrap();
        match msg {
            VscodeMcpMessage::FileUpdated(params) => {
                assert_eq!(params.file_path, "test.rs");
                assert_eq!(params.new_content, Some("hello".into()));
            }
            _ => panic!("Expected FileUpdated message"),
        }
    }
}
