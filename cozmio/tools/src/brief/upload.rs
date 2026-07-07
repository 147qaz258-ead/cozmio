//! Upload BriefTool attachments to private_api so web viewers can preview them.
//!
//! When the repl bridge is active, attachment paths are meaningless to a web
//! viewer (they're on the agent's machine). We upload to
//! `/api/oauth/file_upload` and stash the returned `file_uuid` alongside
//! the path. Web resolves `file_uuid` → preview; desktop/local try path
//! first.
//!
//! Best-effort: any failure (no token, bridge off, network error, 4xx) logs
//! debug and returns `None`. The attachment still carries `{path, size,
//! isImage}`, so local-terminal and same-machine-desktop render unaffected.
//!
//! The actual HTTP upload is stubbed with `todo!()` until the multipart
//! client is wired in. Types and constants are defined here so the rest of
//! the tool can compile and the upload logic can be filled in later.

#![allow(dead_code)]

use std::path::Path;

/// Matches the private_api backend limit.
const MAX_UPLOAD_BYTES: u64 = 30 * 1024 * 1024;

/// Upload timeout in milliseconds.
const UPLOAD_TIMEOUT_MS: u64 = 30_000;

/// MIME types for image extensions the backend transcoder handles reliably.
/// SVG/BMP/ICO risk a 400; PDF routes to a different handler that skips
/// ORIGINAL. Dispatch viewers use `/preview` for images and `/contents` for
/// everything else, so images go `image/*` and the rest go `octet-stream`.
const MIME_BY_EXT: &[(&str, &str)] = &[
    (".png", "image/png"),
    (".jpg", "image/jpeg"),
    (".jpeg", "image/jpeg"),
    (".gif", "image/gif"),
    (".webp", "image/webp"),
];

/// Guess MIME type from file extension. Falls back to
/// `application/octet-stream`.
pub fn guess_mime_type(filename: &str) -> &'static str {
    let ext = Path::new(filename)
        .extension()
        .and_then(|e| e.to_str())
        .map(|e| format!(".{}", e.to_ascii_lowercase()))
        .unwrap_or_default();

    MIME_BY_EXT
        .iter()
        .find(|(e, _)| *e == ext)
        .map(|(_, mime)| *mime)
        .unwrap_or("application/octet-stream")
}

/// Context for a single upload attempt.
pub struct BriefUploadContext {
    pub repl_bridge_enabled: bool,
}

/// Upload a single attachment. Returns `file_uuid` on success, `None`
/// otherwise. Every early-return is intentional graceful degradation.
///
/// Stub: the actual HTTP multipart upload is not yet implemented.
/// When wired in, this function should:
/// 1. Check `repl_bridge_enabled` — return `None` if false.
/// 2. Check file size against `MAX_UPLOAD_BYTES` — return `None` if too large.
/// 3. Read the file content.
/// 4. Build a multipart body with the file and `guess_mime_type`.
/// 5. POST to `{base_url}/api/oauth/file_upload` with a Bearer token.
/// 6. Parse the response for `file_uuid`.
/// 7. Return `Some(file_uuid)` on success, `None` on any failure.
pub fn upload_brief_attachment(
    _full_path: &str,
    _size: u64,
    _ctx: &BriefUploadContext,
) -> Option<String> {
    todo!("bridge-mode attachment upload not yet implemented")
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn guess_mime_type_png() {
        assert_eq!(guess_mime_type("photo.png"), "image/png");
    }

    #[test]
    fn guess_mime_type_jpg() {
        assert_eq!(guess_mime_type("photo.jpg"), "image/jpeg");
    }

    #[test]
    fn guess_mime_type_jpeg() {
        assert_eq!(guess_mime_type("photo.jpeg"), "image/jpeg");
    }

    #[test]
    fn guess_mime_type_gif() {
        assert_eq!(guess_mime_type("anim.gif"), "image/gif");
    }

    #[test]
    fn guess_mime_type_webp() {
        assert_eq!(guess_mime_type("photo.webp"), "image/webp");
    }

    #[test]
    fn guess_mime_type_unknown_falls_back() {
        assert_eq!(guess_mime_type("doc.pdf"), "application/octet-stream");
    }

    #[test]
    fn guess_mime_type_no_extension() {
        assert_eq!(guess_mime_type("Makefile"), "application/octet-stream");
    }

    #[test]
    fn guess_mime_type_case_insensitive() {
        assert_eq!(guess_mime_type("photo.PNG"), "image/png");
        assert_eq!(guess_mime_type("photo.Jpg"), "image/jpeg");
    }
}
