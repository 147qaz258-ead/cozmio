/// Error message helper.
/// TODO: migrate from src-tauri/src/utils/errors.rs

pub fn error_message(e: &dyn std::error::Error) -> String {
    format!("{}", e)
}
