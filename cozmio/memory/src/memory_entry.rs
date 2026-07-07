//! MemoryEntry protocol struct and write result types.
//!
//! RP-1: Foundational memory entries infrastructure. Each MemoryEntry
//! represents a single fact or observation stored in the memory_entries
//! SQLite table. Content is answer-grade density Markdown.

use serde::{Deserialize, Serialize};
use sha2::Digest;

/// A single memory entry stored in the `memory_entries` table.
#[derive(Debug, Clone, Serialize, Deserialize)]
pub struct MemoryEntry {
    /// UUID v4 primary key.
    pub id: String,
    /// Origin: "screen_capture" | "memory_extraction" | "migration" | "write_tool"
    pub source: String,
    /// Event time (Unix seconds).
    pub timestamp: i64,
    /// Markdown content, answer-grade density.
    pub content: String,
    /// Pure fact tags (no semantic labels).
    pub tags: Vec<String>,
    /// Points to original data source.
    pub provenance: Option<String>,
    /// SHA256(content)
    pub content_hash: String,
    /// Fact valid start time (Unix seconds).
    pub valid_from: Option<i64>,
    /// Fact valid end time (NULL = currently valid).
    pub valid_to: Option<i64>,
    /// Write time (Unix seconds).
    pub created_at: i64,
    /// Last update time (Unix seconds).
    pub updated_at: i64,
}

impl MemoryEntry {
    /// Create a new MemoryEntry with auto-generated id, content_hash, and timestamps.
    pub fn new(source: &str, timestamp: i64, content: &str, tags: Vec<String>) -> Self {
        let id = uuid::Uuid::new_v4().to_string();
        let content_hash = sha256_hex(content);
        let now = current_unix_seconds();
        Self {
            id,
            source: source.to_string(),
            timestamp,
            content: content.to_string(),
            tags,
            provenance: None,
            content_hash,
            valid_from: Some(timestamp),
            valid_to: None,
            created_at: now,
            updated_at: now,
        }
    }
}

/// Result of a write_entry operation.
#[derive(Debug, Clone, Serialize, Deserialize)]
pub struct WriteResult {
    pub id: String,
    pub status: WriteStatus,
}

/// Status of a write_entry operation.
#[derive(Debug, Clone, Serialize, Deserialize, PartialEq)]
pub enum WriteStatus {
    Written,
    Deduplicated,
    EmptyContent,
    ValidationError(String),
}

/// Compute SHA256 hex digest of a string.
pub fn sha256_hex(content: &str) -> String {
    let mut hasher = sha2::Sha256::new();
    hasher.update(content.as_bytes());
    format!("{:x}", hasher.finalize())
}

/// Get current Unix timestamp in seconds.
pub fn current_unix_seconds() -> i64 {
    chrono::Utc::now().timestamp()
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn new_generates_uuid_and_hash() {
        let entry = MemoryEntry::new("test", 1000, "hello world", vec!["tag1".to_string()]);
        assert!(!entry.id.is_empty(), "id should be non-empty UUID");
        assert_eq!(entry.source, "test");
        assert_eq!(entry.timestamp, 1000);
        assert_eq!(entry.content, "hello world");
        assert_eq!(entry.tags, vec!["tag1"]);
        assert_eq!(entry.provenance, None);
        assert!(
            !entry.content_hash.is_empty(),
            "content_hash should be non-empty"
        );
        assert_eq!(entry.valid_from, Some(1000));
        assert_eq!(entry.valid_to, None);
        assert!(entry.created_at > 0, "created_at should be positive");
        assert!(entry.updated_at > 0, "updated_at should be positive");
    }

    #[test]
    fn sha256_hex_produces_consistent_hashes() {
        let hash1 = sha256_hex("test content");
        let hash2 = sha256_hex("test content");
        assert_eq!(hash1, hash2, "same input should produce same hash");

        let hash3 = sha256_hex("different content");
        assert_ne!(
            hash1, hash3,
            "different input should produce different hash"
        );
    }

    #[test]
    fn empty_content_hash_differs_from_nonempty() {
        let empty = sha256_hex("");
        let nonempty = sha256_hex("x");
        assert_ne!(empty, nonempty);
    }

    #[test]
    fn new_entries_get_unique_ids() {
        let entry1 = MemoryEntry::new("test", 1000, "content", vec![]);
        let entry2 = MemoryEntry::new("test", 1000, "content", vec![]);
        assert_ne!(entry1.id, entry2.id, "each entry should get a unique UUID");
    }
}
