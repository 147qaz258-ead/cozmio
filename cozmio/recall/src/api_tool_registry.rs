//! Compatibility facade for the generic tool registry.
//!
//! The single registry now lives at `cozmio_tools::registry`. The
//! query API module remains the HTTP transport layer.

use serde_json::Value;

pub use cozmio_tools::tool_def::ToolExecutionKind;

/// Return all model-visible tool specs (JSON).
pub fn model_specs() -> Vec<Value> {
    cozmio_tools::registry::recall_model_specs()
}

/// Return model-visible specs for tools executed through the generic HTTP
/// tool surface. Background agents use this to share the same physical tool
/// contract without inheriting in-process tools such as subagents.
pub fn http_model_specs() -> Vec<Value> {
    cozmio_tools::registry::http_model_specs()
}

/// Return a compact natural-language index of available tools.
pub fn visible_index() -> String {
    cozmio_tools::registry::recall_visible_index()
}

/// Return names of tools executed via HTTP.
pub fn http_executable_names() -> Vec<&'static str> {
    cozmio_tools::registry::http_executable_names()
}

/// Return names of tools handled in-process.
pub fn in_process_names() -> Vec<&'static str> {
    cozmio_tools::registry::in_process_names()
}

/// Return all registered tool names (HTTP + in-process).
pub fn all_names() -> Vec<&'static str> {
    cozmio_tools::registry::all_names()
}

/// Validate that registry, provider specs, tool_client whitelist,
/// and routes are consistent. Call from tests.
pub fn validate_no_drift() -> Result<(), String> {
    cozmio_tools::registry::validate_no_drift()
}

/// Return names directly exposed in model specs and prompt index.
pub fn model_visible_names() -> Vec<&'static str> {
    cozmio_tools::registry::recall_model_visible_names()
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn model_specs_returns_all_registered_tools() {
        let specs = model_specs();
        assert_eq!(specs.len(), model_visible_names().len());
        assert_eq!(
            model_visible_names(),
            vec![
                "read",
                "grep",
                "glob",
                "write",
                "edit",
                "bash",
                "web_fetch",
                "get_screenshot",
                "memory_search",
                "Skill",
                "TaskCreate",
                "TaskList",
                "TaskGet",
                "TaskUpdate",
                "agent"
            ]
        );
        assert!(specs.iter().any(|s| s["function"]["name"] == "TaskCreate"));
    }

    #[test]
    fn visible_index_contains_all_tool_names() {
        let index = visible_index();
        for name in model_visible_names() {
            assert!(
                index.contains(name),
                "visible_index missing tool '{}'",
                name
            );
        }
        assert!(!index.contains("read_screen"));
        assert!(!index.contains("grep_screen"));
        assert!(!index.contains("grep_memory"));
        assert!(!index.contains("read_memory"));
        assert!(index.contains("agent"));
    }

    #[test]
    fn visible_index_does_not_handwrite_parameters() {
        let index = visible_index();
        assert!(!index.contains("\"type\": \"object\""));
        assert!(!index.contains("\"required\""));
        assert!(!index.contains("\"properties\""));
    }

    #[test]
    fn http_executable_names_excludes_in_process() {
        let http = http_executable_names();
        assert_eq!(
            http,
            vec![
                "read",
                "grep",
                "glob",
                "write",
                "edit",
                "bash",
                "web_fetch",
                "get_screenshot",
                "memory_search"
            ]
        );
        assert!(!http.contains(&"agent"));
    }

    #[test]
    fn in_process_names_excludes_http() {
        let inp = in_process_names();
        assert!(inp.contains(&"agent"));
        assert!(!inp.contains(&"grep_screen"));
    }

    #[test]
    fn model_visible_names_include_real_agent_and_exclude_legacy_tools() {
        let names = model_visible_names();
        assert_eq!(
            names,
            vec![
                "read",
                "grep",
                "glob",
                "write",
                "edit",
                "bash",
                "web_fetch",
                "get_screenshot",
                "memory_search",
                "Skill",
                "TaskCreate",
                "TaskList",
                "TaskGet",
                "TaskUpdate",
                "agent"
            ]
        );
        for legacy in ["grep_screen", "read_screen", "grep_memory", "read_memory"] {
            assert!(!names.contains(&legacy));
        }
    }

    #[test]
    fn all_names_contains_everything() {
        let names = all_names();
        assert!(names.contains(&"read"));
        assert!(names.contains(&"grep"));
        assert!(names.contains(&"glob"));
        assert!(names.contains(&"write"));
        assert!(names.contains(&"edit"));
        assert!(names.contains(&"bash"));
        assert!(names.contains(&"web_fetch"));
        assert!(names.contains(&"get_screenshot"));
        assert!(names.contains(&"memory_search"));
        assert!(names.contains(&"TaskCreate"));
        assert!(names.contains(&"TaskList"));
        assert!(names.contains(&"TaskGet"));
        assert!(names.contains(&"TaskUpdate"));
        assert!(!names.contains(&"grep_screen"));
        assert!(!names.contains(&"read_screen"));
        assert!(!names.contains(&"grep_memory"));
        assert!(!names.contains(&"read_memory"));
        assert!(names.contains(&"agent"));
    }

    #[test]
    fn validate_no_drift_passes() {
        validate_no_drift().expect("drift detected between registry, provider, and tool_client");
    }

    #[test]
    fn registry_does_not_contain_tool_descriptions() {
        let src = include_str!("tool_registry.rs");
        for line in src.lines() {
            let line: &str = line;
            if line.contains("description") && line.contains('"') {
                let quoted: String = line.chars().skip_while(|c| *c != '"').take(200).collect();
                assert!(
                    quoted.len() < 120,
                    "tool_registry.rs must not contain tool descriptions, found: {}",
                    &quoted[..quoted.len().min(80)]
                );
            }
        }
    }

    #[test]
    fn registry_does_not_contain_parameter_schemas() {
        let src = include_str!("tool_registry.rs");
        assert!(!src.contains("\"parameters\""));
        assert!(!src.contains("\"required\""));
    }
}
