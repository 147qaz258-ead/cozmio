/// Side query utilities for model API calls.
/// TODO: migrate from src-tauri/src/utils/side_query.rs
use serde::{Deserialize, Serialize};
use serde_json::Value;

#[derive(Debug, Clone, Serialize, Deserialize)]
pub enum MessageRole {
    User,
    Assistant,
}

#[derive(Debug, Clone, Serialize, Deserialize)]
pub struct ChatMessage {
    pub role: MessageRole,
    pub content: String,
}

/// Token to cancel an in-progress side query.
#[derive(Debug, Clone, Default)]
pub struct CancellationToken {
    cancelled: std::sync::Arc<std::sync::atomic::AtomicBool>,
}

impl CancellationToken {
    pub fn new() -> Self {
        Self::default()
    }

    pub fn cancel(&self) {
        self.cancelled
            .store(true, std::sync::atomic::Ordering::SeqCst);
    }

    pub fn is_cancelled(&self) -> bool {
        self.cancelled.load(std::sync::atomic::Ordering::SeqCst)
    }
}

#[derive(Debug, Clone)]
pub struct SideQueryParams {
    pub model: String,
    pub max_tokens: u32,
    pub messages: Vec<ChatMessage>,
    /// Optional system prompt override
    pub system: Option<String>,
    /// Whether to skip the system prompt prefix
    pub skip_system_prompt_prefix: bool,
    /// Output format specification (e.g., JSON schema)
    pub output_format: Option<Value>,
    /// Cancellation token
    pub signal: Option<CancellationToken>,
    /// Source identifier for telemetry
    pub query_source: Option<String>,
}

#[derive(Debug, Clone)]
pub enum ContentBlock {
    Text { text: String },
}

impl ContentBlock {
    pub fn block_type(&self) -> &str {
        match self {
            ContentBlock::Text { .. } => "text",
        }
    }

    pub fn text(&self) -> &str {
        match self {
            ContentBlock::Text { text } => text,
        }
    }
}

/// Result of a side query.
pub struct SideQueryResult {
    pub content: Vec<ContentBlock>,
}

/// Perform a side query to the model API.
/// Currently stubbed — returns an error indicating migration needed.
pub async fn side_query(_params: &SideQueryParams) -> Result<SideQueryResult, String> {
    Err("side_query not yet migrated from src-tauri".to_string())
}
