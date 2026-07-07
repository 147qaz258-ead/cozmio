//! SDK MCP Transport Bridge
//!
//! Implements a transport bridge that allows MCP servers running in the SDK process
//! to communicate with the CLI process through control messages.
//!
//! ## Architecture Overview
//!
//! Unlike regular MCP servers that run as separate processes, SDK MCP servers run
//! in-process within the SDK. This requires a special transport mechanism to bridge
//! communication between:
//! - The CLI process (where the MCP client runs)
//! - The SDK process (where the SDK MCP server runs)
//!
//! ## Message Flow
//!
//! ### CLI -> SDK (via SdkControlClientTransport)
//! 1. CLI's MCP Client calls a tool -> sends JSONRPC request to SdkControlClientTransport
//! 2. Transport wraps the message in a control request with server_name and request_id
//! 3. Control request is sent via stdout to the SDK process
//! 4. SDK's receiver gets the control response and routes it back to the transport
//! 5. Transport unwraps the response and returns it to the MCP Client
//!
//! ### SDK -> CLI (via SdkControlServerTransport)
//! 1. Receiver gets control request with MCP message and calls transport recv
//! 2. MCP server processes the message and calls transport.send() with response
//! 3. Transport sends the response via the send_mcp_message callback channel
//! 4. Receiver resolves the pending request with the response
//!
//! ## Key Design Points
//!
//! - SdkControlClientTransport: tracks pending requests internally
//! - SdkControlServerTransport: receives messages and sends responses via callback
//! - The control request wrapper includes server_name to route to the correct SDK server
//! - The system supports multiple SDK MCP servers running simultaneously
//! - Message IDs are preserved through the entire flow for proper correlation

use async_trait::async_trait;
use serde_json::Value;
use tokio::sync::mpsc;

use super::transport::{Transport, TransportEvent};

/// Callback type for sending an MCP message and receiving the response.
pub type SendMcpMessageCallback = Box<
    dyn Fn(
            String,
            Value,
        )
            -> std::pin::Pin<Box<dyn std::future::Future<Output = Result<Value, String>> + Send>>
        + Send
        + Sync,
>;

/// CLI-side transport for SDK MCP servers.
///
/// This transport is used in the CLI process to bridge communication between:
/// - The CLI's MCP Client (which wants to call tools on SDK MCP servers)
/// - The SDK process (where the actual MCP server runs)
///
/// It converts MCP protocol messages into control requests that can be sent
/// through the SDK control channel.
pub struct SdkControlClientTransport {
    server_name: String,
    send_mcp_message: SendMcpMessageCallback,
    /// Channel for receiving responses back from the SDK.
    response_rx: mpsc::Receiver<Value>,
    response_tx: mpsc::Sender<Value>,
    closed: bool,
}

impl SdkControlClientTransport {
    pub fn new(server_name: String, send_mcp_message: SendMcpMessageCallback) -> Self {
        let (response_tx, response_rx) = mpsc::channel::<Value>(64);
        Self {
            server_name,
            send_mcp_message,
            response_rx,
            response_tx,
            closed: false,
        }
    }
}

#[async_trait]
impl Transport for SdkControlClientTransport {
    async fn start(&mut self) -> Result<(), Box<dyn std::error::Error + Send + Sync>> {
        Ok(())
    }

    async fn send(
        &mut self,
        message: Value,
    ) -> Result<(), Box<dyn std::error::Error + Send + Sync>> {
        if self.closed {
            return Err("Transport is closed".into());
        }

        // Send the message and wait for the response.
        let response = (self.send_mcp_message)(self.server_name.clone(), message)
            .await
            .map_err(|e| -> Box<dyn std::error::Error + Send + Sync> { e.into() })?;

        // Pass the response back to the MCP client via the recv channel.
        self.response_tx
            .send(response)
            .await
            .map_err(|e| -> Box<dyn std::error::Error + Send + Sync> { e.to_string().into() })?;

        Ok(())
    }

    async fn recv(&mut self) -> Option<TransportEvent> {
        if self.closed {
            return None;
        }
        match self.response_rx.recv().await {
            Some(value) => Some(TransportEvent::Message(value)),
            None => {
                self.closed = true;
                Some(TransportEvent::Close)
            }
        }
    }

    async fn close(&mut self) -> Result<(), Box<dyn std::error::Error + Send + Sync>> {
        if self.closed {
            return Ok(());
        }
        self.closed = true;
        Ok(())
    }
}

/// SDK-side transport for SDK MCP servers.
///
/// This transport is used in the SDK process to bridge communication between:
/// - Control requests coming from the CLI (via control channel)
/// - The actual MCP server running in the SDK process
///
/// It acts as a simple pass-through that forwards messages to the MCP server
/// and sends responses back via a channel.
///
/// Note: The request/response correlation and async flow are handled externally.
pub struct SdkControlServerTransport {
    /// Channel for sending responses back.
    send_mcp_message: mpsc::Sender<Value>,
    /// Channel for receiving incoming requests from the CLI.
    incoming_rx: mpsc::Receiver<Value>,
    closed: bool,
}

impl SdkControlServerTransport {
    /// Create a new server-side transport.
    ///
    /// `send_mcp_message` is used to send responses back to the CLI.
    /// `incoming_rx` receives messages forwarded from the CLI.
    pub fn new(send_mcp_message: mpsc::Sender<Value>, incoming_rx: mpsc::Receiver<Value>) -> Self {
        Self {
            send_mcp_message,
            incoming_rx,
            closed: false,
        }
    }

    /// Get a sender handle for injecting incoming messages from the CLI.
    pub fn incoming_sender(incoming_rx: &mpsc::Sender<Value>) -> mpsc::Sender<Value> {
        incoming_rx.clone()
    }
}

#[async_trait]
impl Transport for SdkControlServerTransport {
    async fn start(&mut self) -> Result<(), Box<dyn std::error::Error + Send + Sync>> {
        Ok(())
    }

    async fn send(
        &mut self,
        message: Value,
    ) -> Result<(), Box<dyn std::error::Error + Send + Sync>> {
        if self.closed {
            return Err("Transport is closed".into());
        }
        // Pass the response back through the callback channel.
        self.send_mcp_message
            .send(message)
            .await
            .map_err(|e| -> Box<dyn std::error::Error + Send + Sync> { e.to_string().into() })?;
        Ok(())
    }

    async fn recv(&mut self) -> Option<TransportEvent> {
        if self.closed {
            return None;
        }
        match self.incoming_rx.recv().await {
            Some(value) => Some(TransportEvent::Message(value)),
            None => {
                self.closed = true;
                Some(TransportEvent::Close)
            }
        }
    }

    async fn close(&mut self) -> Result<(), Box<dyn std::error::Error + Send + Sync>> {
        if self.closed {
            return Ok(());
        }
        self.closed = true;
        Ok(())
    }
}
