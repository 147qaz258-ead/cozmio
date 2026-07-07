//! In-process inter-agent mailbox for message delivery.
//!
//! `AgentMailbox` is a simple in-memory message queue keyed by agent name.
//! It implements the `MailboxSender` trait from `cozmio_tools` so that
//! `SendMessageTool` can deliver messages without the tools crate
//! depending on the recall crate (breaking a cyclic dependency).

use std::collections::HashMap;
use std::sync::{Arc, Mutex};

use serde::{Deserialize, Serialize};

/// A single message in an agent's mailbox.
#[derive(Debug, Clone, Serialize, Deserialize)]
pub struct MailboxMessage {
    /// Name of the sending agent.
    pub from: String,
    /// Message body.
    pub message: String,
    /// Optional short summary for notification previews.
    pub summary: Option<String>,
    /// Unix epoch milliseconds when the message was sent.
    pub timestamp_ms: i64,
}

/// In-memory mailbox store: each agent name maps to a vector of messages.
pub struct AgentMailbox {
    boxes: Arc<Mutex<HashMap<String, Vec<MailboxMessage>>>>,
}

impl AgentMailbox {
    /// Create a new empty mailbox.
    pub fn new() -> Self {
        Self {
            boxes: Arc::new(Mutex::new(HashMap::new())),
        }
    }

    /// Send a message to a named agent.
    pub fn send(&self, to: &str, msg: MailboxMessage) -> Result<(), String> {
        let mut map = self
            .boxes
            .lock()
            .map_err(|e| format!("mailbox lock poisoned: {}", e))?;
        map.entry(to.to_string()).or_default().push(msg);
        Ok(())
    }

    /// Receive (and remove) all pending messages for a named agent.
    pub fn receive(&self, agent: &str) -> Result<Vec<MailboxMessage>, String> {
        let mut map = self
            .boxes
            .lock()
            .map_err(|e| format!("mailbox lock poisoned: {}", e))?;
        Ok(map.remove(agent).unwrap_or_default())
    }

    /// List all agent names that currently have pending messages.
    pub fn list_agents(&self) -> Result<Vec<String>, String> {
        let map = self
            .boxes
            .lock()
            .map_err(|e| format!("mailbox lock poisoned: {}", e))?;
        Ok(map.keys().cloned().collect())
    }
}

impl Default for AgentMailbox {
    fn default() -> Self {
        Self::new()
    }
}

/// Implement the `MailboxSender` bridge trait from cozmio_tools
/// so this mailbox can be injected into `ToolUseContext`.
impl cozmio_tools::MailboxSender for AgentMailbox {
    fn send(&self, to: &str, message: &str) -> Result<(), String> {
        let msg = MailboxMessage {
            from: String::new(),
            message: message.to_string(),
            summary: None,
            timestamp_ms: chrono::Utc::now().timestamp_millis(),
        };
        AgentMailbox::send(self, to, msg)
    }
}

impl std::fmt::Debug for AgentMailbox {
    fn fmt(&self, f: &mut std::fmt::Formatter<'_>) -> std::fmt::Result {
        f.debug_struct("AgentMailbox")
            .field(
                "boxes_count",
                &self.boxes.lock().map(|m| m.len()).unwrap_or(0),
            )
            .finish()
    }
}
