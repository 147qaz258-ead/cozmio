use std::sync::Mutex;
use std::time::{Duration, SystemTime, UNIX_EPOCH};

use once_cell::sync::Lazy;
use serde::Deserialize;
use tauri::{AppHandle, Emitter};

use super::types::{
    AudioChunkMeta, BatteryInfo, BleInfo, DeviceConnectionState, DeviceStatus, FirmwareInfo,
    PebbleDeviceSession, PebbleEvent, StorageInfo, WifiInfo,
};

const DEFAULT_BASE_URL: &str = "http://cozmio-pebble.local";
const POLL_INTERVAL: Duration = Duration::from_secs(3);
const REQUEST_TIMEOUT: Duration = Duration::from_millis(1400);

#[derive(Debug, Clone)]
struct DeviceConnectionRuntime {
    enabled: bool,
    base_url: String,
    state: DeviceConnectionState,
}

impl Default for DeviceConnectionRuntime {
    fn default() -> Self {
        Self {
            enabled: true,
            base_url: DEFAULT_BASE_URL.to_string(),
            state: DeviceConnectionState::Disconnected,
        }
    }
}

static CONNECTION: Lazy<Mutex<DeviceConnectionRuntime>> =
    Lazy::new(|| Mutex::new(DeviceConnectionRuntime::default()));

#[derive(Debug, Deserialize)]
struct DeviceStatusWire {
    #[serde(default)]
    device_id: String,
    #[serde(default)]
    session_id: String,
    #[serde(default)]
    privacy_audio: String,
    #[serde(default)]
    recording_state: String,
    #[serde(default)]
    audio_active: bool,
    #[serde(default)]
    sample_rate: u32,
    #[serde(default)]
    bits: u32,
    #[serde(default)]
    channels: u32,
    #[serde(default)]
    audio_chunk_count: usize,
    #[serde(default)]
    audio_bytes_total: u64,
    #[serde(default)]
    last_audio_error: String,
    #[serde(default)]
    battery: BatteryInfo,
    #[serde(default)]
    storage: StorageInfo,
    #[serde(default)]
    wifi: WifiInfo,
    #[serde(default)]
    ble: BleInfo,
    #[serde(default)]
    firmware: FirmwareInfo,
    #[serde(default)]
    online: Option<bool>,
}

#[derive(Debug, Deserialize)]
struct EventsPayload {
    #[serde(default)]
    session_id: String,
    #[serde(default)]
    events: Vec<PebbleEvent>,
}

#[derive(Debug, Deserialize)]
struct SessionsPayload {
    #[serde(default)]
    sessions: Vec<PebbleDeviceSession>,
}

#[derive(Debug, Deserialize)]
struct AudioManifestPayload {
    #[serde(default)]
    session_id: String,
    #[serde(default)]
    chunks: Vec<AudioChunkMeta>,
    #[serde(default)]
    manifest: Vec<AudioChunkMeta>,
    #[serde(default)]
    audio_manifest: Vec<AudioChunkMeta>,
}

/// Poll device status via HTTP GET /status.
pub async fn poll_device_status(base_url: &str) -> Result<DeviceStatus, String> {
    let url = format!("{}/status", normalize_base_url(base_url));
    let response = reqwest::Client::builder()
        .timeout(REQUEST_TIMEOUT)
        .no_proxy()
        .build()
        .map_err(|e| format!("build http client: {}", e))?
        .get(url)
        .send()
        .await
        .map_err(|e| format!("device status request failed: {}", e))?;

    if !response.status().is_success() {
        return Err(format!("device status returned {}", response.status()));
    }

    let body = response
        .text()
        .await
        .map_err(|e| format!("read device status: {}", e))?;
    parse_device_status_json(&body)
}

/// Fetch the session list exposed by the device.
pub async fn fetch_device_sessions(base_url: &str) -> Result<Vec<PebbleDeviceSession>, String> {
    let url = format!("{}/sessions", normalize_base_url(base_url));
    let response = reqwest::Client::builder()
        .timeout(REQUEST_TIMEOUT)
        .no_proxy()
        .build()
        .map_err(|e| format!("build http client: {}", e))?
        .get(url)
        .send()
        .await
        .map_err(|e| format!("device sessions request failed: {}", e))?;

    if !response.status().is_success() {
        return Err(format!("device sessions returned {}", response.status()));
    }

    let body = response
        .text()
        .await
        .map_err(|e| format!("read device sessions: {}", e))?;
    parse_device_sessions_json(&body)
}

/// Fetch event stream from the device if firmware exposes it.
pub async fn fetch_device_events(
    base_url: &str,
    session_id: &str,
) -> Result<Vec<PebbleEvent>, String> {
    if session_id.trim().is_empty() {
        return Ok(Vec::new());
    }

    let base_url = normalize_base_url(base_url);
    let client = reqwest::Client::builder()
        .timeout(REQUEST_TIMEOUT)
        .no_proxy()
        .build()
        .map_err(|e| format!("build http client: {}", e))?;

    let primary_url = format!("{}/sessions/{}/events", base_url, session_id);
    match fetch_events_from_url(&client, &primary_url, session_id).await {
        Ok(events) => return Ok(events),
        Err(primary_error) if primary_error.starts_with("not_found:") => {
            let fallback_url = format!("{}/events?session_id={}", base_url, session_id);
            match fetch_events_from_url(&client, &fallback_url, session_id).await {
                Ok(events) => Ok(events),
                Err(fallback_error) if fallback_error.starts_with("not_found:") => Err(format!(
                    "device events route unavailable for session {}",
                    session_id
                )),
                Err(fallback_error) => Err(format!(
                    "device events failed: {}; fallback failed: {}",
                    primary_error, fallback_error
                )),
            }
        }
        Err(e) => Err(e),
    }
}

/// Fetch audio manifest metadata for a session if firmware exposes it.
pub async fn fetch_device_audio_manifest(
    base_url: &str,
    session_id: &str,
) -> Result<Vec<AudioChunkMeta>, String> {
    if session_id.trim().is_empty() {
        return Ok(Vec::new());
    }

    let url = format!(
        "{}/sessions/{}/audio/manifest",
        normalize_base_url(base_url),
        session_id
    );
    let response = reqwest::Client::builder()
        .timeout(REQUEST_TIMEOUT)
        .no_proxy()
        .build()
        .map_err(|e| format!("build http client: {}", e))?
        .get(&url)
        .send()
        .await
        .map_err(|e| format!("device audio manifest request failed: {}", e))?;

    if response.status().as_u16() == 404 {
        return Err(format!("not_found: {}", url));
    }
    if !response.status().is_success() {
        return Err(format!(
            "device audio manifest returned {}",
            response.status()
        ));
    }

    let body = response
        .text()
        .await
        .map_err(|e| format!("read device audio manifest: {}", e))?;
    parse_device_audio_manifest_json(&body, Some(session_id))
}

/// Fetch one raw audio chunk for a session.
pub async fn fetch_device_audio_chunk(
    base_url: &str,
    session_id: &str,
    chunk_file: &str,
) -> Result<Vec<u8>, String> {
    let chunk_file = validate_audio_chunk_file(chunk_file)?;
    let url = format!(
        "{}/sessions/{}/audio/{}",
        normalize_base_url(base_url),
        session_id,
        chunk_file
    );
    let response = reqwest::Client::builder()
        .timeout(REQUEST_TIMEOUT)
        .no_proxy()
        .build()
        .map_err(|e| format!("build http client: {}", e))?
        .get(&url)
        .send()
        .await
        .map_err(|e| format!("device audio chunk request failed: {}", e))?;

    if response.status().as_u16() == 404 {
        return Err(format!("not_found: {}", url));
    }
    if !response.status().is_success() {
        return Err(format!("device audio chunk returned {}", response.status()));
    }

    let bytes = response
        .bytes()
        .await
        .map_err(|e| format!("read device audio chunk: {}", e))?;
    Ok(bytes.to_vec())
}

async fn fetch_events_from_url(
    client: &reqwest::Client,
    url: &str,
    expected_session_id: &str,
) -> Result<Vec<PebbleEvent>, String> {
    let response = client
        .get(url)
        .send()
        .await
        .map_err(|e| format!("device events request failed: {}", e))?;

    if response.status().as_u16() == 404 {
        return Err(format!("not_found: {}", url));
    }
    if !response.status().is_success() {
        return Err(format!("device events returned {}", response.status()));
    }
    let body = response
        .text()
        .await
        .map_err(|e| format!("read device events: {}", e))?;
    parse_device_events_json_for_session(&body, Some(expected_session_id))
}

pub fn spawn_device_poller(app: AppHandle) {
    tauri::async_runtime::spawn(async move {
        loop {
            if let Some(base_url) = polling_base_url() {
                match poll_device_status(&base_url).await {
                    Ok(status) => {
                        set_connected_state(&base_url, &status);
                        let _ = app.emit("device-status", &status);
                        match fetch_device_events(&base_url, &status.session_id).await {
                            Ok(events) => {
                                for event in events {
                                    let _ = app.emit("device-events", &event);
                                }
                            }
                            Err(e) => {
                                log::debug!("[hardware_pebble] device events unavailable: {}", e);
                            }
                        }
                    }
                    Err(e) => {
                        set_disconnected_state();
                        let offline = offline_status(e);
                        let _ = app.emit("device-status", &offline);
                    }
                }
            }

            tokio::time::sleep(POLL_INTERVAL).await;
        }
    });
}

pub async fn connect(ip: Option<String>) -> Result<DeviceStatus, String> {
    let base_url = normalize_base_url(ip.as_deref().unwrap_or(DEFAULT_BASE_URL));
    set_connecting_state(&base_url);
    match poll_device_status(&base_url).await {
        Ok(status) => {
            set_connected_state(&base_url, &status);
            Ok(status)
        }
        Err(e) => {
            set_disconnected_state();
            Err(e)
        }
    }
}

pub fn current_base_url() -> String {
    polling_base_url().unwrap_or_else(|| DEFAULT_BASE_URL.to_string())
}

pub async fn get_status() -> Result<DeviceStatus, String> {
    let base_url = polling_base_url().unwrap_or_else(|| DEFAULT_BASE_URL.to_string());
    match poll_device_status(&base_url).await {
        Ok(status) => {
            set_connected_state(&base_url, &status);
            Ok(status)
        }
        Err(e) => {
            set_disconnected_state();
            Err(e)
        }
    }
}

pub fn get_connection_state() -> DeviceConnectionState {
    match CONNECTION.lock() {
        Ok(runtime) => runtime.state.clone(),
        Err(_) => DeviceConnectionState::Disconnected,
    }
}

pub fn disconnect() {
    if let Ok(mut runtime) = CONNECTION.lock() {
        runtime.enabled = false;
        runtime.state = DeviceConnectionState::Disconnected;
    }
}

pub(crate) fn parse_device_status_json(body: &str) -> Result<DeviceStatus, String> {
    let raw: DeviceStatusWire =
        serde_json::from_str(body).map_err(|e| format!("parse device status: {}", e))?;
    Ok(DeviceStatus {
        device_id: raw.device_id,
        session_id: raw.session_id,
        privacy_audio: raw.privacy_audio,
        recording_state: raw.recording_state,
        audio_active: raw.audio_active,
        sample_rate: raw.sample_rate,
        bits: raw.bits,
        channels: raw.channels,
        audio_chunk_count: raw.audio_chunk_count,
        audio_bytes_total: raw.audio_bytes_total,
        last_audio_error: raw.last_audio_error,
        battery: raw.battery,
        storage: raw.storage,
        wifi: raw.wifi,
        ble: raw.ble,
        firmware: raw.firmware,
        online: raw.online.unwrap_or(true),
        last_seen_ms: now_ms(),
    })
}

pub(crate) fn parse_device_sessions_json(body: &str) -> Result<Vec<PebbleDeviceSession>, String> {
    let trimmed = body.trim();
    if trimmed.is_empty() {
        return Ok(Vec::new());
    }
    if let Ok(sessions) = serde_json::from_str::<Vec<PebbleDeviceSession>>(trimmed) {
        return Ok(sessions);
    }
    let payload: SessionsPayload =
        serde_json::from_str(trimmed).map_err(|e| format!("parse device sessions: {}", e))?;
    Ok(payload.sessions)
}

pub(crate) fn parse_device_events_json(body: &str) -> Result<Vec<PebbleEvent>, String> {
    parse_device_events_json_for_session(body, None)
}

pub(crate) fn parse_device_audio_manifest_json(
    body: &str,
    expected_session_id: Option<&str>,
) -> Result<Vec<AudioChunkMeta>, String> {
    let trimmed = body.trim();
    if trimmed.is_empty() {
        return Ok(Vec::new());
    }
    if let Ok(chunks) = serde_json::from_str::<Vec<AudioChunkMeta>>(trimmed) {
        return Ok(chunks);
    }
    if let Ok(chunk) = serde_json::from_str::<AudioChunkMeta>(trimmed) {
        return Ok(vec![chunk]);
    }
    if let Ok(payload) = serde_json::from_str::<AudioManifestPayload>(trimmed) {
        if let Some(expected) = expected_session_id {
            if !payload.session_id.trim().is_empty() && payload.session_id.trim() != expected {
                return Err(format!(
                    "device audio manifest session mismatch: expected {}, got {}",
                    expected, payload.session_id
                ));
            }
        }
        if !payload.chunks.is_empty() {
            return Ok(payload.chunks);
        }
        if !payload.manifest.is_empty() {
            return Ok(payload.manifest);
        }
        return Ok(payload.audio_manifest);
    }

    super::import::parse_audio_manifest_text(trimmed)
}

fn parse_device_events_json_for_session(
    body: &str,
    expected_session_id: Option<&str>,
) -> Result<Vec<PebbleEvent>, String> {
    let trimmed = body.trim();
    if trimmed.is_empty() {
        return Ok(Vec::new());
    }
    if let Ok(events) = serde_json::from_str::<Vec<PebbleEvent>>(trimmed) {
        return Ok(events);
    }
    let payload: EventsPayload =
        serde_json::from_str(trimmed).map_err(|e| format!("parse device events: {}", e))?;
    if let Some(expected) = expected_session_id {
        if !payload.session_id.trim().is_empty() && payload.session_id.trim() != expected {
            return Err(format!(
                "device events session mismatch: expected {}, got {}",
                expected, payload.session_id
            ));
        }
    }
    Ok(payload.events)
}

fn polling_base_url() -> Option<String> {
    match CONNECTION.lock() {
        Ok(runtime) => {
            if runtime.enabled {
                Some(runtime.base_url.clone())
            } else {
                None
            }
        }
        Err(_) => Some(DEFAULT_BASE_URL.to_string()),
    }
}

fn set_connecting_state(base_url: &str) {
    if let Ok(mut runtime) = CONNECTION.lock() {
        runtime.enabled = true;
        runtime.base_url = base_url.to_string();
        runtime.state = DeviceConnectionState::Connecting {
            ip: ip_label(base_url),
        };
    }
}

fn set_connected_state(base_url: &str, status: &DeviceStatus) {
    if let Ok(mut runtime) = CONNECTION.lock() {
        runtime.enabled = true;
        runtime.base_url = base_url.to_string();
        runtime.state = DeviceConnectionState::Connected {
            device_id: status.device_id.clone(),
            ip: ip_label(base_url),
            last_seen_ms: status.last_seen_ms,
        };
    }
}

fn set_disconnected_state() {
    if let Ok(mut runtime) = CONNECTION.lock() {
        runtime.state = DeviceConnectionState::Disconnected;
    }
}

fn offline_status(error: String) -> DeviceStatus {
    DeviceStatus {
        device_id: String::new(),
        session_id: String::new(),
        privacy_audio: "unknown".to_string(),
        recording_state: "offline".to_string(),
        audio_active: false,
        sample_rate: 0,
        bits: 0,
        channels: 0,
        audio_chunk_count: 0,
        audio_bytes_total: 0,
        last_audio_error: String::new(),
        battery: BatteryInfo::default(),
        storage: StorageInfo {
            status: error,
            free_bytes: None,
            total_bytes: None,
        },
        wifi: WifiInfo::default(),
        ble: BleInfo::default(),
        firmware: FirmwareInfo::default(),
        online: false,
        last_seen_ms: now_ms(),
    }
}

fn normalize_base_url(value: &str) -> String {
    let trimmed = value.trim().trim_end_matches('/');
    let candidate = if trimmed.is_empty() {
        DEFAULT_BASE_URL
    } else {
        trimmed
    };

    if candidate.starts_with("http://") || candidate.starts_with("https://") {
        candidate.to_string()
    } else {
        format!("http://{}", candidate)
    }
}

fn ip_label(base_url: &str) -> String {
    base_url
        .trim_start_matches("http://")
        .trim_start_matches("https://")
        .to_string()
}

fn validate_audio_chunk_file(value: &str) -> Result<String, String> {
    let file_name = super::paths::validate_storage_segment("audio chunk file", value)?;
    if !file_name.starts_with("chunk_") || !file_name.ends_with(".raw") {
        return Err(format!(
            "audio chunk file is not a raw chunk: {}",
            file_name
        ));
    }
    Ok(file_name)
}

fn now_ms() -> u64 {
    match SystemTime::now().duration_since(UNIX_EPOCH) {
        Ok(duration) => duration.as_millis().min(u128::from(u64::MAX)) as u64,
        Err(_) => 0,
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    use std::io::{Read, Write};
    use std::net::TcpListener;
    use std::thread;
    use tempfile::TempDir;

    #[test]
    fn parse_status_marks_live_status_online() {
        let body = r#"{
            "device_id":"pebble-d1-dev-001",
            "session_id":"boot-123",
            "privacy_audio":"enabled",
            "recording_state":"recording",
            "audio_active":true,
            "sample_rate":16000,
            "bits":32,
            "channels":1,
            "audio_chunk_count":2,
            "audio_bytes_total":8192,
            "last_audio_error":"",
            "battery":{"adc_raw":2048,"vbat":3.75,"percent":50},
            "storage":{"status":"ready"},
            "wifi":{
                "mode":"sta",
                "status":"sta_connected",
                "ip":"192.168.1.42",
                "sta_ip":"192.168.1.42",
                "ap_ip":"",
                "mdns":"cozmio-pebble",
                "sta_connected":true,
                "mdns_active":true,
                "rssi":-47
            }
        }"#;

        let status = parse_device_status_json(body).expect("status parses");
        assert_eq!(status.device_id, "pebble-d1-dev-001");
        assert_eq!(status.session_id, "boot-123");
        assert_eq!(status.privacy_audio, "enabled");
        assert_eq!(status.recording_state, "recording");
        assert!(status.audio_active);
        assert_eq!(status.sample_rate, 16000);
        assert_eq!(status.bits, 32);
        assert_eq!(status.channels, 1);
        assert_eq!(status.audio_chunk_count, 2);
        assert_eq!(status.audio_bytes_total, 8192);
        assert_eq!(status.last_audio_error, "");
        assert_eq!(status.battery.percent, 50);
        assert_eq!(status.wifi.mode, "sta");
        assert_eq!(status.wifi.status, "sta_connected");
        assert_eq!(status.wifi.sta_ip, "192.168.1.42");
        assert!(status.wifi.sta_connected);
        assert!(status.wifi.mdns_active);
        assert!(status.online);
        assert!(status.last_seen_ms > 0);
    }

    #[test]
    fn parse_status_defaults_audio_fields_for_legacy_firmware() {
        let body = r#"{
            "device_id":"pebble-d1-dev-001",
            "session_id":"boot-123",
            "privacy_audio":"enabled",
            "battery":{"percent":50},
            "storage":{"status":"ready"}
        }"#;

        let status = parse_device_status_json(body).expect("status parses");
        assert_eq!(status.recording_state, "");
        assert!(!status.audio_active);
        assert_eq!(status.sample_rate, 0);
        assert_eq!(status.bits, 0);
        assert_eq!(status.channels, 0);
        assert_eq!(status.audio_chunk_count, 0);
        assert_eq!(status.audio_bytes_total, 0);
        assert_eq!(status.last_audio_error, "");
    }

    #[test]
    fn parse_events_accepts_array_and_wrapped_payload() {
        let array = r#"[{"event_type":"mark_pressed","ts_ms":1}]"#;
        let wrapped =
            r#"{"session_id":"boot-123","events":[{"event_type":"battery_status","ts_ms":2}]}"#;

        assert_eq!(parse_device_events_json(array).expect("array").len(), 1);
        assert_eq!(parse_device_events_json(wrapped).expect("wrapped").len(), 1);
    }

    #[test]
    fn parse_wrapped_events_rejects_mismatched_session() {
        let wrapped = r#"{"session_id":"other-session","events":[{"event_type":"battery_status","ts_ms":2}]}"#;
        let err = parse_device_events_json_for_session(wrapped, Some("boot-123")).unwrap_err();
        assert!(err.contains("device events session mismatch"));
    }

    #[test]
    fn parse_sessions_accepts_array_and_wrapped_payload() {
        let array = r#"[{"session_id":"boot-1","device_id":"pebble-d1-dev-001"}]"#;
        let wrapped = r#"{"sessions":[{"session_id":"boot-2","event_count":3}]}"#;

        assert_eq!(parse_device_sessions_json(array).expect("array").len(), 1);
        assert_eq!(
            parse_device_sessions_json(wrapped)
                .expect("wrapped")
                .first()
                .and_then(|session| session.event_count),
            Some(3)
        );
    }

    #[test]
    fn parse_audio_manifest_accepts_wrapped_json_and_jsonl() {
        let wrapped = r#"{"session_id":"boot-123","chunks":[{"chunk_id":0,"file":"chunk_0000.raw","start_frame":0,"end_frame":1,"start_ts_ms":1,"end_ts_ms":2,"sample_rate":16000,"bits":32,"channels":1,"byte_size":4096,"cumulative_bytes":4096,"duration_ms":10,"crc32":"8570e973"}]}"#;
        let jsonl = r#"{"chunk_id":1,"file":"chunk_0001.raw","start_frame":2,"end_frame":3,"start_ts_ms":3,"end_ts_ms":4,"sample_rate":16000,"bits":32,"channels":1,"byte_size":2048,"crc32":"3f6d63bb"}"#;

        let wrapped_chunks =
            parse_device_audio_manifest_json(wrapped, Some("boot-123")).expect("wrapped");
        let jsonl_chunks = parse_device_audio_manifest_json(jsonl, None).expect("jsonl");

        assert_eq!(wrapped_chunks.len(), 1);
        assert_eq!(wrapped_chunks[0].file, "chunk_0000.raw");
        assert_eq!(wrapped_chunks[0].byte_size, Some(4096));
        assert_eq!(wrapped_chunks[0].cumulative_bytes, Some(4096));
        assert_eq!(wrapped_chunks[0].duration_ms, Some(10));
        assert_eq!(wrapped_chunks[0].crc32.as_deref(), Some("8570e973"));
        assert_eq!(jsonl_chunks.len(), 1);
        assert_eq!(jsonl_chunks[0].file, "chunk_0001.raw");
        assert_eq!(jsonl_chunks[0].byte_size, Some(2048));
        assert_eq!(jsonl_chunks[0].cumulative_bytes, None);
        assert_eq!(jsonl_chunks[0].duration_ms, None);
        assert_eq!(jsonl_chunks[0].crc32.as_deref(), Some("3f6d63bb"));
    }

    #[test]
    fn parse_audio_manifest_rejects_mismatched_session() {
        let wrapped = r#"{"session_id":"other-session","chunks":[{"chunk_id":0,"file":"chunk_0000.raw","start_frame":0,"end_frame":1,"start_ts_ms":1,"end_ts_ms":2,"sample_rate":16000,"bits":32,"channels":1}]}"#;
        let err = parse_device_audio_manifest_json(wrapped, Some("boot-123")).unwrap_err();
        assert!(err.contains("device audio manifest session mismatch"));
    }

    #[tokio::test]
    async fn fetch_and_import_mock_device_session_round_trip() {
        let (base_url, server) = spawn_fixture_server();

        let status = poll_device_status(&base_url).await.expect("status");
        assert_eq!(status.device_id, "pebble-d1-dev-001");
        assert_eq!(status.recording_state, "recording");
        assert!(status.audio_active);
        assert_eq!(status.audio_chunk_count, 1);
        assert_eq!(status.audio_bytes_total, 4);

        let sessions = fetch_device_sessions(&base_url).await.expect("sessions");
        assert_eq!(sessions.len(), 1);
        assert_eq!(sessions[0].session_id, "boot-123");

        let events = fetch_device_events(&base_url, "boot-123")
            .await
            .expect("events");
        assert_eq!(events.len(), 2);

        let tmp = TempDir::new().unwrap();
        let result = super::super::import::import_events_for_session(
            tmp.path(),
            &sessions[0].device_id,
            &sessions[0].session_id,
            events,
        )
        .expect("import");
        let read_back = super::super::import::parse_events_jsonl(std::path::Path::new(
            &result.events_jsonl_path,
        ))
        .expect("read back");
        assert_eq!(read_back.len(), 2);
        assert_eq!(read_back[0].session_id.as_deref(), Some("boot-123"));

        let manifest = fetch_device_audio_manifest(&base_url, "boot-123")
            .await
            .expect("manifest");
        assert_eq!(manifest.len(), 1);
        let chunk = fetch_device_audio_chunk(&base_url, "boot-123", &manifest[0].file)
            .await
            .expect("chunk");
        let (chunk_count, bytes_total, manifest_path) =
            super::super::import::import_audio_from_device(
                tmp.path(),
                &sessions[0].device_id,
                &sessions[0].session_id,
                &manifest,
                vec![(manifest[0].file.clone(), chunk)],
            )
            .expect("audio import");
        assert_eq!(chunk_count, 1);
        assert_eq!(bytes_total, 4);
        assert!(std::path::Path::new(&manifest_path).exists());
        assert!(super::super::paths::audio_chunk_path(
            tmp.path(),
            &sessions[0].device_id,
            &sessions[0].session_id,
            0
        )
        .exists());

        server.join().unwrap();
    }

    fn spawn_fixture_server() -> (String, thread::JoinHandle<()>) {
        let listener = TcpListener::bind("127.0.0.1:0").expect("bind fixture server");
        let addr = listener.local_addr().expect("fixture server address");
        let handle = thread::spawn(move || {
            for _ in 0..5 {
                let (mut stream, _) = listener.accept().expect("accept fixture request");
                let mut buffer = [0_u8; 2048];
                let count = stream.read(&mut buffer).expect("read fixture request");
                let request = String::from_utf8_lossy(&buffer[..count]);
                let path = request
                    .lines()
                    .next()
                    .and_then(|line| line.split_whitespace().nth(1))
                    .unwrap_or("/");
                let body = match path {
                    "/status" => {
                        r#"{"device_id":"pebble-d1-dev-001","session_id":"boot-123","privacy_audio":"enabled","recording_state":"recording","audio_active":true,"sample_rate":16000,"bits":32,"channels":1,"audio_chunk_count":1,"audio_bytes_total":4,"last_audio_error":"","battery":{"percent":78},"storage":{"status":"ready"}}"#
                    }
                    "/sessions" => {
                        r#"{"sessions":[{"device_id":"pebble-d1-dev-001","session_id":"boot-123","event_count":2}]}"#
                    }
                    "/sessions/boot-123/events" => {
                        r#"{"session_id":"boot-123","events":[{"event_type":"session_started","ts_ms":1},{"event_type":"mark_pressed","ts_ms":2}]}"#
                    }
                    "/sessions/boot-123/audio/manifest" => {
                        r#"{"session_id":"boot-123","chunks":[{"chunk_id":0,"file":"chunk_0000.raw","start_frame":0,"end_frame":1,"start_ts_ms":1,"end_ts_ms":2,"sample_rate":16000,"bits":32,"channels":1,"byte_size":4,"cumulative_bytes":4,"duration_ms":1,"crc32":"8570e973"}]}"#
                    }
                    "/sessions/boot-123/audio/chunk_0000.raw" => "raw!",
                    _ => r#"{"error":"not_found"}"#,
                };
                let status = if body.contains("not_found") {
                    "404 Not Found"
                } else {
                    "200 OK"
                };
                let response = format!(
                    "HTTP/1.1 {}\r\nContent-Type: application/json\r\nContent-Length: {}\r\nConnection: close\r\n\r\n{}",
                    status,
                    body.len(),
                    body
                );
                stream
                    .write_all(response.as_bytes())
                    .expect("write fixture response");
            }
        });
        (format!("http://{}", addr), handle)
    }
}
