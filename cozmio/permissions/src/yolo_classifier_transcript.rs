//! YOLO classifier transcript building and serialization.
//!
//! Message types for transcript construction, compact serialization,
//! and the ClassifierTool trait for tool input projection.

use serde_json::Value;
use std::collections::HashMap;

use super::yolo_classifier_types::{TranscriptBlock, TranscriptEntry, TranscriptRole};

// ---------------------------------------------------------------------------
// ClassifierMessage and related types
// ---------------------------------------------------------------------------

/// Simplified message type for transcript building.
#[derive(Debug, Clone)]
pub enum ClassifierMessage {
    /// User text message.
    User { content: MessageContent },
    /// Assistant message with content blocks.
    Assistant { content: Vec<ContentBlockType> },
    /// Queued command attachment.
    QueuedCommand { prompt: PromptValue },
}

/// Content of a user message.
#[derive(Debug, Clone)]
pub enum MessageContent {
    String(String),
    Blocks(Vec<TextContentBlock>),
}

/// A text content block.
#[derive(Debug, Clone)]
pub struct TextContentBlock {
    pub text: String,
}

/// Types of content blocks in assistant messages.
#[derive(Debug, Clone)]
pub enum ContentBlockType {
    ToolUse {
        name: String,
        input: serde_json::Value,
    },
    Text {
        text: String,
    },
}

/// Prompt value for queued commands.
#[derive(Debug, Clone)]
pub enum PromptValue {
    String(String),
    Blocks(Vec<TextContentBlock>),
}

// ---------------------------------------------------------------------------
// ClassifierTool trait
// ---------------------------------------------------------------------------

/// Trait for tools that can project their input for the classifier.
pub trait ClassifierTool: Send + Sync {
    /// Project tool input into a compact classifier representation.
    /// Returns `None` when the tool declares no classifier-relevant input.
    fn to_auto_classifier_input(&self, input: &serde_json::Value) -> Option<serde_json::Value>;

    /// Aliases for this tool name.
    fn aliases(&self) -> &[String];
}

/// Build a tool lookup map from a list of tools.
pub fn build_tool_lookup(tools: &[(&str, &dyn ClassifierTool)]) -> HashMap<String, usize> {
    let mut map = HashMap::new();
    for (idx, (name, _tool)) in tools.iter().enumerate() {
        map.insert((*name).to_string(), idx);
        for alias in _tool.aliases() {
            map.insert(alias.clone(), idx);
        }
    }
    map
}

// ---------------------------------------------------------------------------
// build_transcript_entries
// ---------------------------------------------------------------------------

/// Build transcript entries from messages.
/// Includes user text messages and assistant tool_use blocks (excluding
/// assistant text). Queued user messages are extracted and emitted as user turns.
pub fn build_transcript_entries(messages: &[ClassifierMessage]) -> Vec<TranscriptEntry> {
    let mut transcript: Vec<TranscriptEntry> = Vec::new();
    for msg in messages {
        match msg {
            ClassifierMessage::QueuedCommand { prompt } => {
                let text: Option<String> = match prompt {
                    PromptValue::String(s) => Some(s.clone()),
                    PromptValue::Blocks(blocks) => {
                        let joined: String = blocks
                            .iter()
                            .map(|b| b.text.as_str())
                            .collect::<Vec<_>>()
                            .join("\n");
                        if joined.is_empty() {
                            None
                        } else {
                            Some(joined)
                        }
                    }
                };
                if let Some(text) = text {
                    transcript.push(TranscriptEntry {
                        role: TranscriptRole::User,
                        content: vec![TranscriptBlock::Text { text }],
                    });
                }
            }
            ClassifierMessage::User { content } => {
                let text_blocks: Vec<TranscriptBlock> = match content {
                    MessageContent::String(s) => vec![TranscriptBlock::Text { text: s.clone() }],
                    MessageContent::Blocks(blocks) => blocks
                        .iter()
                        .map(|b| TranscriptBlock::Text {
                            text: b.text.clone(),
                        })
                        .collect(),
                };
                if !text_blocks.is_empty() {
                    transcript.push(TranscriptEntry {
                        role: TranscriptRole::User,
                        content: text_blocks,
                    });
                }
            }
            ClassifierMessage::Assistant { content } => {
                let blocks: Vec<TranscriptBlock> = content
                    .iter()
                    .filter_map(|block| match block {
                        ContentBlockType::ToolUse { name, input } => {
                            Some(TranscriptBlock::ToolUse {
                                name: name.clone(),
                                input: input.clone(),
                            })
                        }
                        ContentBlockType::Text { .. } => None,
                    })
                    .collect();
                if !blocks.is_empty() {
                    transcript.push(TranscriptEntry {
                        role: TranscriptRole::Assistant,
                        content: blocks,
                    });
                }
            }
        }
    }
    transcript
}

// ---------------------------------------------------------------------------
// to_compact_block / to_compact
// ---------------------------------------------------------------------------

/// Serialize a single transcript block as a compact line.
/// JSONL: `{"Bash":"ls"}\n` for tool calls, `{"user":"text"}\n` for user text.
/// Text-prefix: `Bash ls\n` for tool calls, `User: text\n` for user text.
/// Returns `""` for tool_use blocks whose tool encodes to `""`.
pub fn to_compact_block(
    block: &TranscriptBlock,
    role: TranscriptRole,
    tool_lookup: &HashMap<String, &dyn ClassifierTool>,
    jsonl_enabled: bool,
) -> String {
    match block {
        TranscriptBlock::ToolUse { name, input } => {
            let tool = match tool_lookup.get(name) {
                Some(t) => *t,
                None => return String::new(),
            };
            let input_obj = match input {
                Value::Object(_) => input,
                Value::Null => &Value::Object(serde_json::Map::new()),
                _ => input,
            };
            let encoded = match tool.to_auto_classifier_input(input_obj) {
                Some(v) => v,
                None => input_obj.clone(),
            };
            if encoded == Value::String(String::new()) || encoded == Value::Null {
                return String::new();
            }
            if jsonl_enabled {
                let mut map = serde_json::Map::new();
                map.insert(name.clone(), encoded);
                format!("{}\n", Value::Object(map))
            } else {
                let s = match &encoded {
                    Value::String(st) => st.clone(),
                    other => serde_json::to_string(other).unwrap_or_else(|_| other.to_string()),
                };
                format!("{} {}\n", name, s)
            }
        }
        TranscriptBlock::Text { text } => {
            if role == TranscriptRole::User {
                if jsonl_enabled {
                    format!("{}\n", serde_json::json!({ "user": text }))
                } else {
                    format!("User: {}\n", text)
                }
            } else {
                String::new()
            }
        }
    }
}

/// Serialize a transcript entry into compact form.
pub fn to_compact(
    entry: &TranscriptEntry,
    tool_lookup: &HashMap<String, &dyn ClassifierTool>,
    jsonl_enabled: bool,
) -> String {
    entry
        .content
        .iter()
        .map(|b| to_compact_block(b, entry.role.clone(), tool_lookup, jsonl_enabled))
        .collect()
}

// ---------------------------------------------------------------------------
// build_transcript_for_classifier
// ---------------------------------------------------------------------------

/// Build a compact transcript string including user messages and assistant
/// tool_use blocks. Used by AgentTool for handoff classification.
pub fn build_transcript_for_classifier(
    messages: &[ClassifierMessage],
    tool_lookup: &HashMap<String, &dyn ClassifierTool>,
    jsonl_enabled: bool,
) -> String {
    build_transcript_entries(messages)
        .iter()
        .map(|e| to_compact(e, tool_lookup, jsonl_enabled))
        .collect()
}

// ---------------------------------------------------------------------------
// format_action_for_classifier
// ---------------------------------------------------------------------------

/// Format an action for the classifier from tool name and input.
/// Returns a TranscriptEntry with the tool_use block.
pub fn format_action_for_classifier(
    tool_name: &str,
    tool_input: serde_json::Value,
) -> TranscriptEntry {
    TranscriptEntry {
        role: TranscriptRole::Assistant,
        content: vec![TranscriptBlock::ToolUse {
            name: tool_name.to_string(),
            input: tool_input,
        }],
    }
}
