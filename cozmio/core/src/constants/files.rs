//! Binary file detection constants and utilities.
//!
//! Adapted from Claude Code's files.ts. Provides extension-based
//! and content-based binary detection.

use once_cell::sync::Lazy;
use std::collections::HashSet;

/// Binary file extensions to skip for text-based operations.
pub static BINARY_EXTENSIONS: Lazy<HashSet<&'static str>> = Lazy::new(|| {
    let exts: &[&str] = &[
        // Images
        ".png", ".jpg", ".jpeg", ".gif", ".bmp", ".ico", ".webp", ".tiff", ".tif",
        // Videos
        ".mp4", ".mov", ".avi", ".mkv", ".webm", ".wmv", ".flv", ".m4v", ".mpeg", ".mpg",
        // Audio
        ".mp3", ".wav", ".ogg", ".flac", ".aac", ".m4a", ".wma", ".aiff", ".opus",
        // Archives
        ".zip", ".tar", ".gz", ".bz2", ".7z", ".rar", ".xz", ".z", ".tgz", ".iso",
        // Executables/binaries
        ".exe", ".dll", ".so", ".dylib", ".bin", ".o", ".a", ".obj", ".lib", ".app", ".msi", ".deb",
        ".rpm", // Documents
        ".pdf", ".doc", ".docx", ".xls", ".xlsx", ".ppt", ".pptx", ".odt", ".ods", ".odp",
        // Fonts
        ".ttf", ".otf", ".woff", ".woff2", ".eot", // Bytecode / VM artifacts
        ".pyc", ".pyo", ".class", ".jar", ".war", ".ear", ".node", ".wasm", ".rlib",
        // Database files
        ".sqlite", ".sqlite3", ".db", ".mdb", ".idx", // Design / 3D
        ".psd", ".ai", ".eps", ".sketch", ".fig", ".xd", ".blend", ".3ds", ".max",
        // Flash
        ".swf", ".fla", // Lock/profiling data
        ".lockb", ".dat", ".data",
    ];
    let mut s = HashSet::new();
    for ext in exts {
        s.insert(*ext);
    }
    s
});

/// Check if a file path has a binary extension.
pub fn has_binary_extension(file_path: &str) -> bool {
    let ext = file_path.rfind('.').map(|i| &file_path[i..]).unwrap_or("");
    BINARY_EXTENSIONS.contains(ext.to_ascii_lowercase().as_str())
}

/// Number of bytes to read for binary content detection.
const BINARY_CHECK_SIZE: usize = 8192;

/// Check if a buffer contains binary content by looking for null bytes
/// or a high proportion of non-printable characters.
pub fn is_binary_content(buffer: &[u8]) -> bool {
    let check_size = buffer.len().min(BINARY_CHECK_SIZE);

    let mut non_printable = 0usize;
    for &byte in &buffer[..check_size] {
        // Null byte is a strong indicator of binary
        if byte == 0 {
            return true;
        }
        // Count non-printable, non-whitespace bytes
        // Printable ASCII is 32-126, plus common whitespace (9, 10, 13)
        if byte < 32 && byte != 9 && byte != 10 && byte != 13 {
            non_printable += 1;
        }
    }

    // If more than 10% non-printable, likely binary
    if check_size > 0 {
        (non_printable as f64 / check_size as f64) > 0.1
    } else {
        false
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn detects_binary_extensions() {
        assert!(has_binary_extension("image.png"));
        assert!(has_binary_extension("archive.zip"));
        assert!(has_binary_extension("binary.exe"));
        assert!(has_binary_extension("data.sqlite3"));
    }

    #[test]
    fn allows_text_extensions() {
        assert!(!has_binary_extension("main.rs"));
        assert!(!has_binary_extension("config.toml"));
        assert!(!has_binary_extension("README.md"));
        assert!(!has_binary_extension("app.ts"));
    }

    #[test]
    fn null_byte_is_binary() {
        assert!(is_binary_content(b"hello\x00world"));
    }

    #[test]
    fn text_is_not_binary() {
        assert!(!is_binary_content(b"Hello, world!\nLine two."));
    }

    #[test]
    fn empty_buffer_is_not_binary() {
        assert!(!is_binary_content(b""));
    }
}
