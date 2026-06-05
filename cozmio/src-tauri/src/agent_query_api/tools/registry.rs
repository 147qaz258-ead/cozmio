//! Tool Registry — Single Source of Truth for model-visible tools.
//!
//! The registry owns:
//! - `model_specs()` — JSON specs passed to the model provider
//! - `visible_index()` — compact natural-language index for prompt injection
//! - `http_executable_names()` — names handled by HTTP tool client
//! - `in_process_names()` — names handled in-process (e.g. agent)
//! - `validate_no_drift()` — tests compare specs, whitelist, routes
//!
//! Architecture rules:
//! - Registry is thin aggregation only
//! - Tool descriptions and parameter schemas stay in each tool's `prompt.rs`
//! - Tool HTTP behavior stays in each tool's `handler.rs`
//! - Adding a tool = add its `prompt.rs` spec + register here once
//! - `system.md` must not handwrite tool list or parameters

use once_cell::sync::Lazy;
use serde_json::Value;

/// Execution kind for a tool.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum ToolExecutionKind {
    /// Tool is executed via HTTP to the agent_query_api server.
    Http,
    /// Tool is handled in-process by the reactor (e.g. agent subagent).
    InProcess,
}

/// A single registry entry.
#[derive(Debug, Clone)]
pub struct ToolRegistryEntry {
    /// Model-visible tool name.
    pub name: &'static str,
    /// JSON spec Lazy reference.
    pub spec: &'static Lazy<Value>,
    /// How this tool is executed.
    pub execution: ToolExecutionKind,
}

/// The global tool registry.
///
/// Adding a tool = adding one entry here. The entry's spec comes from
/// the tool's own `prompt.rs` module.
static TOOL_REGISTRY: &[ToolRegistryEntry] = &[
    ToolRegistryEntry {
        name: super::read::prompt::NAME,
        spec: &super::read::prompt::SPEC,
        execution: ToolExecutionKind::Http,
    },
    ToolRegistryEntry {
        name: super::grep::prompt::NAME,
        spec: &super::grep::prompt::SPEC,
        execution: ToolExecutionKind::Http,
    },
    ToolRegistryEntry {
        name: super::glob::prompt::NAME,
        spec: &super::glob::prompt::SPEC,
        execution: ToolExecutionKind::Http,
    },
    ToolRegistryEntry {
        name: super::write::prompt::NAME,
        spec: &super::write::prompt::SPEC,
        execution: ToolExecutionKind::Http,
    },
    ToolRegistryEntry {
        name: crate::subagent::prompt::NAME,
        spec: &crate::subagent::prompt::SPEC,
        execution: ToolExecutionKind::InProcess,
    },
];

/// Return all model-visible tool specs (JSON).
///
/// This is the single source for what the model sees. Provider calls
/// this instead of maintaining its own list.
pub fn model_specs() -> Vec<Value> {
    TOOL_REGISTRY.iter().map(|e| (**e.spec).clone()).collect()
}

/// Return a compact natural-language index of available tools.
///
/// Generated from registry entries. Injected into system prompt if
/// text injection is needed. Not handwritten.
pub fn visible_index() -> String {
    let mut lines: Vec<String> = vec![
        "可用工具来自工具注册表。具体参数以工具 schema 为准。".to_string(),
    ];
    for entry in TOOL_REGISTRY {
        let desc = entry.spec["function"]["description"]
            .as_str()
            .unwrap_or("(no description)");
        let kind = match entry.execution {
            ToolExecutionKind::Http => "",
            ToolExecutionKind::InProcess => " [in-process]",
        };
        lines.push(format!("- {}{}: {}", entry.name, kind, desc));
    }
    lines.join("\n")
}

/// Return names of tools executed via HTTP.
///
/// Used by `tool_client.rs` for whitelist validation.
pub fn http_executable_names() -> Vec<&'static str> {
    TOOL_REGISTRY
        .iter()
        .filter(|e| e.execution == ToolExecutionKind::Http)
        .map(|e| e.name)
        .collect()
}

/// Return names of tools handled in-process.
///
/// Used by the reactor to dispatch without HTTP.
pub fn in_process_names() -> Vec<&'static str> {
    TOOL_REGISTRY
        .iter()
        .filter(|e| e.execution == ToolExecutionKind::InProcess)
        .map(|e| e.name)
        .collect()
}

/// Return all registered tool names (HTTP + in-process).
pub fn all_names() -> Vec<&'static str> {
    TOOL_REGISTRY.iter().map(|e| e.name).collect()
}

/// Validate that registry, provider specs, tool_client whitelist,
/// and routes are consistent. Call from tests.
pub fn validate_no_drift() -> Result<(), String> {
    // 1. model_specs() names must match registry names
    let specs = model_specs();
    let spec_names: Vec<&str> = specs
        .iter()
        .map(|s| s["function"]["name"].as_str().unwrap())
        .collect();
    let registry_names: Vec<&str> = all_names();
    if spec_names != registry_names {
        return Err(format!(
            "spec names {:?} != registry names {:?}",
            spec_names, registry_names
        ));
    }

    // 2. http_executable_names() must match tool_client ALLOWED_TOOLS
    let http_names = http_executable_names();
    let client_names: Vec<&str> = crate::recall_agent::tool_client::ALLOWED_TOOLS.to_vec();
    if http_names != client_names {
        return Err(format!(
            "http names {:?} != tool_client ALLOWED_TOOLS {:?}",
            http_names, client_names
        ));
    }

    // 3. No duplicate names
    let mut sorted = registry_names.clone();
    sorted.sort();
    sorted.dedup();
    if sorted.len() != registry_names.len() {
        return Err(format!("duplicate tool names in registry: {:?}", registry_names));
    }

    Ok(())
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn model_specs_returns_all_registered_tools() {
        let specs = model_specs();
        assert_eq!(specs.len(), TOOL_REGISTRY.len());
        for (spec, entry) in specs.iter().zip(TOOL_REGISTRY.iter()) {
            assert_eq!(
                spec["function"]["name"].as_str().unwrap(),
                entry.name
            );
        }
    }

    #[test]
    fn visible_index_contains_all_tool_names() {
        let index = visible_index();
        for entry in TOOL_REGISTRY {
            assert!(
                index.contains(entry.name),
                "visible_index missing tool '{}'",
                entry.name
            );
        }
    }

    #[test]
    fn visible_index_does_not_handwrite_parameters() {
        let index = visible_index();
        // Must not contain parameter schema details
        assert!(!index.contains("\"type\": \"object\""));
        assert!(!index.contains("\"required\""));
        assert!(!index.contains("\"properties\""));
    }

    #[test]
    fn http_executable_names_excludes_in_process() {
        let http = http_executable_names();
        assert!(http.contains(&"read"));
        assert!(http.contains(&"write"));
        assert!(!http.contains(&"agent"));
    }

    #[test]
    fn in_process_names_excludes_http() {
        let inp = in_process_names();
        assert!(inp.contains(&"agent"));
        assert!(!inp.contains(&"read"));
    }

    #[test]
    fn all_names_contains_everything() {
        let names = all_names();
        assert!(names.contains(&"read"));
        assert!(names.contains(&"grep"));
        assert!(names.contains(&"glob"));
        assert!(names.contains(&"write"));
        assert!(names.contains(&"agent"));
    }

    #[test]
    fn validate_no_drift_passes() {
        validate_no_drift().expect("drift detected between registry, provider, and tool_client");
    }

    #[test]
    fn registry_does_not_contain_tool_descriptions() {
        // Registry source must not contain long tool descriptions.
        // Descriptions live in each tool's prompt.rs.
        let src = include_str!("registry.rs");
        // A description string would be >80 chars in a string literal
        for line in src.lines() {
            if line.contains("description") && line.contains('"') {
                // Allow struct field name and doc comments, but not long strings
                let quoted: String = line
                    .chars()
                    .skip_while(|c| *c != '"')
                    .take(200)
                    .collect();
                assert!(
                    quoted.len() < 120,
                    "registry.rs must not contain tool descriptions, found: {}",
                    &quoted[..quoted.len().min(80)]
                );
            }
        }
    }

    #[test]
    fn registry_does_not_contain_parameter_schemas() {
        let src = include_str!("registry.rs");
        assert!(!src.contains("\"parameters\""));
        assert!(!src.contains("\"required\""));
    }
}
