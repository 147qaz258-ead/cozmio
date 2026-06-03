use serde::{Deserialize, Serialize};

/// Schema for a single event line from a Pebble D1 session.
#[derive(Debug, Clone, Serialize, Deserialize)]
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
    pub timeline_path: String,
    pub events_jsonl_path: String,
    pub source_hash: String,
}

/// Summary of a synced Pebble session.
#[derive(Debug, Clone, Serialize)]
pub struct PebbleSessionSummary {
    pub device_id: String,
    pub session_id: String,
    pub events_count: usize,
    pub first_event_ts_ms: Option<u64>,
    pub last_event_ts_ms: Option<u64>,
    pub timeline_path: String,
}
