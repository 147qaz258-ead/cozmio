//! `get_screenshot` tool: capture the current screen and return as base64 image.
//!
//! RP-10: Restored to the model tool whitelist so the model can directly
//! see the screen. Returns `image_base64` (PNG) which the tool client
//! decodes into `image_bytes` for vision-capable models.

#![allow(deprecated)]

use once_cell::sync::Lazy;
use serde_json::Value;

use super::{ToolCapability, ToolContext, ToolDef, ToolError, ToolExecutionKind};

pub mod handler;
pub mod prompt;

/// Result returned by the get_screenshot tool.
#[derive(Debug, Clone, serde::Serialize)]
pub struct GetScreenshotResult {
    pub ok: bool,
    pub status: String,
    /// Base64-encoded PNG image of the screen.
    #[serde(skip_serializing_if = "Option::is_none")]
    pub image_base64: Option<String>,
    /// Width of the captured image in pixels.
    #[serde(skip_serializing_if = "Option::is_none")]
    pub width: Option<u32>,
    /// Height of the captured image in pixels.
    #[serde(skip_serializing_if = "Option::is_none")]
    pub height: Option<u32>,
    /// Error message if capture failed.
    #[serde(skip_serializing_if = "Option::is_none")]
    pub error: Option<String>,
}

/// Capture the current screen and return as base64 PNG.
pub fn tool_get_screenshot() -> Result<GetScreenshotResult, ToolError> {
    let captured = cozmio_core::Screenshot::capture(0)
        .map_err(|e| ToolError::new("capture_failed", format!("screenshot capture error: {e:?}")))?
        .ok_or_else(|| ToolError::new("unchanged", "screenshot unchanged since last capture"))?;

    // Decode the base64 PNG to get dimensions.
    use base64::Engine;
    let png_bytes = base64::engine::general_purpose::STANDARD
        .decode(&captured.image_base64)
        .map_err(|e| ToolError::new("decode_failed", format!("base64 decode: {e}")))?;

    let (width, height) =
        match image::io::Reader::new(std::io::Cursor::new(&png_bytes)).with_guessed_format() {
            Ok(reader) => match reader.into_dimensions() {
                Ok((w, h)) => (Some(w), Some(h)),
                Err(_) => (None, None),
            },
            Err(_) => (None, None),
        };

    Ok(GetScreenshotResult {
        ok: true,
        status: "ok".to_string(),
        image_base64: Some(captured.image_base64),
        width,
        height,
        error: None,
    })
}

pub struct GetScreenshotTool;

impl ToolDef for GetScreenshotTool {
    fn name(&self) -> &'static str {
        prompt::NAME
    }

    fn description(&self) -> &'static str {
        prompt::DESCRIPTION
    }

    fn spec(&self) -> &'static Lazy<Value> {
        &prompt::SPEC
    }

    fn execution(&self) -> ToolExecutionKind {
        ToolExecutionKind::Http
    }

    fn capability(&self) -> ToolCapability {
        ToolCapability::Read
    }

    fn is_concurrency_safe(&self) -> bool {
        true
    }

    fn execute(&self, _ctx: &ToolContext, _args: &Value) -> Result<Value, ToolError> {
        let result = tool_get_screenshot()?;
        serde_json::to_value(result).map_err(|e| ToolError::new("serialize_failed", e.to_string()))
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn get_screenshot_result_serializes() {
        let result = GetScreenshotResult {
            ok: true,
            status: "ok".to_string(),
            image_base64: Some("iVBORw0KGgo=".to_string()),
            width: Some(1920),
            height: Some(1080),
            error: None,
        };
        let json = serde_json::to_value(&result).unwrap();
        assert_eq!(json["ok"], true);
        assert_eq!(json["status"], "ok");
        assert!(json["image_base64"].is_string());
        assert_eq!(json["width"], 1920);
        assert_eq!(json["height"], 1080);
    }

    #[test]
    fn get_screenshot_result_skips_none_fields() {
        let result = GetScreenshotResult {
            ok: false,
            status: "error".to_string(),
            image_base64: None,
            width: None,
            height: None,
            error: Some("capture failed".to_string()),
        };
        let json = serde_json::to_value(&result).unwrap();
        assert!(!json.as_object().unwrap().contains_key("image_base64"));
        assert!(!json.as_object().unwrap().contains_key("width"));
        assert!(!json.as_object().unwrap().contains_key("height"));
        assert!(json["error"].is_string());
    }
}
