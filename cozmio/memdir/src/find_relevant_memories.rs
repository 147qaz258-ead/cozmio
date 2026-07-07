//! Find memory files relevant to a query by scanning memory file headers
//! and asking Sonnet to select the most relevant ones.
//!
//! Returns absolute file paths + mtime of the most relevant memories
//! (up to 5). Excludes MEMORY.md (already loaded in system prompt).
//! mtime is threaded through so callers can surface freshness to the
//! main model without a second stat.
//!
//! `already_surfaced` filters paths shown in prior turns before the
//! Sonnet call, so the selector spends its 5-slot budget on fresh
//! candidates instead of re-picking files the caller will discard.

use std::collections::{HashMap, HashSet};
use std::path::Path;

use serde::{Deserialize, Serialize};
use serde_json::Value;

use crate::memory_scan::{
    format_memory_manifest, scan_memory_files, CancellationToken, MemoryHeader,
};
use cozmio_memory::utils::debug::log_for_debugging;
use cozmio_memory::utils::errors::error_message;
use cozmio_memory::utils::model::get_default_sonnet_model;
use cozmio_memory::utils::side_query::{
    side_query, ChatMessage, ContentBlock, MessageRole, SideQueryParams,
};
use cozmio_memory::utils::slow_operations::json_parse;

// ---------------------------------------------------------------------------
// Types
// ---------------------------------------------------------------------------

/// A memory file deemed relevant to a query, with its path and last-modified time.
#[derive(Debug, Clone, Serialize, Deserialize)]
pub struct RelevantMemory {
    pub path: String,
    pub mtime_ms: f64,
}

// ---------------------------------------------------------------------------
// System prompt
// ---------------------------------------------------------------------------

const SELECT_MEMORIES_SYSTEM_PROMPT: &str = "\
You are selecting memories that will be useful to Claude Code as it processes a user's query. You will be given the user's query and a list of available memory files with their filenames and descriptions.

Return a list of filenames for the memories that will clearly be useful to Claude Code as it processes the user's query (up to 5). Only include memories that you are certain will be helpful based on their name and description.
- If you are unsure if a memory will be useful in processing the user's query, then do not include it in your list. Be selective and discerning.
- If there are no memories in the list that would clearly be useful, feel free to return an empty list.
- If a list of recently-used tools is provided, do not select memories that are usage reference or API documentation for those tools (Claude Code is already exercising them). DO still select memories containing warnings, gotchas, or known issues about those tools — active use is exactly when those matter.
";

// ---------------------------------------------------------------------------
// JSON schema for structured output
// ---------------------------------------------------------------------------

/// Response schema expected from the model when selecting memories.
#[derive(Debug, Clone, Serialize, Deserialize)]
struct MemorySelectionResponse {
    selected_memories: Vec<String>,
}

fn json_schema_output_format() -> Value {
    serde_json::json!({
        "type": "json_schema",
        "schema": {
            "type": "object",
            "properties": {
                "selected_memories": {
                    "type": "array",
                    "items": { "type": "string" }
                }
            },
            "required": ["selected_memories"],
            "additionalProperties": false
        }
    })
}

// ---------------------------------------------------------------------------
// Public API
// ---------------------------------------------------------------------------

/// Find memory files relevant to a query.
///
/// Scans `memory_dir` for `.md` files, asks Sonnet to select up to 5
/// relevant ones, and returns their paths and modification times.
///
/// Files whose path is in `already_surfaced` are excluded before the
/// model call so the selector budget is spent on fresh candidates.
pub async fn find_relevant_memories(
    query: &str,
    memory_dir: &Path,
    signal: &CancellationToken,
    recent_tools: &[String],
    already_surfaced: &HashSet<String>,
) -> Vec<RelevantMemory> {
    let all_memories = match scan_memory_files(memory_dir, signal).await {
        Ok(m) => m,
        Err(_) => return Vec::new(),
    };

    let memories: Vec<MemoryHeader> = all_memories
        .into_iter()
        .filter(|m| !already_surfaced.contains(&m.file_path))
        .collect();

    if memories.is_empty() {
        return Vec::new();
    }

    let selected_filenames = select_relevant_memories(query, &memories, signal, recent_tools).await;

    let by_filename: HashMap<&str, &MemoryHeader> =
        memories.iter().map(|m| (m.filename.as_str(), m)).collect();

    let selected: Vec<&MemoryHeader> = selected_filenames
        .iter()
        .filter_map(|filename| by_filename.get(filename.as_str()).copied())
        .collect();

    // Fires even on empty selection: selection-rate needs the denominator,
    // and -1 ages distinguish "ran, picked nothing" from "never ran".
    // TODO: Implement memory_shape_telemetry module if needed
    // #[cfg(feature = "memory_shape_telemetry")]
    // {
    //     crate::memdir::memory_shape_telemetry::log_memory_recall_shape(&memories, &selected);
    // }

    selected
        .iter()
        .map(|m| RelevantMemory {
            path: m.file_path.clone(),
            mtime_ms: m.mtime_ms,
        })
        .collect()
}

// ---------------------------------------------------------------------------
// Internal: model selection
// ---------------------------------------------------------------------------

/// Ask the model to select relevant memory filenames from the manifest.
///
/// Returns a (possibly empty) list of filenames that the model deems
/// relevant. Filenames not present in `memories` are filtered out.
async fn select_relevant_memories(
    query: &str,
    memories: &[MemoryHeader],
    signal: &CancellationToken,
    recent_tools: &[String],
) -> Vec<String> {
    let valid_filenames: HashSet<&str> = memories.iter().map(|m| m.filename.as_str()).collect();

    let manifest = format_memory_manifest(memories);

    // When Claude Code is actively using a tool (e.g. mcp__X__spawn),
    // surfacing that tool's reference docs is noise — the conversation
    // already contains working usage.  The selector otherwise matches
    // on keyword overlap ("spawn" in query + "spawn" in a memory
    // description → false positive).
    let tools_section = if recent_tools.is_empty() {
        String::new()
    } else {
        format!("\n\nRecently used tools: {}", recent_tools.join(", "))
    };

    let user_content = format!(
        "Query: {}\n\nAvailable memories:\n{}{}",
        query, manifest, tools_section
    );

    let params = SideQueryParams {
        model: get_default_sonnet_model(),
        max_tokens: 256,
        messages: vec![ChatMessage {
            role: MessageRole::User,
            content: user_content,
        }],
        system: Some(SELECT_MEMORIES_SYSTEM_PROMPT.to_string()),
        skip_system_prompt_prefix: true,
        output_format: Some(json_schema_output_format()),
        signal: None, // Using the closure-based cancellation instead
        query_source: Some("memdir_relevance".to_string()),
    };

    match side_query(&params).await {
        Ok(result) => {
            // Find the first text content block.
            let text_block: Option<&ContentBlock> =
                result.content.iter().find(|b| b.block_type() == "text");

            match text_block {
                Some(block) => match json_parse::<MemorySelectionResponse>(block.text()) {
                    Ok(parsed) => parsed
                        .selected_memories
                        .into_iter()
                        .filter(|f| valid_filenames.contains(f.as_str()))
                        .collect(),
                    Err(e) => {
                        log_for_debugging(
                            &format!("[memdir] selectRelevantMemories JSON parse failed: {}", e),
                            "warn",
                        );
                        Vec::new()
                    }
                },
                None => Vec::new(),
            }
        }
        Err(e) => {
            if signal.is_cancelled() {
                return Vec::new();
            }
            log_for_debugging(
                &format!("[memdir] selectRelevantMemories failed: {}", e),
                "warn",
            );
            Vec::new()
        }
    }
}

// ---------------------------------------------------------------------------
// Tests
// ---------------------------------------------------------------------------

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn cancellation_token_default_is_not_cancelled() {
        let token = CancellationToken::default();
        assert!(!token.is_cancelled());
    }

    #[test]
    fn cancellation_token_cancel_sets_flag() {
        let token = CancellationToken::new();
        token.cancel();
        assert!(token.is_cancelled());
    }

    #[test]
    fn cancellation_token_clone_shares_state() {
        let token = CancellationToken::new();
        let clone = token.clone();
        token.cancel();
        assert!(clone.is_cancelled());
    }

    #[test]
    fn json_schema_output_format_structure() {
        let schema = json_schema_output_format();
        assert_eq!(schema["type"], "json_schema");
        assert_eq!(schema["schema"]["type"], "object");
        assert!(schema["schema"]["properties"]["selected_memories"]["type"] == "array");
    }

    #[test]
    fn memory_selection_response_deserialize() {
        let json = r#"{"selected_memories": ["foo.md", "bar.md"]}"#;
        let parsed: MemorySelectionResponse = serde_json::from_str(json).unwrap();
        assert_eq!(parsed.selected_memories, vec!["foo.md", "bar.md"]);
    }

    #[test]
    fn memory_selection_response_empty() {
        let json = r#"{"selected_memories": []}"#;
        let parsed: MemorySelectionResponse = serde_json::from_str(json).unwrap();
        assert!(parsed.selected_memories.is_empty());
    }

    #[test]
    fn relevant_memory_serialization() {
        let mem = RelevantMemory {
            path: "/some/path.md".to_string(),
            mtime_ms: 1719200000000.0,
        };
        let json = serde_json::to_string(&mem).unwrap();
        assert!(json.contains("/some/path.md"));
    }

    #[tokio::test]
    async fn find_relevant_memories_returns_empty_on_empty_dir() {
        let token = CancellationToken::new();
        let query = "test query";
        let recent_tools: Vec<String> = Vec::new();
        let already_surfaced: HashSet<String> = HashSet::new();

        // scan_memory_files will return empty for a nonexistent directory,
        // so find_relevant_memories should return empty without calling the model.
        let result = find_relevant_memories(
            query,
            Path::new("/nonexistent/memory/dir"),
            &token,
            &recent_tools,
            &already_surfaced,
        )
        .await;
        assert!(result.is_empty());
    }
}
