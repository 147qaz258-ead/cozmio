//! Format dispatcher and count extraction for LSP results.

use serde_json::Value;

use super::formatters::*;
use super::schemas::{FormatCounts, LspOperation};

/// Dispatch formatting based on operation type, returning formatted string
/// and summary counts.
pub fn format_result(operation: LspOperation, result: &Value, cwd: &str) -> (String, FormatCounts) {
    let cwd_opt = Some(cwd);
    match operation {
        LspOperation::GoToDefinition | LspOperation::GoToImplementation => {
            let formatted = format_go_to_definition(result, cwd_opt);
            let (rc, fc) = count_locations(result);
            (
                formatted,
                FormatCounts {
                    result_count: rc,
                    file_count: fc,
                },
            )
        }
        LspOperation::FindReferences => {
            let formatted = format_find_references(result, cwd_opt);
            let (rc, fc) = count_locations(result);
            (
                formatted,
                FormatCounts {
                    result_count: rc,
                    file_count: fc,
                },
            )
        }
        LspOperation::Hover => {
            let has_result = !result.is_null();
            (
                format_hover(result, cwd_opt),
                FormatCounts {
                    result_count: if has_result { 1 } else { 0 },
                    file_count: if has_result { 1 } else { 0 },
                },
            )
        }
        LspOperation::DocumentSymbol => {
            let formatted = format_document_symbol(result, cwd_opt);
            let count = count_document_symbols(result);
            let fc = if count > 0 { 1 } else { 0 };
            (
                formatted,
                FormatCounts {
                    result_count: count,
                    file_count: fc,
                },
            )
        }
        LspOperation::WorkspaceSymbol => {
            let formatted = format_workspace_symbol(result, cwd_opt);
            let (rc, fc) = count_workspace_symbols(result);
            (
                formatted,
                FormatCounts {
                    result_count: rc,
                    file_count: fc,
                },
            )
        }
        LspOperation::PrepareCallHierarchy => {
            let formatted = format_prepare_call_hierarchy(result, cwd_opt);
            let (rc, fc) = count_call_hierarchy_items(result);
            (
                formatted,
                FormatCounts {
                    result_count: rc,
                    file_count: fc,
                },
            )
        }
        LspOperation::IncomingCalls => {
            let formatted = format_incoming_calls(result, cwd_opt);
            let (rc, fc) = count_directional_calls(result, "from");
            (
                formatted,
                FormatCounts {
                    result_count: rc,
                    file_count: fc,
                },
            )
        }
        LspOperation::OutgoingCalls => {
            let formatted = format_outgoing_calls(result, cwd_opt);
            let (rc, fc) = count_directional_calls(result, "to");
            (
                formatted,
                FormatCounts {
                    result_count: rc,
                    file_count: fc,
                },
            )
        }
    }
}

// ---------------------------------------------------------------------------
// Counting helpers
// ---------------------------------------------------------------------------

pub(crate) fn count_locations(result: &Value) -> (usize, usize) {
    let items: Vec<Value> = if result.is_array() {
        result
            .as_array()
            .map(|a| a.iter().map(to_location).collect())
            .unwrap_or_default()
    } else if !result.is_null() {
        vec![to_location(result)]
    } else {
        vec![]
    };
    let valid: Vec<&Value> = items.iter().filter(|l| l["uri"].is_string()).collect();
    let uris: std::collections::HashSet<&str> =
        valid.iter().filter_map(|l| l["uri"].as_str()).collect();
    (valid.len(), uris.len())
}

pub(crate) fn count_document_symbols(result: &Value) -> usize {
    result
        .as_array()
        .map(|arr| arr.iter().map(count_doc_sym_recursive).sum())
        .unwrap_or(0)
}

fn count_doc_sym_recursive(sym: &Value) -> usize {
    let child_count: usize = sym["children"]
        .as_array()
        .map(|ch| ch.iter().map(count_doc_sym_recursive).sum())
        .unwrap_or(0);
    1 + child_count
}

pub(crate) fn count_workspace_symbols(result: &Value) -> (usize, usize) {
    let valid: Vec<&Value> = result
        .as_array()
        .map(|arr| {
            arr.iter()
                .filter(|s| s["location"]["uri"].is_string())
                .collect()
        })
        .unwrap_or_default();
    let uris: std::collections::HashSet<&str> = valid
        .iter()
        .filter_map(|s| s["location"]["uri"].as_str())
        .collect();
    (valid.len(), uris.len())
}

pub(crate) fn count_call_hierarchy_items(result: &Value) -> (usize, usize) {
    static EMPTY: Vec<Value> = Vec::new();
    let items = result.as_array().unwrap_or(&EMPTY);
    let valid_uris: std::collections::HashSet<&str> =
        items.iter().filter_map(|i| i["uri"].as_str()).collect();
    (items.len(), valid_uris.len())
}

pub(crate) fn count_directional_calls(result: &Value, direction: &str) -> (usize, usize) {
    static EMPTY: Vec<Value> = Vec::new();
    let calls = result.as_array().unwrap_or(&EMPTY);
    let valid_uris: std::collections::HashSet<&str> = calls
        .iter()
        .filter_map(|c| c[direction]["uri"].as_str())
        .collect();
    (calls.len(), valid_uris.len())
}
