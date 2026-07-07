//! Current working directory utilities.

/// Get the current working directory.
/// Falls back to "." if the CWD cannot be determined.
pub fn get_cwd() -> std::path::PathBuf {
    std::env::current_dir().unwrap_or_else(|_| std::path::PathBuf::from("."))
}
