//! Shared infrastructure for classifier-based permission systems.
//!
//! Provides common types and utilities used by both:
//! - `bash_classifier` (semantic Bash command matching)
//! - `yolo_classifier` (YOLO mode security classification)

use serde::de::DeserializeOwned;

// ---------------------------------------------------------------------------
// Placeholder type for Anthropic SDK message content blocks
// ---------------------------------------------------------------------------

/// A single content block from a model response.
///
/// Mirrors the Anthropic SDK `BetaContentBlock` discriminated union.
/// Only the `ToolUse` variant is needed for classifier extraction.
#[derive(Debug, Clone)]
pub enum ContentBlock {
    /// A tool-use block returned by the model.
    ToolUse {
        name: String,
        input: serde_json::Value,
    },
    /// Any other content block type (text, thinking, etc.).
    Other,
}

// ---------------------------------------------------------------------------
// Tool-use extraction
// ---------------------------------------------------------------------------

/// Extract a tool-use block from message content by tool name.
///
/// Returns `Some((name, input))` if a matching block is found,
/// or `None` if no tool-use block with the given name exists.
pub fn extract_tool_use_block(
    content: &[ContentBlock],
    tool_name: &str,
) -> Option<(String, serde_json::Value)> {
    for block in content {
        match block {
            ContentBlock::ToolUse { name, input } if name == tool_name => {
                return Some((name.clone(), input.clone()));
            }
            _ => continue,
        }
    }
    None
}

// ---------------------------------------------------------------------------
// Classifier response parsing
// ---------------------------------------------------------------------------

/// Parse and validate a classifier response from a tool-use block's input.
///
/// Attempts to deserialize the `input` JSON value into the target type `T`.
/// Returns `None` if deserialization fails (invalid shape, missing fields, etc.).
pub fn parse_classifier_response<T: DeserializeOwned>(input: &serde_json::Value) -> Option<T> {
    serde_json::from_value::<T>(input.clone()).ok()
}

// ---------------------------------------------------------------------------
// ClassifierShared struct (module-level facade, re-exported by mod.rs)
// ---------------------------------------------------------------------------

/// Facade struct re-exported as `ClassifierShared` from the permissions module.
///
/// Groups the static helper functions into a namespace matching the original
/// TypeScript module shape so that `pub use classifier_shared::ClassifierShared`
/// in `mod.rs` compiles.
pub struct ClassifierShared;

impl ClassifierShared {
    /// Extract a tool-use block from message content by tool name.
    pub fn extract_tool_use_block(
        content: &[ContentBlock],
        tool_name: &str,
    ) -> Option<(String, serde_json::Value)> {
        extract_tool_use_block(content, tool_name)
    }

    /// Parse and validate a classifier response from a tool-use block's input.
    pub fn parse_classifier_response<T: DeserializeOwned>(input: &serde_json::Value) -> Option<T> {
        parse_classifier_response(input)
    }
}
