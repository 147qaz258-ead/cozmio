use crate::box_model_runtime::BoxModelRuntime;
use crate::config::Config;
use crate::display_broadcaster::DisplayBroadcaster;
use crate::heartbeat::HeartbeatManager;
use crate::protocol::{
    send_request, send_response, DisplayEventMsg, InferenceRequest, InferenceResponse,
    WorkerRegisterRequest, WorkerRegisterResponse, DISPLAY_EVENT, INFERENCE_REQUEST,
    INFERENCE_RESPONSE, WORKER_REGISTER,
};
use crate::status::{WorkerStatus, WorkerStatusManager};
use prost::Message;
use std::io::Read;
use std::net::TcpStream;
use std::sync::Arc;
use std::time::Instant;
use thiserror::Error;

#[derive(Error, Debug)]
pub enum WorkerError {
    #[error("Connection failed: {0}")]
    ConnectionFailed(String),
    #[error("Registration failed: {0}")]
    RegistrationFailed(String),
    #[error("Protocol error: {0}")]
    Protocol(String),
    #[error("Configuration error: {0}")]
    Config(String),
}

/// Worker state machine
pub struct Worker {
    config: Config,
    status: Arc<WorkerStatusManager>,
    heartbeat_manager: HeartbeatManager,
    box_model_runtime: BoxModelRuntime,
    broadcaster: Option<DisplayBroadcaster>,
    stream: Option<TcpStream>,
}

impl Worker {
    pub fn new(config: Config) -> Self {
        let status = Arc::new(WorkerStatusManager::new());
        let heartbeat_manager = HeartbeatManager::new(
            config.worker_id.clone(),
            status.clone(),
            config.heartbeat_interval_secs,
        );
        let box_model_runtime = BoxModelRuntime::new();
        let broadcaster = DisplayBroadcaster::start();

        if broadcaster.is_none() {
            log::warn!("Display broadcaster not available (non-fatal)");
        }

        Self {
            config,
            status,
            heartbeat_manager,
            box_model_runtime,
            broadcaster,
            stream: None,
        }
    }

    /// Connect to relay and register
    pub fn connect(&mut self) -> Result<(), WorkerError> {
        log::info!("Connecting to relay at {}...", self.config.relay_addr);
        self.status.set_status(WorkerStatus::Connecting);

        // Try to connect
        let mut stream = TcpStream::connect(&self.config.relay_addr)
            .map_err(|e| WorkerError::ConnectionFailed(e.to_string()))?;

        log::info!("Connected to relay, registering...");
        self.status.set_status(WorkerStatus::Registering);

        // Build registration request
        let register_req = WorkerRegisterRequest {
            worker_id: self.config.worker_id.clone(),
            worker_type: self.config.worker_type.clone(),
            endpoint: format!("{}:0", "0.0.0.0"), // Placeholder endpoint
            heartbeat_interval_secs: self.config.heartbeat_interval_secs as i64,
        };

        let mut payload = Vec::new();
        register_req.encode(&mut payload).map_err(|e| {
            WorkerError::Protocol(format!("Failed to encode register request: {}", e))
        })?;

        // Send registration request
        let response_bytes = send_request(&mut stream, WORKER_REGISTER, &payload)
            .map_err(|e| WorkerError::Protocol(format!("Send request failed: {}", e)))?;

        // Decode response
        let response = WorkerRegisterResponse::decode(&response_bytes[..]).map_err(|e| {
            WorkerError::Protocol(format!("Failed to decode register response: {}", e))
        })?;

        if !response.success {
            return Err(WorkerError::RegistrationFailed(response.error));
        }

        log::info!(
            "Worker registered successfully, registration_id={}",
            response.registration_id
        );

        self.status.set_registration_id(response.registration_id);
        self.status.set_status(WorkerStatus::Online);

        // Broadcast worker online to display
        if let Some(ref bc) = self.broadcaster {
            bc.worker_online(response.registration_id);
        }

        // Load the model via BoxModelRuntime
        if let Err(e) = self.box_model_runtime.load() {
            log::error!("Failed to load model: {}", e);
            return Err(WorkerError::Config(format!("Model load failed: {}", e)));
        }

        // Set model status from BoxModelRuntime
        self.heartbeat_manager
            .set_model_status(self.box_model_runtime.status());

        // Broadcast model status to display
        if let Some(ref bc) = self.broadcaster {
            let model_status = self.box_model_runtime.status();
            bc.model_status("model", model_status.as_str());
        }

        // Start heartbeat loop with a cloned stream handle (TCP is full-duplex:
        // the main loop reads from `stream` while heartbeat writes via `hb_stream`)
        let hb_stream = stream.try_clone().map_err(|e| {
            WorkerError::ConnectionFailed(format!("Failed to clone stream for heartbeat: {}", e))
        })?;
        self.heartbeat_manager
            .start(hb_stream, response.registration_id, self.broadcaster.clone());

        // Store the stream for receiving inference requests
        self.stream = Some(stream);

        Ok(())
    }

    pub fn status(&self) -> Arc<WorkerStatusManager> {
        self.status.clone()
    }

    /// Run inference via BoxModelRuntime (Phase 2 uses MockProvider)
    /// Returns (output_text, duration_ms)
    pub fn infer(
        &self,
        context: &str,
        image_data: Option<&[u8]>,
        timeout_secs: u64,
    ) -> Result<(String, u64), crate::model_provider::ProviderError> {
        self.box_model_runtime
            .infer(context, image_data, timeout_secs)
    }

    /// Run the main loop - handle incoming messages from relay
    pub fn run(&mut self) -> Result<(), WorkerError> {
        let mut stream = self
            .stream
            .take()
            .ok_or_else(|| WorkerError::Protocol("No stream available".to_string()))?;

        log::info!("Worker main loop started, waiting for inference requests...");

        loop {
            // Read frame from relay
            let (msg_type, payload) = match read_frame(&mut stream) {
                Ok((t, p)) => (t, p),
                Err(e) => {
                    log::error!("Failed to read frame: {}", e);
                    break;
                }
            };

            match msg_type {
                INFERENCE_REQUEST => {
                    log::debug!("Received INFERENCE_REQUEST");
                    if let Err(e) = self.handle_inference_request(&mut stream, &payload) {
                        log::error!("Failed to handle inference request: {}", e);
                    }
                }
                DISPLAY_EVENT => {
                    log::debug!("Received DISPLAY_EVENT from relay");
                    if let Err(e) = self.handle_display_event(&payload) {
                        log::error!("Failed to handle display event: {}", e);
                    }
                }
                _ => {
                    log::warn!("Unknown message type: {}", msg_type);
                }
            }
        }

        log::info!("Worker main loop exited");
        Ok(())
    }

    /// Handle an incoming INFERENCE_REQUEST message
    fn handle_inference_request(
        &self,
        stream: &mut TcpStream,
        payload: &[u8],
    ) -> Result<(), WorkerError> {
        // Parse InferenceRequest
        let request = InferenceRequest::decode(payload).map_err(|e| {
            WorkerError::Protocol(format!("Failed to decode inference request: {}", e))
        })?;

        let request_id = &request.request_id;
        let context_bundle = &request.context_bundle;
        let timeout_secs = request.timeout_secs as u64;

        log::info!(
            "Box inference: generating response [trace_id={}]",
            request_id
        );

        // Broadcast inference start to display
        if let Some(ref bc) = self.broadcaster {
            bc.inference_start(request_id, context_bundle);
        }

        let start = Instant::now();

        // Run inference
        let image_data = if !request.image_data.is_empty() {
            Some(&request.image_data[..])
        } else {
            None
        };
        let result = self.infer(context_bundle, image_data, timeout_secs);
        let duration_ms = start.elapsed().as_millis() as u64;

        // Build response
        let response = match result {
            Ok((output_text, _duration_ms)) => {
                log::info!(
                    "Box inference: completed [trace_id={}, duration={}ms, output_chars={}]",
                    request_id,
                    duration_ms,
                    output_text.chars().count()
                );
                // Broadcast inference done to display
                if let Some(ref bc) = self.broadcaster {
                    bc.inference_done(request_id, true, duration_ms, &output_text);
                }
                InferenceResponse {
                    request_id: request_id.clone(),
                    success: true,
                    payload_text: output_text,
                    error: String::new(),
                }
            }
            Err(e) => {
                log::error!(
                    "Box inference: failed [trace_id={}, duration={}ms, error={}]",
                    request_id,
                    duration_ms,
                    e
                );
                // Broadcast inference error to display
                if let Some(ref bc) = self.broadcaster {
                    bc.inference_error(request_id, &e.to_string());
                }
                InferenceResponse {
                    request_id: request_id.clone(),
                    success: false,
                    payload_text: String::new(),
                    error: e.to_string(),
                }
            }
        };

        // Encode and send response
        let mut response_payload = Vec::new();
        response.encode(&mut response_payload).map_err(|e| {
            WorkerError::Protocol(format!("Failed to encode inference response: {}", e))
        })?;

        send_response(stream, INFERENCE_RESPONSE, &response_payload).map_err(|e| {
            WorkerError::Protocol(format!("Failed to send inference response: {}", e))
        })?;

        Ok(())
    }

    /// Handle a DISPLAY_EVENT from the relay (forwarded from desktop cozmio)
    /// Converts it to a DisplayEvent and broadcasts to the kiosk via Unix socket.
    fn handle_display_event(&self, payload: &[u8]) -> Result<(), WorkerError> {
        let msg = DisplayEventMsg::decode(payload).map_err(|e| {
            WorkerError::Protocol(format!("Failed to decode DisplayEvent: {}", e))
        })?;

        if let Some(ref bc) = self.broadcaster {
            use crate::display_broadcaster::DisplayEvent;
            use std::time::{SystemTime, UNIX_EPOCH};

            let ts = SystemTime::now()
                .duration_since(UNIX_EPOCH)
                .unwrap_or_default()
                .as_secs() as i64;

            let event = match msg.event_type.as_str() {
                "worker_status" => DisplayEvent::WorkerStatus {
                    ts,
                    status: msg.status.clone(),
                    registration_id: None,
                },
                "model_status" => DisplayEvent::ModelStatus {
                    ts,
                    model_name: msg.model_name.clone(),
                    runtime_status: msg.status.clone(),
                },
                "inference_start" => DisplayEvent::InferenceStart {
                    ts,
                    request_id: msg.request_id.clone(),
                    context_preview: msg.output_preview.clone(),
                },
                "inference_done" => DisplayEvent::InferenceDone {
                    ts,
                    request_id: msg.request_id.clone(),
                    success: msg.success,
                    duration_ms: msg.duration_ms,
                    output_preview: msg.output_preview.clone(),
                },
                "inference_error" => DisplayEvent::InferenceError {
                    ts,
                    request_id: msg.request_id.clone(),
                    error: msg.output_preview.clone(),
                },
                "heartbeat" => DisplayEvent::Heartbeat { ts },
                _ => {
                    log::warn!("Unknown display event type: {}", msg.event_type);
                    return Ok(());
                }
            };

            bc.broadcast(event);
            log::info!(
                "Broadcast display event to kiosk: type={}",
                msg.event_type
            );
        }

        Ok(())
    }
}

/// Read a framed message from a TCP stream
fn read_frame(stream: &mut TcpStream) -> Result<(u8, Vec<u8>), WorkerError> {
    // Read 4-byte length prefix
    let mut len_bytes = [0u8; 4];
    stream
        .read_exact(&mut len_bytes)
        .map_err(|e| WorkerError::Protocol(format!("Failed to read length prefix: {}", e)))?;
    let len = u32::from_be_bytes(len_bytes) as usize;

    if len > 1_000_000 {
        return Err(WorkerError::Protocol(format!(
            "Frame too large: {} bytes",
            len
        )));
    }

    // Read 1-byte message type
    let mut type_bytes = [0u8; 1];
    stream
        .read_exact(&mut type_bytes)
        .map_err(|e| WorkerError::Protocol(format!("Failed to read message type: {}", e)))?;
    let msg_type = type_bytes[0];

    // Read payload
    let mut payload = vec![0u8; len];
    stream
        .read_exact(&mut payload)
        .map_err(|e| WorkerError::Protocol(format!("Failed to read payload: {}", e)))?;

    Ok((msg_type, payload))
}
