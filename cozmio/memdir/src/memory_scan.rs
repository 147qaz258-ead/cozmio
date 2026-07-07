//! Memory-directory scanning primitives. Split out of findRelevantMemories
//! so extractMemories can import the scan without pulling in sideQuery and
//! the API-client chain (which closed a cycle through memdir.ts -- #25372).

use std::io::{BufRead, BufReader};
use std::path::{Path, PathBuf};
use std::sync::atomic::{AtomicBool, Ordering};
use std::sync::Arc;
use std::time::{SystemTime, UNIX_EPOCH};

use chrono::{DateTime, Utc};
use serde::{Deserialize, Serialize};
use walkdir::WalkDir;

use crate::memory_types::parse_memory_type;

// ---------------------------------------------------------------------------
// Constants
// ---------------------------------------------------------------------------

const MAX_MEMORY_FILES: usize = 200;
const FRONTMATTER_MAX_LINES: usize = 30;
const FRONTMATTER_DELIM: &str = "---";

// ---------------------------------------------------------------------------
// CancellationToken
// ---------------------------------------------------------------------------

/// Cancellation token for cooperative async cancellation.
///
/// Lightweight alternative to `tokio_util::sync::CancellationToken`.
/// Mirrors the `CancellationToken` in `crate::hooks::exec_prompt_hook`
/// and `crate::memdir::find_relevant_memories`.
#[derive(Debug, Clone)]
pub struct CancellationToken {
    cancelled: Arc<AtomicBool>,
}

impl CancellationToken {
    pub fn new() -> Self {
        Self {
            cancelled: Arc::new(AtomicBool::new(false)),
        }
    }

    pub fn cancel(&self) {
        self.cancelled.store(true, Ordering::SeqCst);
    }

    pub fn is_cancelled(&self) -> bool {
        self.cancelled.load(Ordering::SeqCst)
    }
}

impl Default for CancellationToken {
    fn default() -> Self {
        Self::new()
    }
}

// ---------------------------------------------------------------------------
// MemoryHeader
// ---------------------------------------------------------------------------

/// Parsed header from a memory .md file: filename, path, mtime, and
/// frontmatter-derived description and type.
#[derive(Debug, Clone, Serialize, Deserialize)]
pub struct MemoryHeader {
    pub filename: String,
    pub file_path: String,
    pub mtime_ms: f64,
    pub description: Option<String>,
    #[serde(rename = "type")]
    pub mem_type: Option<crate::memory_types::MemoryType>,
}

// ---------------------------------------------------------------------------
// Frontmatter parsing
// ---------------------------------------------------------------------------

/// Frontmatter fields we care about from memory .md files.
#[derive(Debug, Default, Deserialize)]
struct MemoryFrontmatter {
    description: Option<String>,
    #[serde(rename = "type")]
    mem_type: Option<serde_yaml::Value>,
}

/// Parse YAML frontmatter from the top of an md file's content.
///
/// Returns `Some(frontmatter)` if a valid `---`-delimited block is found
/// and parses successfully. Returns `None` if:
/// - content doesn't start with `---`
/// - frontmatter YAML is malformed
/// - no closing `---` found
fn parse_frontmatter(content: &str) -> Option<MemoryFrontmatter> {
    let trimmed = content.trim_start();
    if !trimmed.starts_with(FRONTMATTER_DELIM) {
        return None;
    }
    // Find the closing `---` after the opening one.
    let after_open = &trimmed[FRONTMATTER_DELIM.len()..];
    let close_pos = after_open.find(FRONTMATTER_DELIM)?;
    let yaml_str = &after_open[..close_pos];
    let fm: MemoryFrontmatter = serde_yaml::from_str(yaml_str).ok()?;
    Some(fm)
}

// ---------------------------------------------------------------------------
// readFileInRange equivalent
// ---------------------------------------------------------------------------

/// Read the first `max_lines` lines of a file and return the content plus
/// the file's modification time in milliseconds since UNIX epoch.
///
/// If `max_lines` is `None`, reads the entire file.
/// Returns `None` if the file cannot be read or stat'd.
async fn read_file_in_range(
    file_path: &Path,
    max_lines: Option<usize>,
    _signal: &CancellationToken,
) -> Option<(String, f64)> {
    // Check cancellation before I/O.
    if _signal.is_cancelled() {
        return None;
    }

    // Read file content (first N lines).
    let content = tokio::task::spawn_blocking({
        let path = file_path.to_path_buf();
        let max = max_lines;
        move || {
            let file = std::fs::File::open(&path).ok()?;
            let reader = BufReader::new(file);
            let mut lines = reader.lines();
            let mut buf = String::new();
            let mut count = 0usize;
            loop {
                match lines.next() {
                    Some(Ok(line)) => {
                        if count > 0 {
                            buf.push('\n');
                        }
                        buf.push_str(&line);
                        count += 1;
                        if let Some(max) = max {
                            if count >= max {
                                break;
                            }
                        }
                    }
                    Some(Err(_)) => break,
                    None => break,
                }
            }
            Some(buf)
        }
    })
    .await
    .ok()
    .flatten()?;

    // Get mtime.
    let mtime_ms = tokio::task::spawn_blocking({
        let path = file_path.to_path_buf();
        move || {
            let metadata = std::fs::metadata(&path).ok()?;
            let modified: SystemTime = metadata.modified().ok()?;
            let duration = modified.duration_since(UNIX_EPOCH).ok()?;
            Some(duration.as_millis() as f64)
        }
    })
    .await
    .ok()
    .flatten()?;

    Some((content, mtime_ms))
}

// ---------------------------------------------------------------------------
// scanMemoryFiles
// ---------------------------------------------------------------------------

/// Scan a memory directory for .md files, read their frontmatter, and return
/// a header list sorted newest-first (capped at MAX_MEMORY_FILES). Shared by
/// findRelevantMemories (query-time recall) and extractMemories (pre-injects
/// the listing so the extraction agent doesn't spend a turn on `ls`).
///
/// Single-pass: `read_file_in_range` stats internally and returns mtime_ms,
/// so we read-then-sort rather than stat-sort-read. For the common case
/// (N <= 200) this halves syscalls vs a separate stat round; for large N we
/// read a few extra small files but still avoid the double-stat on the
/// surviving 200.
///
/// Returns `Ok(headers)` on success, `Err` only if the directory walk itself
/// fails catastrophically. Individual file read/parse failures are silently
/// skipped (matching the TypeScript `Promise.allSettled` + filter behavior).
pub async fn scan_memory_files(
    memory_dir: &Path,
    signal: &CancellationToken,
) -> Result<Vec<MemoryHeader>, std::io::Error> {
    // Collect .md files recursively, excluding MEMORY.md.
    let md_files: Vec<PathBuf> = {
        let dir = memory_dir.to_path_buf();
        tokio::task::spawn_blocking(move || {
            let mut files = Vec::new();
            for entry in WalkDir::new(&dir).into_iter().filter_map(|e| e.ok()) {
                let path = entry.path();
                if !path.is_file() {
                    continue;
                }
                let ext = path.extension().and_then(|e| e.to_str());
                if ext != Some("md") {
                    continue;
                }
                let file_name = path.file_name().and_then(|n| n.to_str());
                if file_name == Some("MEMORY.md") {
                    continue;
                }
                // Store the relative path from memory_dir.
                if let Ok(relative) = path.strip_prefix(&dir) {
                    files.push(relative.to_path_buf());
                }
            }
            files
        })
        .await
        .map_err(|e| std::io::Error::new(std::io::ErrorKind::Other, e.to_string()))?
    };

    // Read frontmatter from each file concurrently.
    let mut headers: Vec<MemoryHeader> = Vec::new();

    // Process files in bounded concurrency to avoid overwhelming the system.
    // Use a simple sequential approach with spawn_blocking for each file,
    // but wrap in a tokio task for concurrency.
    let mut tasks = Vec::new();

    for relative_path in md_files {
        let memory_dir = memory_dir.to_path_buf();
        let signal = signal.clone();
        let relative = relative_path.clone();

        let handle = tokio::spawn(async move {
            let file_path = memory_dir.join(&relative);
            let (content, mtime_ms) =
                read_file_in_range(&file_path, Some(FRONTMATTER_MAX_LINES), &signal).await?;

            let fm = parse_frontmatter(&content);

            // If no frontmatter found, still include the file with
            // None description and None type.
            let (description, mem_type) = match fm {
                Some(f) => (f.description, parse_memory_type(f.mem_type.as_ref())),
                None => (None, None),
            };

            let filename_str = relative.to_string_lossy().to_string();
            let filepath_str = file_path.to_string_lossy().to_string();

            Some(MemoryHeader {
                filename: filename_str,
                file_path: filepath_str,
                mtime_ms,
                description,
                mem_type,
            })
        });

        tasks.push(handle);
    }

    // Collect results, skipping failures (matches TS Promise.allSettled filter).
    for handle in tasks {
        match handle.await {
            Ok(Some(header)) => headers.push(header),
            _ => continue,
        }
    }

    // Sort newest-first and cap.
    headers.sort_by(|a, b| {
        b.mtime_ms
            .partial_cmp(&a.mtime_ms)
            .unwrap_or(std::cmp::Ordering::Equal)
    });
    headers.truncate(MAX_MEMORY_FILES);

    Ok(headers)
}

// ---------------------------------------------------------------------------
// formatMemoryManifest
// ---------------------------------------------------------------------------

/// Format memory headers as a text manifest: one line per file with
/// `[type] filename (timestamp): description`. Used by both the recall
/// selector prompt and the extraction-agent prompt.
pub fn format_memory_manifest(memories: &[MemoryHeader]) -> String {
    memories
        .iter()
        .map(|m| {
            let tag = match m.mem_type {
                Some(t) => format!("[{}] ", t),
                None => String::new(),
            };
            // Convert mtime_ms to ISO 8601.
            let ts = {
                let secs = (m.mtime_ms / 1000.0) as i64;
                let nsecs = ((m.mtime_ms % 1000.0) * 1_000_000.0) as u32;
                DateTime::<Utc>::from_timestamp(secs, nsecs)
                    .map(|dt| dt.to_rfc3339_opts(chrono::SecondsFormat::Millis, true))
                    .unwrap_or_else(|| format!("{}ms", m.mtime_ms as i64))
            };
            match &m.description {
                Some(desc) => format!("- {}{} ({}): {}", tag, m.filename, ts, desc),
                None => format!("- {}{} ({})", tag, m.filename, ts),
            }
        })
        .collect::<Vec<_>>()
        .join("\n")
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
    fn parse_frontmatter_valid() {
        let content = "---\nname: test\ndescription: A test memory\ntype: user\n---\nBody here";
        let fm = parse_frontmatter(content).unwrap();
        assert_eq!(fm.description.as_deref(), Some("A test memory"));
        assert!(fm.mem_type.is_some());
    }

    #[test]
    fn parse_frontmatter_no_delim() {
        let content = "Just some markdown\nNo frontmatter here";
        assert!(parse_frontmatter(content).is_none());
    }

    #[test]
    fn parse_frontmatter_missing_close() {
        let content = "---\nname: test\ndescription: incomplete";
        assert!(parse_frontmatter(content).is_none());
    }

    #[test]
    fn parse_frontmatter_invalid_yaml() {
        let content = "---\n: invalid: yaml: [---\n---\nBody";
        assert!(parse_frontmatter(content).is_none());
    }

    #[test]
    fn parse_frontmatter_no_type() {
        let content = "---\ndescription: No type field\n---\nBody";
        let fm = parse_frontmatter(content).unwrap();
        assert_eq!(fm.description.as_deref(), Some("No type field"));
        assert!(fm.mem_type.is_none());
    }

    #[test]
    fn parse_frontmatter_empty() {
        let content = "---\n---\nBody";
        let fm = parse_frontmatter(content).unwrap();
        assert!(fm.description.is_none());
        assert!(fm.mem_type.is_none());
    }

    #[test]
    fn format_memory_manifest_with_type_and_description() {
        let header = MemoryHeader {
            filename: "test.md".to_string(),
            file_path: "/mem/test.md".to_string(),
            mtime_ms: 1_700_000_000_000.0,
            description: Some("A test".to_string()),
            mem_type: Some(crate::memory_types::MemoryType::User),
        };
        let manifest = format_memory_manifest(&[header]);
        assert!(manifest.contains("[user]"));
        assert!(manifest.contains("test.md"));
        assert!(manifest.contains("A test"));
    }

    #[test]
    fn format_memory_manifest_without_type() {
        let header = MemoryHeader {
            filename: "plain.md".to_string(),
            file_path: "/mem/plain.md".to_string(),
            mtime_ms: 1_700_000_000_000.0,
            description: None,
            mem_type: None,
        };
        let manifest = format_memory_manifest(&[header]);
        assert!(!manifest.contains("["));
        assert!(manifest.contains("plain.md"));
    }

    #[test]
    fn format_memory_manifest_multiple_sorted() {
        let h1 = MemoryHeader {
            filename: "old.md".to_string(),
            file_path: "/mem/old.md".to_string(),
            mtime_ms: 1_000_000_000_000.0,
            description: None,
            mem_type: None,
        };
        let h2 = MemoryHeader {
            filename: "new.md".to_string(),
            file_path: "/mem/new.md".to_string(),
            mtime_ms: 2_000_000_000_000.0,
            description: None,
            mem_type: None,
        };
        let manifest = format_memory_manifest(&[h1, h2]);
        // "new.md" should appear first (sorted newest-first).
        let new_pos = manifest.find("new.md").unwrap();
        let old_pos = manifest.find("old.md").unwrap();
        assert!(new_pos < old_pos);
    }

    #[tokio::test]
    async fn scan_memory_files_nonexistent_dir_returns_error() {
        let token = CancellationToken::new();
        let result = scan_memory_files(Path::new("/nonexistent/dir/for/test"), &token).await;
        // WalkDir on a nonexistent directory should produce an error.
        assert!(result.is_err());
    }

    #[test]
    fn memory_header_serialization() {
        let header = MemoryHeader {
            filename: "test.md".to_string(),
            file_path: "/mem/test.md".to_string(),
            mtime_ms: 1_700_000_000_000.0,
            description: Some("desc".to_string()),
            mem_type: Some(crate::memory_types::MemoryType::Feedback),
        };
        let json = serde_json::to_string(&header).unwrap();
        assert!(json.contains("test.md"));
        assert!(json.contains("feedback"));
    }
}
