//! In-process linked transport pair for running an MCP server and client
//! in the same process without spawning a subprocess.
//!
//! `send()` on one side delivers to the receiver on the other.
//! `close()` on either side closes both.

use async_trait::async_trait;
use serde_json::Value;
use std::sync::Arc;
use tokio::sync::mpsc;

use super::transport::{Transport, TransportEvent};

/// One end of an in-process linked transport pair.
pub struct InProcessTransport {
    tx: mpsc::Sender<Value>,
    rx: mpsc::Receiver<Value>,
    closed: bool,
    /// Handle to the peer so we can signal close.
    peer_closed: Arc<std::sync::Mutex<Option<mpsc::Sender<()>>>>,
    /// Signal channel: peer sends () when it closes.
    close_signal: mpsc::Receiver<()>,
    close_sender: mpsc::Sender<()>,
}

impl InProcessTransport {
    fn new(
        tx: mpsc::Sender<Value>,
        rx: mpsc::Receiver<Value>,
        close_signal: mpsc::Receiver<()>,
        close_sender: mpsc::Sender<()>,
    ) -> Self {
        Self {
            tx,
            rx,
            closed: false,
            peer_closed: Arc::new(std::sync::Mutex::new(None)),
            close_signal,
            close_sender,
        }
    }
}

#[async_trait]
impl Transport for InProcessTransport {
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
        // Deliver to the other side asynchronously.
        self.tx
            .send(message)
            .await
            .map_err(|e| e.to_string().into())
    }

    async fn recv(&mut self) -> Option<TransportEvent> {
        if self.closed {
            return None;
        }
        tokio::select! {
            msg = self.rx.recv() => {
                match msg {
                    Some(value) => Some(TransportEvent::Message(value)),
                    None => {
                        self.closed = true;
                        Some(TransportEvent::Close)
                    }
                }
            }
            _ = self.close_signal.recv() => {
                if !self.closed {
                    self.closed = true;
                }
                Some(TransportEvent::Close)
            }
        }
    }

    async fn close(&mut self) -> Result<(), Box<dyn std::error::Error + Send + Sync>> {
        if self.closed {
            return Ok(());
        }
        self.closed = true;
        // Signal the peer that we closed.
        let _ = self.close_sender.send(()).await;
        // Also notify peer via its peer_closed handle.
        if let Some(peer_close_tx) = self.peer_closed.lock().ok().and_then(|mut g| g.take()) {
            let _ = peer_close_tx.send(()).await;
        }
        Ok(())
    }
}

/// Creates a pair of linked transports for in-process MCP communication.
/// Messages sent on one transport are delivered to the other's receiver.
///
/// Returns (client_transport, server_transport).
pub fn create_linked_transport_pair(buffer: usize) -> (InProcessTransport, InProcessTransport) {
    let (tx_a, rx_a) = mpsc::channel::<Value>(buffer);
    let (tx_b, rx_b) = mpsc::channel::<Value>(buffer);

    // Close-signalling channels (each side signals the other).
    let (close_a, close_sig_b) = mpsc::channel::<()>(1);
    let (close_b, close_sig_a) = mpsc::channel::<()>(1);

    let mut transport_a = InProcessTransport::new(tx_a, rx_b, close_sig_a, close_b);
    let mut transport_b = InProcessTransport::new(tx_b, rx_a, close_sig_b, close_a);

    // Give each side a handle to signal the peer on close.
    {
        let mut lock = transport_a.peer_closed.lock().unwrap();
        *lock = Some(transport_b.close_sender.clone());
    }
    {
        let mut lock = transport_b.peer_closed.lock().unwrap();
        *lock = Some(transport_a.close_sender.clone());
    }

    (transport_a, transport_b)
}
