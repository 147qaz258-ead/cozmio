//! Default values for every config field.

pub fn default_schema_version() -> u32 {
    1
}
pub fn default_data_root() -> String {
    "cozmio".to_string()
}
pub fn default_screen_root() -> String {
    "perception/screen".to_string()
}
pub fn default_memory_root() -> String {
    "memory".to_string()
}
pub fn default_world_root() -> String {
    "state/world".to_string()
}
pub fn default_sessions_root() -> String {
    "state/self/sessions".to_string()
}
pub fn default_archive_root() -> String {
    "output/audit/archive".to_string()
}
pub fn default_route_timeout_secs() -> u64 {
    600
}
pub fn default_ollama_endpoint() -> String {
    "http://127.0.0.1:11434".to_string()
}
pub fn default_vision_model() -> String {
    "qwen3-vl:4b".to_string()
}
pub fn default_true() -> bool {
    true
}
pub fn default_screenpipe_base_url() -> String {
    "http://localhost:3030".to_string()
}
pub fn default_screenpipe_content_type() -> String {
    "all".to_string()
}
pub fn default_screenpipe_import_limit() -> usize {
    20
}
pub fn default_poll_interval_secs() -> u64 {
    3
}
pub fn default_same_window_recheck_secs() -> u64 {
    15
}
pub fn default_desktop_pet_preset() -> String {
    "cozmio_pixel_bot".to_string()
}
pub fn default_desktop_pet_scale() -> f64 {
    1.0
}
pub fn default_desktop_pet_opacity() -> f64 {
    1.0
}
pub fn default_desktop_pet_dock_threshold_px() -> u32 {
    24
}
pub fn default_desktop_pet_bubble_duration_ms() -> u64 {
    3600
}
pub fn default_ocr_backend_id() -> String {
    "paddle_gpu".to_string()
}
pub fn default_ocr_device() -> String {
    "auto".to_string()
}
pub fn default_ocr_det_limit_side_len() -> u32 {
    1280
}
pub fn default_ocr_confidence_floor() -> f64 {
    0.5
}
pub fn default_memory_mode() -> String {
    "local".to_string()
}
pub fn default_skill_evolution_mode() -> String {
    "sidecar".to_string()
}
pub fn default_retention_fact_stream_days() -> u32 {
    7
}
pub fn default_retention_temp_files_days() -> u32 {
    3
}
pub fn default_retention_logs_days() -> u32 {
    30
}
pub fn default_log_level() -> String {
    "info".to_string()
}
pub fn default_log_file() -> String {
    "output/logs/cozmio.jsonl".to_string()
}
pub fn default_agent_query_endpoint() -> String {
    "http://127.0.0.1:8317".to_string()
}
pub fn default_agent_query_token_ref() -> String {
    "env:COZMIO_API_TOKEN".to_string()
}
pub fn default_world_current_file() -> String {
    "current.md".to_string()
}
