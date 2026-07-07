//! Minimal configuration types extracted from src-tauri for use in
//! library crates that must not depend on the Tauri runtime.
//!
//! The full `Config` and `load_effective_config` live in src-tauri.
//! This module only defines the subset needed by the perception crate.

use serde::{Deserialize, Serialize};

/// OCR configuration stub.
///
/// The canonical definition lives in `src-tauri::config::OcrConfig`.
/// This is a mirror so that `cozmio_perception` can reference the type
/// without pulling in the Tauri runtime. The src-tauri layer is
/// responsible for converting between the two if needed.
#[derive(Debug, Clone, Serialize, Deserialize)]
pub struct OcrConfig {
    /// Backend identifier (e.g. "paddle_gpu", "paddle_cpu_safe", "uia_winocr").
    #[serde(default = "default_ocr_backend_id")]
    pub backend_id: String,

    /// Device selector: "auto" (try GPU, fall back to CPU), "gpu:0", "cpu".
    #[serde(default = "default_ocr_device")]
    pub device: String,

    /// Detection side length limit in pixels.
    #[serde(default = "default_ocr_det_limit_side_len")]
    pub det_limit_side_len: u32,

    /// Confidence floor for world-memory writes.
    #[serde(default = "default_ocr_confidence_floor")]
    pub confidence_floor_for_world: f64,
}

fn default_ocr_backend_id() -> String {
    "uia_winocr".to_string()
}
fn default_ocr_device() -> String {
    "auto".to_string()
}
fn default_ocr_det_limit_side_len() -> u32 {
    1280
}
fn default_ocr_confidence_floor() -> f64 {
    0.5
}

impl Default for OcrConfig {
    fn default() -> Self {
        Self {
            backend_id: default_ocr_backend_id(),
            device: default_ocr_device(),
            det_limit_side_len: default_ocr_det_limit_side_len(),
            confidence_floor_for_world: default_ocr_confidence_floor(),
        }
    }
}
