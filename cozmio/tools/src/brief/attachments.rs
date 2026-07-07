//! Shared attachment validation + resolution for the Brief tool.
//!
//! Validation is synchronous and local (stat each path). Resolution
//! stat-then-upload is split: stat is local and fast, upload is network
//! and slow. The upload step is stubbed with `todo!()` until the HTTP
//! multipart client is wired in.

use std::fs;
use std::path::Path;

use serde::Serialize;

use super::super::path_validation::expand_tilde_to_data_dir;
use super::super::{ToolContext, ToolError};

/// Image extensions recognized by the attachment resolver.
const IMAGE_EXTENSIONS: &[&str] = &["png", "jpg", "jpeg", "gif", "webp", "bmp", "svg"];

/// Metadata for a single resolved attachment.
#[derive(Debug, Clone, Serialize)]
pub struct ResolvedAttachment {
    pub path: String,
    pub size: u64,
    pub is_image: bool,
    #[serde(skip_serializing_if = "Option::is_none")]
    pub file_uuid: Option<String>,
}

/// Validate that every path in `raw_paths` points to an existing regular
/// file. Returns `Ok(())` on success, or a `ToolError` describing the
/// first problem found.
pub fn validate_attachment_paths(ctx: &ToolContext, raw_paths: &[String]) -> Result<(), ToolError> {
    for raw in raw_paths {
        let full_path = expand_tilde_to_data_dir(ctx, raw);
        let metadata = match fs::metadata(&full_path) {
            Ok(m) => m,
            Err(e) => {
                return match e.kind() {
                    std::io::ErrorKind::NotFound => Err(ToolError::new(
                        "not_found",
                        format!(
                            "Attachment \"{}\" does not exist. Current working directory: {}.",
                            raw,
                            ctx.data_dir.display()
                        ),
                    )),
                    std::io::ErrorKind::PermissionDenied => Err(ToolError::new(
                        "permission_denied",
                        format!(
                            "Attachment \"{}\" is not accessible (permission denied).",
                            raw
                        ),
                    )),
                    _ => Err(ToolError::new(
                        "stat_failed",
                        format!("Cannot stat attachment \"{}\": {}", raw, e),
                    )),
                };
            }
        };
        if !metadata.is_file() {
            return Err(ToolError::new(
                "invalid_argument",
                format!("Attachment \"{}\" is not a regular file.", raw),
            ));
        }
    }
    Ok(())
}

/// Check whether a file path has an image extension.
fn is_image_path(path: &Path) -> bool {
    path.extension()
        .and_then(|ext| ext.to_str())
        .map(|ext| IMAGE_EXTENSIONS.contains(&ext.to_ascii_lowercase().as_str()))
        .unwrap_or(false)
}

/// Resolve raw attachment paths into `ResolvedAttachment` structs by
/// stat-ing each file. The upload step (bridge mode) is stubbed with
/// `todo!()` until the HTTP multipart client is wired in.
///
/// Stat is serial (local, fast) to keep ordering deterministic. Upload
/// would be parallel (network, slow) but is deferred.
pub fn resolve_attachments(
    ctx: &ToolContext,
    raw_paths: &[String],
) -> Result<Vec<ResolvedAttachment>, ToolError> {
    let mut stated: Vec<ResolvedAttachment> = Vec::with_capacity(raw_paths.len());
    for raw in raw_paths {
        let full_path = expand_tilde_to_data_dir(ctx, raw);
        // Single stat — we need size, so this is the operation, not a guard.
        // validate_attachment_paths ran before us, but the file could have
        // moved since (TOCTOU); if it did, let the error propagate so the
        // model sees it.
        let metadata = fs::metadata(&full_path).map_err(|e| match e.kind() {
            std::io::ErrorKind::NotFound => ToolError::new(
                "not_found",
                format!("Attachment \"{}\" disappeared after validation.", raw),
            ),
            std::io::ErrorKind::PermissionDenied => ToolError::new(
                "permission_denied",
                format!("Attachment \"{}\" became inaccessible.", raw),
            ),
            _ => ToolError::new("stat_failed", format!("Cannot stat \"{}\": {}", raw, e)),
        })?;
        stated.push(ResolvedAttachment {
            path: full_path.display().to_string(),
            size: metadata.len(),
            is_image: is_image_path(&full_path),
            file_uuid: None,
        });
    }

    // Bridge-mode upload: stub until the HTTP multipart client is wired in.
    // When implemented, this would upload each attachment in parallel and
    // fill in `file_uuid` on success, leaving the attachment struct intact
    // on failure (graceful degradation).
    if bridge_upload_enabled() {
        let _ = stated; // suppress unused warning
        todo!("bridge-mode attachment upload not yet implemented");
    }

    Ok(stated)
}

/// Check whether bridge-mode upload should be attempted.
/// Mirrors the TS logic: `replBridgeEnabled || CLAUDE_CODE_BRIEF_UPLOAD`.
fn bridge_upload_enabled() -> bool {
    std::env::var("CLAUDE_CODE_BRIEF_UPLOAD")
        .map(|v| v == "1" || v.eq_ignore_ascii_case("true"))
        .unwrap_or(false)
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn is_image_path_recognizes_common_formats() {
        assert!(is_image_path(Path::new("photo.png")));
        assert!(is_image_path(Path::new("photo.JPG")));
        assert!(is_image_path(Path::new("photo.jpeg")));
        assert!(is_image_path(Path::new("photo.gif")));
        assert!(is_image_path(Path::new("photo.webp")));
    }

    #[test]
    fn is_image_path_rejects_non_images() {
        assert!(!is_image_path(Path::new("doc.pdf")));
        assert!(!is_image_path(Path::new("data.csv")));
        assert!(!is_image_path(Path::new("noext")));
    }

    #[test]
    fn validate_rejects_missing_file() {
        let tmp = tempfile::tempdir().unwrap();
        let ctx = ToolContext::new(tmp.path().to_path_buf());
        let result = validate_attachment_paths(&ctx, &["nonexistent.txt".to_string()]);
        assert!(result.is_err());
        assert_eq!(result.unwrap_err().error_kind, "not_found");
    }

    #[test]
    fn validate_accepts_existing_file() {
        let tmp = tempfile::tempdir().unwrap();
        let file = tmp.path().join("test.txt");
        fs::write(&file, "hello").unwrap();
        let ctx = ToolContext::new(tmp.path().to_path_buf());
        let result = validate_attachment_paths(&ctx, &[file.display().to_string()]);
        assert!(result.is_ok());
    }

    #[test]
    fn validate_rejects_directory() {
        let tmp = tempfile::tempdir().unwrap();
        let dir = tmp.path().join("subdir");
        fs::create_dir_all(&dir).unwrap();
        let ctx = ToolContext::new(tmp.path().to_path_buf());
        let result = validate_attachment_paths(&ctx, &[dir.display().to_string()]);
        assert!(result.is_err());
        assert_eq!(result.unwrap_err().error_kind, "invalid_argument");
    }
}
