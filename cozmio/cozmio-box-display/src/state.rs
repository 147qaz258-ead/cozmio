use serde::{Deserialize, Serialize};
use std::sync::Arc;
use tokio::sync::{broadcast, Mutex};

/// The full display state sent to browsers via WebSocket
#[derive(Debug, Clone, Serialize, Deserialize, Default)]
pub struct DisplayState {
    pub worker_status: Option<WorkerStatusEvent>,
    pub model_status: Option<ModelStatusEvent>,
    pub current_inference: Option<InferenceStartEvent>,
    pub last_inference: Option<InferenceResultEvent>,
    pub last_heartbeat_ts: Option<i64>,
    pub connected: bool,
}

#[derive(Debug, Clone, Serialize, Deserialize)]
pub struct WorkerStatusEvent {
    pub ts: i64,
    pub status: String,
    pub registration_id: Option<i64>,
}

#[derive(Debug, Clone, Serialize, Deserialize)]
pub struct ModelStatusEvent {
    pub ts: i64,
    pub model_name: String,
    pub runtime_status: String,
}

#[derive(Debug, Clone, Serialize, Deserialize)]
pub struct InferenceStartEvent {
    pub ts: i64,
    pub request_id: String,
    pub context_preview: String,
}

#[derive(Debug, Clone, Serialize, Deserialize)]
pub struct InferenceResultEvent {
    pub ts: i64,
    pub request_id: String,
    pub success: bool,
    pub duration_ms: u64,
    pub output_preview: String,
}

/// Shared application state
pub struct AppState {
    pub display_state: Arc<Mutex<DisplayState>>,
    pub tx: broadcast::Sender<String>,
}

impl AppState {
    pub fn new() -> Self {
        let (tx, _) = broadcast::channel(100);
        Self {
            display_state: Arc::new(Mutex::new(DisplayState::default())),
            tx,
        }
    }

    /// Update state and broadcast to all WebSocket clients
    pub async fn update_and_broadcast<F>(&self, updater: F)
    where
        F: FnOnce(&mut DisplayState),
    {
        let mut state = self.display_state.lock().await;
        updater(&mut state);
        let json = serde_json::to_string(&*state).unwrap_or_default();
        let _ = self.tx.send(json);
    }
}
