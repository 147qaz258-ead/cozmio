use serde::{Deserialize, Serialize};

/// Schema for a single event line from a Pebble D1 session.
#[derive(Debug, Clone, Serialize, Deserialize, Default)]
pub struct PebbleEvent {
    pub schema: Option<String>,
    pub device_id: Option<String>,
    pub session_id: Option<String>,
    pub seq: Option<u64>,
    pub ts_ms: Option<u64>,
    pub event_type: Option<String>,
    // Audio fields
    pub frame: Option<u64>,
    pub peak: Option<i64>,
    pub rms: Option<f64>,
    pub chunk_id: Option<u64>,
    pub file: Option<String>,
    pub start_frame: Option<u64>,
    pub end_frame: Option<u64>,
    pub start_ts_ms: Option<u64>,
    pub end_ts_ms: Option<u64>,
    pub sample_rate: Option<u32>,
    pub bits: Option<u32>,
    pub channels: Option<u32>,
    pub byte_size: Option<u64>,
    pub cumulative_bytes: Option<u64>,
    pub duration_ms: Option<u64>,
    pub crc32: Option<String>,
    // Battery fields
    pub adc_raw: Option<i64>,
    pub vbat: Option<f64>,
    pub percent_bucket: Option<i64>,
    pub charging: Option<bool>,
    pub full: Option<bool>,
    // Storage fields
    pub status: Option<String>,
    // HID fields
    pub action: Option<String>,
}

/// Result of syncing a Pebble session.
#[derive(Debug, Clone, Serialize)]
pub struct PebbleSyncResult {
    pub device_id: String,
    pub session_id: String,
    pub events_count: usize,
    pub audio_chunk_count: usize,
    pub audio_bytes_total: u64,
    pub audio_manifest_path: Option<String>,
    pub audio_status: String,
    pub timeline_path: String,
    pub events_jsonl_path: String,
    pub source_hash: String,
}

/// Progress event emitted while syncing from a live Pebble HTTP endpoint.
#[derive(Debug, Clone, Serialize)]
pub struct PebbleSyncProgress {
    pub session_id: String,
    pub status: String,
    pub events_count: usize,
    pub audio_chunk_count: usize,
    pub bytes_total: u64,
    pub message: String,
}

/// Summary of a synced Pebble session.
#[derive(Debug, Clone, Serialize, Deserialize)]
pub struct PebbleSessionSummary {
    pub device_id: String,
    pub session_id: String,
    pub events_count: usize,
    pub first_event_ts_ms: Option<u64>,
    pub last_event_ts_ms: Option<u64>,
    pub timeline_path: String,
}

/// Session metadata returned by the Pebble HTTP /sessions endpoint.
#[derive(Debug, Clone, Serialize, Deserialize, Default)]
pub struct PebbleDeviceSession {
    #[serde(default)]
    pub session_id: String,
    #[serde(default)]
    pub device_id: String,
    #[serde(default)]
    pub started_at_ms: Option<u64>,
    #[serde(default)]
    pub duration_ms: Option<u64>,
    #[serde(default)]
    pub event_count: Option<usize>,
    #[serde(default)]
    pub audio_chunk_count: Option<usize>,
    #[serde(default)]
    pub bytes_total: Option<u64>,
    #[serde(default)]
    pub storage_path: Option<String>,
}

/// Audio chunk metadata from audio_manifest.jsonl.
#[derive(Debug, Clone, Serialize, Deserialize)]
pub struct AudioChunkMeta {
    pub chunk_id: u64,
    pub file: String,
    pub start_frame: u64,
    pub end_frame: u64,
    pub start_ts_ms: u64,
    pub end_ts_ms: u64,
    pub sample_rate: u32,
    pub bits: u32,
    pub channels: u32,
    #[serde(default)]
    pub byte_size: Option<u64>,
    #[serde(default)]
    pub cumulative_bytes: Option<u64>,
    #[serde(default)]
    pub duration_ms: Option<u64>,
    #[serde(default)]
    pub crc32: Option<String>,
}

/// Battery status returned by the Pebble HTTP status endpoint.
#[derive(Debug, Clone, Serialize, Deserialize, Default)]
pub struct BatteryInfo {
    #[serde(default)]
    pub adc_raw: i64,
    #[serde(default)]
    pub vbat: f64,
    #[serde(default)]
    pub percent: i64,
    #[serde(default)]
    pub charging: bool,
}

/// Storage status returned by the Pebble HTTP status endpoint.
#[derive(Debug, Clone, Serialize, Deserialize, Default)]
pub struct StorageInfo {
    #[serde(default)]
    pub status: String,
    #[serde(default)]
    pub free_bytes: Option<u64>,
    #[serde(default)]
    pub total_bytes: Option<u64>,
}

/// Wi-Fi information returned by the Pebble HTTP status endpoint.
#[derive(Debug, Clone, Serialize, Deserialize, Default)]
pub struct WifiInfo {
    #[serde(default)]
    pub mode: String,
    #[serde(default)]
    pub ip: String,
    #[serde(default)]
    pub status: String,
    #[serde(default)]
    pub sta_ip: String,
    #[serde(default)]
    pub ap_ip: String,
    #[serde(default)]
    pub sta_ssid: String,
    #[serde(default)]
    pub ap_ssid: String,
    #[serde(default)]
    pub mdns: String,
    #[serde(default)]
    pub sta_configured: bool,
    #[serde(default)]
    pub sta_connected: bool,
    #[serde(default)]
    pub ap_active: bool,
    #[serde(default)]
    pub mdns_active: bool,
    #[serde(default)]
    pub rssi: i32,
}

/// BLE information returned by the Pebble HTTP status endpoint.
#[derive(Debug, Clone, Serialize, Deserialize, Default)]
pub struct BleInfo {
    #[serde(default)]
    pub demo_enabled: bool,
    #[serde(default)]
    pub connected: bool,
}

/// Firmware information returned by the Pebble HTTP status endpoint.
#[derive(Debug, Clone, Serialize, Deserialize, Default)]
pub struct FirmwareInfo {
    #[serde(default)]
    pub version: String,
}

/// Device status from the Pebble HTTP /status endpoint.
#[derive(Debug, Clone, Serialize, Deserialize)]
pub struct DeviceStatus {
    pub device_id: String,
    pub session_id: String,
    pub privacy_audio: String,
    #[serde(default)]
    pub recording_state: String,
    #[serde(default)]
    pub audio_active: bool,
    #[serde(default)]
    pub sample_rate: u32,
    #[serde(default)]
    pub bits: u32,
    #[serde(default)]
    pub channels: u32,
    #[serde(default)]
    pub audio_chunk_count: usize,
    #[serde(default)]
    pub audio_bytes_total: u64,
    #[serde(default)]
    pub last_audio_error: String,
    pub battery: BatteryInfo,
    pub storage: StorageInfo,
    pub wifi: WifiInfo,
    pub ble: BleInfo,
    pub firmware: FirmwareInfo,
    pub online: bool,
    pub last_seen_ms: u64,
}

/// Current desktop-side connection state for the Pebble panel.
#[derive(Debug, Clone, Serialize)]
#[serde(tag = "state", rename_all = "snake_case")]
pub enum DeviceConnectionState {
    Disconnected,
    Connecting {
        ip: String,
    },
    Connected {
        device_id: String,
        ip: String,
        last_seen_ms: u64,
    },
}
