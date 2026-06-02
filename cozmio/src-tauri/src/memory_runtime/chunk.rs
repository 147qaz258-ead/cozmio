use std::path::Path;

use super::budget::{estimate_tokens, GOLD_CHUNK_HARD_REJECT_TOKENS};

/// Write a chunk file atomically.
/// A chunk is a small bounded Markdown file with source refs.
pub fn write_chunk(chunk_dir: &Path, chunk_id: &str, content: &str) -> Result<(), String> {
    let estimated_tokens = estimate_tokens(content);
    if estimated_tokens > GOLD_CHUNK_HARD_REJECT_TOKENS {
        return Err(format!(
            "chunk too large: ~{estimated_tokens} tokens (max {GOLD_CHUNK_HARD_REJECT_TOKENS})"
        ));
    }

    let path = chunk_dir.join(format!("{chunk_id}.md"));
    if let Some(parent) = path.parent() {
        std::fs::create_dir_all(parent)
            .map_err(|e| format!("create chunk dir failed: {e}"))?;
    }

    let tmp_path = path.with_extension("md.tmp");
    std::fs::write(&tmp_path, content)
        .map_err(|e| format!("write chunk tmp failed: {e}"))?;
    std::fs::rename(&tmp_path, &path)
        .map_err(|e| format!("rename chunk failed: {e}"))?;

    Ok(())
}

/// Read a chunk file from disk.
pub fn read_chunk(chunk_dir: &Path, chunk_id: &str) -> Result<String, String> {
    let path = chunk_dir.join(format!("{chunk_id}.md"));
    std::fs::read_to_string(&path)
        .map_err(|e| format!("read chunk {chunk_id} failed: {e}"))
}

#[cfg(test)]
mod tests {
    use super::*;
    use super::super::budget::estimate_tokens;

    #[test]
    fn write_and_read_chunk_roundtrip() {
        let dir = tempfile::tempdir().unwrap();
        let chunk_dir = dir.path().join("chunks");
        write_chunk(&chunk_dir, "abc123", "# Chunk\nSome content\n").unwrap();
        let content = read_chunk(&chunk_dir, "abc123").unwrap();
        assert!(content.contains("Chunk"));
    }

    #[test]
    fn write_chunk_rejects_oversized() {
        let dir = tempfile::tempdir().unwrap();
        let chunk_dir = dir.path().join("chunks");
        // Create content that exceeds GOLD_CHUNK_HARD_REJECT_TOKENS (1500)
        let content = "x".repeat((GOLD_CHUNK_HARD_REJECT_TOKENS as f32 * 3.5) as usize + 100);
        assert!(write_chunk(&chunk_dir, "big", &content).is_err());
    }

    #[test]
    fn estimate_tokens_reasonable() {
        let text = "Hello world, this is a test.";
        let tokens = estimate_tokens(text);
        // ~29 chars / 3.5 ≈ 8 tokens
        assert!(tokens > 5 && tokens < 15);
    }

    #[test]
    fn chunk_id_used_in_filename() {
        let dir = tempfile::tempdir().unwrap();
        let chunk_dir = dir.path().join("chunks");
        write_chunk(&chunk_dir, "my-chunk-001", "content").unwrap();
        assert!(chunk_dir.join("my-chunk-001.md").exists());
    }
}
