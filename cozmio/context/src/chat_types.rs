//! Chat message types used by the context crate.
//!
//! These are local to this crate because `cozmio_context` cannot depend on
//! `cozmio_recall` (which depends on `cozmio_context`, creating a cycle).
//! The struct-based `ChatMessage` here matches the shape from
//! `recall/src/provider.rs` so that code migrated from `src-tauri` compiles
//! without changes.

use serde::{Deserialize, Serialize};

/// A single chat message with a string role field.
///
/// This is the struct-based format used by the model client and budget
/// measurement code (as opposed to the enum-based `ChatMessage` in
/// `cozmio_recall::lib`).
#[derive(Debug, Clone, Serialize, Deserialize)]
pub struct ChatMessage {
    pub role: String,
    pub content: String,
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub thinking: Option<String>,
    #[serde(skip_serializing_if = "Option::is_none")]
    pub tool_calls: Option<Vec<serde_json::Value>>,
    #[serde(skip_serializing_if = "Option::is_none")]
    pub images: Option<Vec<String>>,
}
