#![allow(unused, dead_code, non_snake_case)]
//! Small helpers factored out of `checkPermissionsAndCallTool`.
//!
//! Translated from claude-code `toolExecution.ts` (buildSchemaNotSentHint,
//! getNextImagePasteId).

use serde_json::Value;

// ---------------------------------------------------------------------------
// Schema-not-sent hint
// ---------------------------------------------------------------------------

/// Build a hint string for when a deferred tool's schema was not sent to the
/// API. Returns `None` if the tool is not deferred, tool search is disabled,
/// or the tool was already discovered.
pub fn build_schema_not_sent_hint(
    _tool_name: &str,
    _messages: &[Value],
    _tools: &[Value],
    _is_tool_search_enabled: bool,
    _is_tool_search_available: bool,
    _is_deferred_tool: bool,
    _discovered_names: &std::collections::HashSet<String>,
) -> Option<String> {
    if !_is_tool_search_enabled {
        return None;
    }
    if !_is_tool_search_available {
        return None;
    }
    if !_is_deferred_tool {
        return None;
    }
    if _discovered_names.contains(_tool_name) {
        return None;
    }

    Some(format!(
        "\n\nThis tool's schema was not sent to the API -- it was not in the \
         discovered-tool set derived from message history. \
         Without the schema in your prompt, typed parameters (arrays, numbers, \
         booleans) get emitted as strings and the client-side parser rejects them. \
         Load the tool first: call tool_search with query \"select:{}\", then \
         retry this call.",
        _tool_name
    ))
}

// ---------------------------------------------------------------------------
// Image paste ID allocation
// ---------------------------------------------------------------------------

/// Compute the next sequential image-paste ID from the message list.
///
/// In the TS source this scans `message.imagePasteIds` on user messages.
/// Here we accept a `Vec<Value>` and look for the `imagePasteIds` field.
pub fn get_next_image_paste_id(messages: &[Value]) -> usize {
    let mut max_id: usize = 0;
    for msg in messages {
        if msg.get("type").and_then(|v| v.as_str()) == Some("user") {
            if let Some(ids) = msg.get("imagePasteIds").and_then(|v| v.as_array()) {
                for id in ids {
                    if let Some(n) = id.as_u64() {
                        if (n as usize) > max_id {
                            max_id = n as usize;
                        }
                    }
                }
            }
        }
    }
    max_id + 1
}

// ---------------------------------------------------------------------------
// Tool attribute extraction
// ---------------------------------------------------------------------------

/// Build a map of tool attributes for telemetry/OTel spans.
pub fn build_tool_attributes(
    tool_name: &str,
    processed_input: &Value,
) -> std::collections::HashMap<String, String> {
    let mut attrs = std::collections::HashMap::new();
    let input_obj = match processed_input.as_object() {
        Some(obj) => obj,
        None => return attrs,
    };

    match tool_name {
        cozmio_core::constants::tools::READ_TOOL_NAME => {
            if let Some(fp) = input_obj.get("file_path").and_then(|v| v.as_str()) {
                attrs.insert("file_path".to_string(), fp.to_string());
            }
        }
        cozmio_core::constants::tools::EDIT_TOOL_NAME
        | cozmio_core::constants::tools::WRITE_TOOL_NAME => {
            if let Some(fp) = input_obj.get("file_path").and_then(|v| v.as_str()) {
                attrs.insert("file_path".to_string(), fp.to_string());
            }
        }
        cozmio_core::constants::tools::BASH_TOOL_NAME => {
            if let Some(cmd) = input_obj.get("command").and_then(|v| v.as_str()) {
                attrs.insert("full_command".to_string(), cmd.to_string());
            }
        }
        _ => {}
    }
    attrs
}

// ---------------------------------------------------------------------------
// Input sanitization
// ---------------------------------------------------------------------------

/// Strip `_simulatedSedEdit` from model-provided Bash input.
///
/// Defense-in-depth: this field is internal-only -- it must only be injected
/// by the permission system after user approval.
pub fn strip_simulated_sed_edit(input: &mut Value) {
    if let Some(obj) = input.as_object_mut() {
        obj.remove("_simulatedSedEdit");
    }
}
