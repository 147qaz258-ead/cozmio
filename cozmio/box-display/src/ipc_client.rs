use crate::state::*;
use serde::Deserialize;
use std::time::Duration;
use tokio::io::{AsyncBufReadExt, BufReader};
use tokio::net::UnixStream;

const SOCKET_PATH: &str = "/tmp/cozmio-display.sock";
const MAX_BACKOFF: Duration = Duration::from_secs(10);

/// Events received from the Worker via Unix socket
#[derive(Debug, Deserialize)]
#[serde(tag = "type")]
pub enum WorkerEvent {
    #[serde(rename = "worker_status")]
    WorkerStatus {
        ts: i64,
        status: String,
        registration_id: Option<i64>,
    },
    #[serde(rename = "model_status")]
    ModelStatus {
        ts: i64,
        model_name: String,
        runtime_status: String,
    },
    #[serde(rename = "inference_start")]
    InferenceStart {
        ts: i64,
        request_id: String,
        context_preview: String,
    },
    #[serde(rename = "inference_done")]
    InferenceDone {
        ts: i64,
        request_id: String,
        success: bool,
        duration_ms: u64,
        output_preview: String,
    },
    #[serde(rename = "inference_error")]
    InferenceError {
        ts: i64,
        request_id: String,
        error: String,
    },
    #[serde(rename = "heartbeat")]
    Heartbeat { ts: i64 },
}

/// Connect to Worker's Unix socket and process events.
/// Runs forever with automatic reconnection.
pub async fn run_ipc_loop(state: std::sync::Arc<AppState>) {
    let mut backoff = Duration::from_secs(1);

    loop {
        log::info!("IPC: connecting to Worker at {}...", SOCKET_PATH);

        state
            .update_and_broadcast(|s| {
                s.connected = false;
            })
            .await;

        match UnixStream::connect(SOCKET_PATH).await {
            Ok(stream) => {
                log::info!("IPC: connected to Worker");
                backoff = Duration::from_secs(1);

                state
                    .update_and_broadcast(|s| {
                        s.connected = true;
                    })
                    .await;

                let reader = BufReader::new(stream);
                let mut lines = reader.lines();
                let mut had_error = false;

                loop {
                    let read_result =
                        tokio::time::timeout(Duration::from_secs(60), lines.next_line()).await;

                    match read_result {
                        Ok(Ok(Some(line))) => {
                            if line.trim().is_empty() {
                                continue;
                            }
                            match serde_json::from_str::<WorkerEvent>(&line) {
                                Ok(event) => {
                                    process_event(&*state, event).await;
                                }
                                Err(e) => {
                                    log::warn!(
                                        "IPC: failed to parse event: {} (line: {})",
                                        e,
                                        line
                                    );
                                }
                            }
                        }
                        Ok(Ok(None)) => {
                            // EOF — connection closed by Worker
                            break;
                        }
                        Ok(Err(e)) => {
                            log::error!("IPC: read error: {}", e);
                            had_error = true;
                            break;
                        }
                        Err(_) => {
                            log::error!("IPC: read timeout (60s)");
                            had_error = true;
                            break;
                        }
                    }
                }

                if !had_error {
                    log::warn!("IPC: connection closed by Worker");
                }
            }
            Err(e) => {
                log::warn!("IPC: connection failed: {}", e);
            }
        }

        log::info!("IPC: reconnecting in {:?}...", backoff);
        tokio::time::sleep(backoff).await;
        backoff = (backoff * 2).min(MAX_BACKOFF);
    }
}

async fn process_event(state: &AppState, event: WorkerEvent) {
    match event {
        WorkerEvent::WorkerStatus {
            ts,
            status,
            registration_id,
        } => {
            state
                .update_and_broadcast(|s| {
                    s.worker_status = Some(WorkerStatusEvent {
                        ts,
                        status,
                        registration_id,
                    });
                })
                .await;
        }
        WorkerEvent::ModelStatus {
            ts,
            model_name,
            runtime_status,
        } => {
            state
                .update_and_broadcast(|s| {
                    s.model_status = Some(ModelStatusEvent {
                        ts,
                        model_name,
                        runtime_status,
                    });
                })
                .await;
        }
        WorkerEvent::InferenceStart {
            ts,
            request_id,
            context_preview,
        } => {
            state
                .update_and_broadcast(|s| {
                    s.current_inference = Some(InferenceStartEvent {
                        ts,
                        request_id,
                        context_preview,
                    });
                })
                .await;
        }
        WorkerEvent::InferenceDone {
            ts,
            request_id,
            success,
            duration_ms,
            output_preview,
        } => {
            state
                .update_and_broadcast(|s| {
                    s.current_inference = None;
                    s.last_inference = Some(InferenceResultEvent {
                        ts,
                        request_id,
                        success,
                        duration_ms,
                        output_preview,
                    });
                })
                .await;
        }
        WorkerEvent::InferenceError {
            ts,
            request_id,
            error,
        } => {
            state
                .update_and_broadcast(|s| {
                    s.current_inference = None;
                    s.last_inference = Some(InferenceResultEvent {
                        ts,
                        request_id,
                        success: false,
                        duration_ms: 0,
                        output_preview: error,
                    });
                })
                .await;
        }
        WorkerEvent::Heartbeat { ts } => {
            state
                .update_and_broadcast(|s| {
                    s.last_heartbeat_ts = Some(ts);
                })
                .await;
        }
    }
}
