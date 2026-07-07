//! Core transport trait for MCP protocol communication.

use async_trait::async_trait;
use serde_json::Value;

/// Events emitted by a transport.
#[derive(Debug)]
pub enum TransportEvent {
    /// A JSON-RPC message was received.
    Message(Value),
    /// The transport was closed.
    Close,
    /// An error occurred.
    Error(String),
}

/// Transport abstraction for MCP protocol.
///
/// Implementations handle the details of how messages are sent and received,
/// whether over stdio, HTTP, in-process channels, or SDK control bridges.
#[async_trait]
pub trait Transport: Send {
    /// Start the transport. Called once before send/recv.
    async fn start(&mut self) -> Result<(), Box<dyn std::error::Error + Send + Sync>>;

    /// Send a JSON-RPC message.
    async fn send(
        &mut self,
        message: Value,
    ) -> Result<(), Box<dyn std::error::Error + Send + Sync>>;

    /// Receive the next event (message, close, or error).
    /// Returns None when the transport is definitively done.
    async fn recv(&mut self) -> Option<TransportEvent>;

    /// Close the transport. After this, send() should error and recv() returns None.
    async fn close(&mut self) -> Result<(), Box<dyn std::error::Error + Send + Sync>>;
}
