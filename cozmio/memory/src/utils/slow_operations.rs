/// Slow operation helpers.
/// TODO: migrate from src-tauri/src/utils/slow_operations.rs

/// Parse JSON string into a typed value, returning a descriptive error on failure.
pub fn json_parse<T: for<'de> serde::Deserialize<'de>>(input: &str) -> Result<T, String> {
    serde_json::from_str(input).map_err(|e| format!("JSON parse error: {}", e))
}
