use serde::Serialize;

const SOCKET_PATH: &str = "/tmp/cozmio-display.sock";

/// Events broadcast to the display process
#[derive(Debug, Serialize)]
#[serde(tag = "type")]
pub enum DisplayEvent {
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

fn now_ts() -> i64 {
    std::time::SystemTime::now()
        .duration_since(std::time::UNIX_EPOCH)
        .unwrap_or_default()
        .as_secs() as i64
}

fn truncate(s: &str, max_chars: usize) -> String {
    let chars: Vec<char> = s.chars().collect();
    if chars.len() <= max_chars {
        s.to_string()
    } else {
        format!("{}...", chars[..max_chars].iter().collect::<String>())
    }
}

// ─── Unix implementation (Linux / Raspberry Pi) ───

#[cfg(unix)]
mod unix_impl {
    use super::*;
    use std::io::Write;
    use std::os::unix::net::{UnixListener, UnixStream};
    use std::sync::{Arc, Mutex};
    use std::thread;

    /// Broadcasts display events to a connected display client via Unix socket.
    ///
    /// - Listens on `/tmp/cozmio-display.sock`
    /// - Accepts at most 1 client
    /// - Fire-and-forget: write failures are silently ignored
    /// - Runs socket accept in a background thread
    /// - Cheaply cloneable (shared inner state via Arc)
    /// - Replays last worker_status + model_status to newly connected clients
    #[derive(Clone)]
    pub struct DisplayBroadcaster {
        client: Arc<Mutex<Option<UnixStream>>>,
        /// Cached JSON lines for replay on new client connect
        cached_status: Arc<Mutex<Vec<String>>>,
    }

    impl DisplayBroadcaster {
        /// Create and start the broadcaster.
        /// Returns None if the socket cannot be bound (non-fatal).
        pub fn start() -> Option<Self> {
            // Remove stale socket if exists
            let _ = std::fs::remove_file(SOCKET_PATH);

            let listener = match UnixListener::bind(SOCKET_PATH) {
                Ok(l) => l,
                Err(e) => {
                    log::warn!(
                        "Display broadcaster: failed to bind socket {}: {}",
                        SOCKET_PATH,
                        e
                    );
                    return None;
                }
            };

            // Set non-blocking accept so the thread can check for shutdown
            listener.set_nonblocking(true).ok();

            let client: Arc<Mutex<Option<UnixStream>>> = Arc::new(Mutex::new(None));
            let cached_status: Arc<Mutex<Vec<String>>> = Arc::new(Mutex::new(Vec::new()));
            let client_clone = client.clone();
            let cached_clone = cached_status.clone();

            thread::spawn(move || {
                log::info!("Display broadcaster: listening on {}", SOCKET_PATH);
                loop {
                    match listener.accept() {
                        Ok((mut stream, _addr)) => {
                            log::info!("Display broadcaster: client connected");
                            // Replay cached status events to the new client
                            if let Ok(cached) = cached_clone.lock() {
                                for line in cached.iter() {
                                    let _ = stream.write_all(line.as_bytes());
                                }
                                log::info!(
                                    "Display broadcaster: replayed {} cached events",
                                    cached.len()
                                );
                            }
                            let mut guard = client_clone.lock().unwrap();
                            *guard = Some(stream);
                        }
                        Err(ref e) if e.kind() == std::io::ErrorKind::WouldBlock => {
                            // No pending connection, sleep briefly
                            std::thread::sleep(std::time::Duration::from_millis(500));
                        }
                        Err(e) => {
                            log::warn!("Display broadcaster: accept error: {}", e);
                            std::thread::sleep(std::time::Duration::from_secs(1));
                        }
                    }
                }
            });

            Some(Self {
                client,
                cached_status,
            })
        }

        /// Broadcast an event to the connected display client.
        /// Fire-and-forget: failures are silently ignored.
        /// Worker_status and model_status events are cached for replay on reconnect.
        pub fn broadcast(&self, event: DisplayEvent) {
            let mut json = match serde_json::to_string(&event) {
                Ok(j) => j,
                Err(_) => return,
            };
            json.push('\n');

            // Cache worker_status and model_status for replay on new client connect
            match &event {
                DisplayEvent::WorkerStatus { .. } | DisplayEvent::ModelStatus { .. } => {
                    if let Ok(mut cached) = self.cached_status.lock() {
                        // Replace existing entry of same type, or append
                        let tag = match &event {
                            DisplayEvent::WorkerStatus { .. } => "worker_status",
                            DisplayEvent::ModelStatus { .. } => "model_status",
                            _ => "",
                        };
                        cached.retain(|line| !line.contains(&format!("\"type\":\"{}\"", tag)));
                        cached.push(json.clone());
                    }
                }
                _ => {}
            }

            let mut guard = match self.client.lock() {
                Ok(g) => g,
                Err(_) => return,
            };

            let stream = match guard.as_mut() {
                Some(s) => s,
                None => return, // No client connected
            };

            if stream.write_all(json.as_bytes()).is_err() {
                // Client disconnected, clear it
                *guard = None;
            }
        }
    }

    impl Drop for DisplayBroadcaster {
        fn drop(&mut self) {
            let _ = std::fs::remove_file(SOCKET_PATH);
        }
    }
}

// ─── Non-Unix stub (Windows dev builds) ───

#[cfg(not(unix))]
mod unix_impl {
    use super::*;

    #[derive(Clone)]
    pub struct DisplayBroadcaster;

    impl DisplayBroadcaster {
        pub fn start() -> Option<Self> {
            log::warn!(
                "Display broadcaster: not available on this platform (requires Unix socket)"
            );
            None
        }

        pub fn broadcast(&self, _event: DisplayEvent) {
            // No-op on non-Unix
        }
    }
}

// Re-export the platform-specific type
pub use unix_impl::DisplayBroadcaster;

// ─── Convenience methods (available on all platforms) ───

impl DisplayBroadcaster {
    pub fn worker_online(&self, registration_id: i64) {
        self.broadcast(DisplayEvent::WorkerStatus {
            ts: now_ts(),
            status: "online".to_string(),
            registration_id: Some(registration_id),
        });
    }

    pub fn worker_status(&self, status: &str) {
        self.broadcast(DisplayEvent::WorkerStatus {
            ts: now_ts(),
            status: status.to_string(),
            registration_id: None,
        });
    }

    pub fn model_status(&self, model_name: &str, runtime_status: &str) {
        self.broadcast(DisplayEvent::ModelStatus {
            ts: now_ts(),
            model_name: model_name.to_string(),
            runtime_status: runtime_status.to_string(),
        });
    }

    pub fn inference_start(&self, request_id: &str, context: &str) {
        self.broadcast(DisplayEvent::InferenceStart {
            ts: now_ts(),
            request_id: request_id.to_string(),
            context_preview: truncate(context, 60),
        });
    }

    pub fn inference_done(&self, request_id: &str, success: bool, duration_ms: u64, output: &str) {
        self.broadcast(DisplayEvent::InferenceDone {
            ts: now_ts(),
            request_id: request_id.to_string(),
            success,
            duration_ms,
            output_preview: truncate(output, 80),
        });
    }

    pub fn inference_error(&self, request_id: &str, error: &str) {
        self.broadcast(DisplayEvent::InferenceError {
            ts: now_ts(),
            request_id: request_id.to_string(),
            error: error.to_string(),
        });
    }

    pub fn heartbeat(&self) {
        self.broadcast(DisplayEvent::Heartbeat { ts: now_ts() });
    }
}
