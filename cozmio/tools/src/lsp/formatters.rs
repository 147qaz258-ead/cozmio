//! Formatting functions for LSP results.
//!
//! Each public function takes the raw JSON value returned by an LSP server
//! and produces a human-readable string for the model.

use std::collections::BTreeMap;

use serde_json::Value;

use super::schemas::symbol_kind_to_string;

// ---------------------------------------------------------------------------
// URI / path helpers
// ---------------------------------------------------------------------------

/// Format a URI as a relative path when possible.
/// Handles `file://` prefix, Windows drive-letter paths, and URI decoding.
pub fn format_uri(uri: &str, cwd: Option<&str>) -> String {
    let mut file_path = uri.trim_start_matches("file://");
    if file_path.starts_with('/') && file_path.len() > 2 && file_path.as_bytes()[2] == b':' {
        file_path = &file_path[1..];
    }
    let decoded = match urlencoding::decode(file_path) {
        Ok(s) => s.into_owned(),
        Err(_) => file_path.to_string(),
    };
    if let Some(cwd) = cwd {
        let cwd_path = std::path::Path::new(cwd);
        let abs_path = std::path::Path::new(&decoded);
        if let Ok(rel) = abs_path.strip_prefix(cwd_path) {
            let rel_str = rel.to_string_lossy().replace('\\', "/");
            if rel_str.len() < decoded.len() && !rel_str.starts_with("../../") {
                return rel_str;
            }
        }
    }
    decoded.replace('\\', "/")
}

fn format_location(loc: &Value, cwd: Option<&str>) -> String {
    let uri = loc["uri"].as_str().unwrap_or("<unknown>");
    let file_path = format_uri(uri, cwd);
    let line = loc["range"]["start"]["line"].as_u64().unwrap_or(0) + 1;
    let character = loc["range"]["start"]["character"].as_u64().unwrap_or(0) + 1;
    format!("{}:{}:{}", file_path, line, character)
}

fn location_link_to_location(item: &Value) -> Value {
    serde_json::json!({
        "uri": item["targetUri"],
        "range": item.get("targetSelectionRange").cloned()
            .filter(|r| !r.is_null())
            .or_else(|| item.get("targetRange").cloned())
            .unwrap_or(serde_json::json!({}))
    })
}

fn is_location_link(item: &Value) -> bool {
    item.get("targetUri").is_some()
}

/// Normalize Location or LocationLink to a Location-like Value.
pub fn to_location(item: &Value) -> Value {
    if is_location_link(item) {
        location_link_to_location(item)
    } else {
        item.clone()
    }
}

fn group_by_file_owned(items: Vec<Value>, cwd: Option<&str>) -> Vec<(String, Vec<Value>)> {
    let mut map: BTreeMap<String, Vec<Value>> = BTreeMap::new();
    for item in items {
        let uri = item
            .get("uri")
            .or_else(|| item.get("location").and_then(|l| l.get("uri")))
            .and_then(|v| v.as_str())
            .unwrap_or("");
        let file_path = format_uri(uri, cwd);
        map.entry(file_path).or_default().push(item);
    }
    map.into_iter().collect()
}

fn extract_markup_text(contents: &Value) -> String {
    if contents.is_array() {
        contents
            .as_array()
            .map(|arr| {
                arr.iter()
                    .map(|item| {
                        if item.is_string() {
                            item.as_str().unwrap_or("").to_string()
                        } else {
                            item["value"].as_str().unwrap_or("").to_string()
                        }
                    })
                    .collect::<Vec<_>>()
                    .join("\n\n")
            })
            .unwrap_or_default()
    } else if contents.is_string() {
        contents.as_str().unwrap_or("").to_string()
    } else if contents.get("kind").is_some() {
        contents["value"].as_str().unwrap_or("").to_string()
    } else {
        contents["value"].as_str().unwrap_or("").to_string()
    }
}

// ---------------------------------------------------------------------------
// Public format functions
// ---------------------------------------------------------------------------

/// Format goToDefinition / goToImplementation result.
pub fn format_go_to_definition(result: &Value, cwd: Option<&str>) -> String {
    let no_def = "No definition found. This may occur if the cursor is not on a symbol, \
        or if the definition is in an external library not indexed by the LSP server.";
    if result.is_null() {
        return no_def.to_string();
    }
    let locations: Vec<Value> = if result.is_array() {
        result
            .as_array()
            .map(|a| a.iter().map(to_location).collect())
            .unwrap_or_default()
    } else {
        vec![to_location(result)]
    };
    let valid: Vec<&Value> = locations.iter().filter(|l| l["uri"].is_string()).collect();
    if valid.is_empty() {
        return no_def.to_string();
    }
    if valid.len() == 1 {
        return format!("Defined in {}", format_location(valid[0], cwd));
    }
    let list = valid
        .iter()
        .map(|l| format!("  {}", format_location(l, cwd)))
        .collect::<Vec<_>>()
        .join("\n");
    format!("Found {} definitions:\n{}", valid.len(), list)
}

/// Format findReferences result.
pub fn format_find_references(result: &Value, cwd: Option<&str>) -> String {
    let empty = "No references found. This may occur if the symbol has no usages, \
        or if the LSP server has not fully indexed the workspace.";
    let locations = match result.as_array() {
        Some(a) => a,
        None => return empty.to_string(),
    };
    let valid: Vec<Value> = locations
        .iter()
        .filter(|l| l["uri"].is_string())
        .cloned()
        .collect();
    if valid.is_empty() {
        return empty.to_string();
    }
    if valid.len() == 1 {
        return format!("Found 1 reference:\n  {}", format_location(&valid[0], cwd));
    }
    let by_file = group_by_file_owned(valid, cwd);
    let total: usize = by_file.iter().map(|(_, v)| v.len()).sum();
    let mut lines = vec![format!(
        "Found {} references across {} files:",
        total,
        by_file.len()
    )];
    for (fp, locs) in &by_file {
        lines.push(format!("\n{}:", fp));
        for loc in locs {
            let l = loc["range"]["start"]["line"].as_u64().unwrap_or(0) + 1;
            let c = loc["range"]["start"]["character"].as_u64().unwrap_or(0) + 1;
            lines.push(format!("  Line {}:{}", l, c));
        }
    }
    lines.join("\n")
}

/// Format hover result.
pub fn format_hover(result: &Value, _cwd: Option<&str>) -> String {
    if result.is_null() {
        return "No hover information available. This may occur if the cursor is not on a symbol, \
            or if the LSP server has not fully indexed the file."
            .to_string();
    }
    let content = extract_markup_text(&result["contents"]);
    if let Some(range) = result.get("range") {
        let l = range["start"]["line"].as_u64().unwrap_or(0) + 1;
        let c = range["start"]["character"].as_u64().unwrap_or(0) + 1;
        format!("Hover info at {}:{}:\n\n{}", l, c, content)
    } else {
        content
    }
}

/// Format documentSymbol result (hierarchical outline).
pub fn format_document_symbol(result: &Value, cwd: Option<&str>) -> String {
    let empty = "No symbols found in document. This may occur if the file is empty, \
        not supported by the LSP server, or if the server has not fully indexed the file.";
    let symbols = match result.as_array() {
        Some(a) if !a.is_empty() => a,
        _ => return empty.to_string(),
    };
    if symbols[0].get("location").is_some() {
        return format_workspace_symbol(result, cwd);
    }
    let mut lines = vec!["Document symbols:".to_string()];
    for sym in symbols {
        format_document_symbol_node(sym, 0, &mut lines);
    }
    lines.join("\n")
}

fn format_document_symbol_node(sym: &Value, indent: usize, lines: &mut Vec<String>) {
    let prefix = "  ".repeat(indent);
    let kind = sym["kind"]
        .as_u64()
        .map(|k| symbol_kind_to_string(k as u32))
        .unwrap_or("Unknown");
    let name = sym["name"].as_str().unwrap_or("?");
    let mut line = format!("{}{} ({})", prefix, name, kind);
    if let Some(d) = sym["detail"].as_str() {
        line.push_str(&format!(" {}", d));
    }
    let sl = sym["range"]["start"]["line"].as_u64().unwrap_or(0) + 1;
    line.push_str(&format!(" - Line {}", sl));
    lines.push(line);
    if let Some(ch) = sym["children"].as_array() {
        for c in ch {
            format_document_symbol_node(c, indent + 1, lines);
        }
    }
}

/// Format workspaceSymbol result (flat list).
pub fn format_workspace_symbol(result: &Value, cwd: Option<&str>) -> String {
    let empty = "No symbols found in workspace. This may occur if the workspace is empty, \
        or if the LSP server has not finished indexing the project.";
    let symbols = match result.as_array() {
        Some(a) => a,
        None => return empty.to_string(),
    };
    let valid: Vec<Value> = symbols
        .iter()
        .filter(|s| s["location"]["uri"].is_string())
        .cloned()
        .collect();
    if valid.is_empty() {
        return empty.to_string();
    }
    let plural = if valid.len() == 1 {
        "symbol"
    } else {
        "symbols"
    };
    let mut lines = vec![format!("Found {} {} in workspace:", valid.len(), plural)];
    let by_file = group_by_file_owned(valid, cwd);
    for (fp, syms) in &by_file {
        lines.push(format!("\n{}:", fp));
        for sym in syms {
            let kind = sym["kind"]
                .as_u64()
                .map(|k| symbol_kind_to_string(k as u32))
                .unwrap_or("Unknown");
            let name = sym["name"].as_str().unwrap_or("?");
            let sl = sym["location"]["range"]["start"]["line"]
                .as_u64()
                .unwrap_or(0)
                + 1;
            let mut s = format!("  {} ({}) - Line {}", name, kind, sl);
            if let Some(cn) = sym["containerName"].as_str() {
                s.push_str(&format!(" in {}", cn));
            }
            lines.push(s);
        }
    }
    lines.join("\n")
}

/// Format prepareCallHierarchy result.
pub fn format_prepare_call_hierarchy(result: &Value, cwd: Option<&str>) -> String {
    let items = match result.as_array() {
        Some(a) if !a.is_empty() => a,
        _ => return "No call hierarchy item found at this position".to_string(),
    };
    if items.len() == 1 {
        return format!(
            "Call hierarchy item: {}",
            format_call_hierarchy_item(&items[0], cwd)
        );
    }
    let mut lines = vec![format!("Found {} call hierarchy items:", items.len())];
    for item in items {
        lines.push(format!("  {}", format_call_hierarchy_item(item, cwd)));
    }
    lines.join("\n")
}

fn format_call_hierarchy_item(item: &Value, cwd: Option<&str>) -> String {
    let uri = item["uri"].as_str().unwrap_or("<unknown>");
    let fp = format_uri(uri, cwd);
    let kind = item["kind"]
        .as_u64()
        .map(|k| symbol_kind_to_string(k as u32))
        .unwrap_or("Unknown");
    let name = item["name"].as_str().unwrap_or("?");
    let line = item["range"]["start"]["line"].as_u64().unwrap_or(0) + 1;
    let mut r = format!("{} ({}) - {}:{}", name, kind, fp, line);
    if let Some(d) = item["detail"].as_str() {
        r.push_str(&format!(" [{}]", d));
    }
    r
}

/// Format incomingCalls result.
pub fn format_incoming_calls(result: &Value, cwd: Option<&str>) -> String {
    let calls = match result.as_array() {
        Some(a) if !a.is_empty() => a,
        _ => return "No incoming calls found (nothing calls this function)".to_string(),
    };
    let plural = if calls.len() == 1 { "call" } else { "calls" };
    let mut lines = vec![format!("Found {} incoming {}:", calls.len(), plural)];
    let by_file = group_call_hierarchy_calls(calls, "from", cwd);
    for (fp, indices) in &by_file {
        lines.push(format!("\n{}:", fp));
        for &idx in indices {
            format_one_call(&calls[idx], "from", "calls at", &mut lines);
        }
    }
    lines.join("\n")
}

/// Format outgoingCalls result.
pub fn format_outgoing_calls(result: &Value, cwd: Option<&str>) -> String {
    let calls = match result.as_array() {
        Some(a) if !a.is_empty() => a,
        _ => return "No outgoing calls found (this function calls nothing)".to_string(),
    };
    let plural = if calls.len() == 1 { "call" } else { "calls" };
    let mut lines = vec![format!("Found {} outgoing {}:", calls.len(), plural)];
    let by_file = group_call_hierarchy_calls(calls, "to", cwd);
    for (fp, indices) in &by_file {
        lines.push(format!("\n{}:", fp));
        for &idx in indices {
            format_one_call(&calls[idx], "to", "called from", &mut lines);
        }
    }
    lines.join("\n")
}

fn format_one_call(call: &Value, dir: &str, label: &str, lines: &mut Vec<String>) {
    let item = &call[dir];
    let kind = item["kind"]
        .as_u64()
        .map(|k| symbol_kind_to_string(k as u32))
        .unwrap_or("Unknown");
    let name = item["name"].as_str().unwrap_or("?");
    let line = item["range"]["start"]["line"].as_u64().unwrap_or(0) + 1;
    let mut s = format!("  {} ({}) - Line {}", name, kind, line);
    if let Some(ranges) = call["fromRanges"].as_array() {
        if !ranges.is_empty() {
            let sites: Vec<String> = ranges
                .iter()
                .map(|r| {
                    let l = r["start"]["line"].as_u64().unwrap_or(0) + 1;
                    let c = r["start"]["character"].as_u64().unwrap_or(0) + 1;
                    format!("{}:{}", l, c)
                })
                .collect();
            s.push_str(&format!(" [{}: {}]", label, sites.join(", ")));
        }
    }
    lines.push(s);
}

fn group_call_hierarchy_calls(
    calls: &[Value],
    direction: &str,
    cwd: Option<&str>,
) -> Vec<(String, Vec<usize>)> {
    let mut map: BTreeMap<String, Vec<usize>> = BTreeMap::new();
    for (idx, call) in calls.iter().enumerate() {
        let uri = call[direction]["uri"].as_str().unwrap_or("");
        let fp = format_uri(uri, cwd);
        map.entry(fp).or_default().push(idx);
    }
    map.into_iter().collect()
}
