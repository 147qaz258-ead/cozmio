//! Memory-directory prompt construction: constants, types, truncation,
//! directory operations, and the core `build_memory_lines` / `build_memory_prompt`
//! functions.

use std::path::Path;

use crate::memory_types::{
    MEMORY_FRONTMATTER_EXAMPLE, TRUSTING_RECALL_SECTION, TYPES_SECTION_INDIVIDUAL,
    WHAT_NOT_TO_SAVE_SECTION, WHEN_TO_ACCESS_SECTION,
};
// Re-export so downstream consumers (team_mem_prompts.rs) can import from
// `crate::memdir::memdir::build_searching_past_context_section`.
pub use crate::memdir_prompt::build_searching_past_context_section;

pub const ENTRYPOINT_NAME: &str = "MEMORY.md";
pub const MAX_ENTRYPOINT_LINES: usize = 200;
/// ~125 chars/line at 200 lines. At p97 today; catches long-line indexes that
/// slip past the line cap (p100 observed: 197KB under 200 lines).
pub const MAX_ENTRYPOINT_BYTES: usize = 25_000;
const AUTO_MEM_DISPLAY_NAME: &str = "auto memory";

/// Shared guidance text appended to each memory directory prompt line.
/// Shipped because Claude was burning turns on `ls`/`mkdir -p` before writing.
/// Harness guarantees the directory exists via ensure_memory_dir_exists().
pub const DIR_EXISTS_GUIDANCE: &str =
    "This directory already exists — write to it directly with the Write tool \
     (do not run mkdir or check for its existence).";
pub const DIRS_EXIST_GUIDANCE: &str =
    "Both directories already exist — write to them directly with the Write tool \
     (do not run mkdir or check for their existence).";

/// Result of truncating MEMORY.md content to line and byte caps.
#[derive(Debug, Clone, serde::Serialize)]
pub struct EntrypointTruncation {
    pub content: String,
    pub line_count: usize,
    pub byte_count: usize,
    pub was_line_truncated: bool,
    pub was_byte_truncated: bool,
}

/// Truncate MEMORY.md content to the line AND byte caps, appending a warning
/// that names which cap fired. Line-truncates first (natural boundary), then
/// byte-truncates at the last newline before the cap so we don't cut mid-line.
///
/// Shared by build_memory_prompt and claudemd getMemoryFiles (previously
/// duplicated the line-only logic).
pub fn truncate_entrypoint_content(raw: &str) -> EntrypointTruncation {
    let trimmed = raw.trim();
    let content_lines: Vec<&str> = trimmed.split('\n').collect();
    let line_count = content_lines.len();
    let byte_count = trimmed.len();

    let was_line_truncated = line_count > MAX_ENTRYPOINT_LINES;
    // Check original byte count — long lines are the failure mode the byte cap
    // targets, so post-line-truncation size would understate the warning.
    let was_byte_truncated = byte_count > MAX_ENTRYPOINT_BYTES;

    if !was_line_truncated && !was_byte_truncated {
        return EntrypointTruncation {
            content: trimmed.to_string(),
            line_count,
            byte_count,
            was_line_truncated,
            was_byte_truncated,
        };
    }

    let truncated = if was_line_truncated {
        content_lines[..MAX_ENTRYPOINT_LINES].join("\n")
    } else {
        trimmed.to_string()
    };

    let truncated = if truncated.len() > MAX_ENTRYPOINT_BYTES {
        let cut_at = truncated[..MAX_ENTRYPOINT_BYTES].rfind('\n').unwrap_or(0);
        if cut_at > 0 {
            truncated[..cut_at].to_string()
        } else {
            truncated[..MAX_ENTRYPOINT_BYTES].to_string()
        }
    } else {
        truncated
    };

    let reason = if was_byte_truncated && !was_line_truncated {
        format!(
            "{} (limit: {}) — index entries are too long",
            format_file_size(byte_count),
            format_file_size(MAX_ENTRYPOINT_BYTES)
        )
    } else if was_line_truncated && !was_byte_truncated {
        format!("{} lines (limit: {})", line_count, MAX_ENTRYPOINT_LINES)
    } else {
        format!("{} lines and {}", line_count, format_file_size(byte_count))
    };

    let content = format!(
        "{}\n\n> WARNING: {} is {}. Only part of it was loaded. Keep index entries \
         to one line under ~200 chars; move detail into topic files.",
        truncated, ENTRYPOINT_NAME, reason
    );

    EntrypointTruncation {
        content,
        line_count,
        byte_count,
        was_line_truncated,
        was_byte_truncated,
    }
}

/// Ensure a memory directory exists. Idempotent — called from load_memory_prompt
/// (once per session via systemPromptSection cache) so the model can always
/// write without checking existence first. `create_dir_all` is recursive and
/// already swallows EEXIST, so the full parent chain is created in one call.
pub async fn ensure_memory_dir_exists(memory_dir: impl AsRef<std::path::Path>) {
    if let Err(e) = tokio::fs::create_dir_all(memory_dir.as_ref()).await {
        log::debug!(
            "ensureMemoryDirExists failed for {}: {}",
            memory_dir.as_ref().display(),
            e
        );
    }
}

/// Log memory directory file/subdir counts asynchronously.
/// Fire-and-forget — doesn't block prompt building.
pub fn log_memory_dir_counts(memory_dir: &str, memory_type: &str) {
    let memory_dir_owned = memory_dir.to_string();
    let memory_type_owned = memory_type.to_string();
    tokio::spawn(async move {
        let mut file_count: usize = 0;
        let mut subdir_count: usize = 0;
        match tokio::fs::read_dir(&memory_dir_owned).await {
            Ok(mut entries) => {
                while let Ok(Some(entry)) = entries.next_entry().await {
                    let ft = entry.file_type().await;
                    match ft {
                        Ok(ft) => {
                            if ft.is_file() {
                                file_count += 1;
                            } else if ft.is_dir() {
                                subdir_count += 1;
                            }
                        }
                        Err(_) => continue,
                    }
                }
                log::info!(
                    "tengu_memdir_loaded: memory_type={} file_count={} subdir_count={}",
                    memory_type_owned,
                    file_count,
                    subdir_count
                );
            }
            Err(_) => {
                log::info!(
                    "tengu_memdir_loaded: memory_type={} (directory unreadable)",
                    memory_type_owned
                );
            }
        }
    });
}

/// Build the typed-memory behavioral instructions (without MEMORY.md content).
/// Constrains memories to a closed four-type taxonomy (user / feedback / project /
/// reference) — content that is derivable from the current project state (code
/// patterns, architecture, git history) is explicitly excluded.
///
/// Individual-only variant: no `## Memory scope` section, no <scope> tags
/// in type blocks, and team/private qualifiers stripped from examples.
///
/// Used by both build_memory_prompt (agent memory, includes content) and
/// load_memory_prompt (system prompt, content injected via user context instead).
pub fn build_memory_lines(
    display_name: &str,
    memory_dir: &str,
    extra_guidelines: Option<&[String]>,
    skip_index: bool,
) -> Vec<String> {
    let how_to_save = if skip_index {
        let mut lines = vec![
            "## How to save memories".to_string(),
            String::new(),
            "Write each memory to its own file (e.g., `user_role.md`, `feedback_testing.md`) using this frontmatter format:".to_string(),
            String::new(),
        ];
        lines.extend(MEMORY_FRONTMATTER_EXAMPLE.iter().map(|s| s.to_string()));
        lines.push(String::new());
        lines.extend(vec![
            "- Keep the name, description, and type fields in memory files up-to-date with the content".to_string(),
            "- Organize memory semantically by topic, not chronologically".to_string(),
            "- Update or remove memories that turn out to be wrong or outdated".to_string(),
            "- Do not write duplicate memories. First check if there is an existing memory you can update before writing a new one.".to_string(),
        ]);
        lines
    } else {
        let mut lines = vec![
            "## How to save memories".to_string(),
            String::new(),
            "Saving a memory is a two-step process:".to_string(),
            String::new(),
            "**Step 1** — write the memory to its own file (e.g., `user_role.md`, `feedback_testing.md`) using this frontmatter format:".to_string(),
            String::new(),
        ];
        lines.extend(MEMORY_FRONTMATTER_EXAMPLE.iter().map(|s| s.to_string()));
        lines.push(String::new());
        lines.push(format!(
            "**Step 2** — add a pointer to that file in `{}`. `{}` is an index, not a memory — each entry should be one line, under ~150 characters: `- [Title](file.md) — one-line hook`. It has no frontmatter. Never write memory content directly into `{}`.",
            ENTRYPOINT_NAME, ENTRYPOINT_NAME, ENTRYPOINT_NAME
        ));
        lines.push(String::new());
        lines.extend(vec![
            format!("- `{}` is always loaded into your conversation context — lines after {} will be truncated, so keep the index concise", ENTRYPOINT_NAME, MAX_ENTRYPOINT_LINES),
            "- Keep the name, description, and type fields in memory files up-to-date with the content".to_string(),
            "- Organize memory semantically by topic, not chronologically".to_string(),
            "- Update or remove memories that turn out to be wrong or outdated".to_string(),
            "- Do not write duplicate memories. First check if there is an existing memory you can update before writing a new one.".to_string(),
        ]);
        lines
    };

    let mut lines: Vec<String> = vec![
        format!("# {}", display_name),
        String::new(),
        format!(
            "You have a persistent, file-based memory system at `{}`. {}",
            memory_dir, DIR_EXISTS_GUIDANCE
        ),
        String::new(),
        "You should build up this memory system over time so that future conversations can have a complete picture of who the user is, how they'd like to collaborate with you, what behaviors to avoid or repeat, and the context behind the work the user gives you.".to_string(),
        String::new(),
        "If the user explicitly asks you to remember something, save it immediately as whichever type fits best. If they ask you to forget something, find and remove the relevant entry.".to_string(),
        String::new(),
    ];

    lines.extend(TYPES_SECTION_INDIVIDUAL.iter().map(|s| s.to_string()));
    lines.extend(WHAT_NOT_TO_SAVE_SECTION.iter().map(|s| s.to_string()));
    lines.push(String::new());
    lines.extend(how_to_save);
    lines.push(String::new());
    lines.extend(WHEN_TO_ACCESS_SECTION.iter().map(|s| s.to_string()));
    lines.push(String::new());
    lines.extend(TRUSTING_RECALL_SECTION.iter().map(|s| s.to_string()));
    lines.push(String::new());
    lines.extend(vec![
        "## Memory and other forms of persistence".to_string(),
        "Memory is one of several persistence mechanisms available to you as you assist the user in a given conversation. The distinction is often that memory can be recalled in future conversations and should not be used for persisting information that is only useful within the scope of the current conversation.".to_string(),
        "- When to use or update a plan instead of memory: If you are about to start a non-trivial implementation task and would like to reach alignment with the user on your approach you should use a Plan rather than saving this information to memory. Similarly, if you already have a plan within the conversation and you have changed your approach persist that change by updating the plan rather than saving a memory.".to_string(),
        "- When to use or update tasks instead of memory: When you need to break your work in current conversation into discrete steps or keep track of your progress use tasks instead of saving to memory. Tasks are great for persisting information about the work that needs to be done in the current conversation, but memory should be reserved for information that will be useful in future conversations.".to_string(),
        String::new(),
    ]);

    if let Some(guidelines) = extra_guidelines {
        lines.extend(guidelines.iter().cloned());
    }
    lines.push(String::new());

    lines.extend(build_searching_past_context_section(memory_dir));

    lines
}

/// Build the typed-memory prompt with MEMORY.md content included.
/// Used by agent memory (which has no getClaudeMds() equivalent).
pub fn build_memory_prompt(
    display_name: &str,
    memory_dir: &str,
    extra_guidelines: Option<&[String]>,
) -> String {
    let entrypoint_path = Path::new(memory_dir).join(ENTRYPOINT_NAME);

    // Read existing memory entrypoint. Directory creation is the caller's
    // responsibility (load_memory_prompt / load_agent_memory_prompt).
    // Builders only read, they don't mkdir.
    let entrypoint_content = std::fs::read_to_string(&entrypoint_path).unwrap_or_default();

    let mut lines = build_memory_lines(display_name, memory_dir, extra_guidelines, false);

    if !entrypoint_content.trim().is_empty() {
        let t = truncate_entrypoint_content(&entrypoint_content);
        let memory_type = if display_name == AUTO_MEM_DISPLAY_NAME {
            "auto"
        } else {
            "agent"
        };
        log_memory_dir_counts(memory_dir, memory_type);
        lines.push(format!("## {}", ENTRYPOINT_NAME));
        lines.push(String::new());
        lines.push(t.content);
    } else {
        lines.push(format!("## {}", ENTRYPOINT_NAME));
        lines.push(String::new());
        lines.push(format!(
            "Your {} is currently empty. When you save new memories, they will appear here.",
            ENTRYPOINT_NAME
        ));
    }

    lines.join("\n")
}

/// Convert a byte count to a human-readable file size string (e.g. "1.5 KB", "2.3 MB").
pub fn format_file_size(bytes: usize) -> String {
    const KB: f64 = 1024.0;
    const MB: f64 = KB * 1024.0;
    if bytes as f64 >= MB {
        format!("{:.1} MB", bytes as f64 / MB)
    } else if bytes as f64 >= KB {
        format!("{:.1} KB", bytes as f64 / KB)
    } else {
        format!("{} B", bytes)
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn truncate_no_truncation_needed() {
        let raw = "line 1\nline 2\nline 3";
        let t = truncate_entrypoint_content(raw);
        assert_eq!(t.content, raw);
        assert_eq!(t.line_count, 3);
        assert!(!t.was_line_truncated);
        assert!(!t.was_byte_truncated);
    }

    #[test]
    fn truncate_line_limit_only() {
        let raw: String = (0..=MAX_ENTRYPOINT_LINES)
            .map(|i| format!("line {}", i))
            .collect::<Vec<_>>()
            .join("\n");
        let t = truncate_entrypoint_content(&raw);
        assert!(t.was_line_truncated);
        assert!(t.content.contains("WARNING:"));
        assert!(t.content.contains("lines (limit:"));
    }

    #[test]
    fn truncate_byte_limit_only() {
        // A few very long lines that stay under the line cap but exceed the
        // byte cap.
        let long_line = "x".repeat(MAX_ENTRYPOINT_BYTES + 1000);
        let raw = format!("{}\nsecond line", long_line);
        let t = truncate_entrypoint_content(&raw);
        assert!(t.was_byte_truncated);
        assert!(t.content.contains("WARNING:"));
    }

    #[test]
    fn format_file_size_units() {
        assert_eq!(format_file_size(500), "500 B");
        assert_eq!(format_file_size(1024), "1.0 KB");
        assert_eq!(format_file_size(25_000), "24.4 KB");
        assert_eq!(format_file_size(1_572_864), "1.5 MB");
    }

    #[test]
    fn build_memory_lines_skip_index() {
        let lines = build_memory_lines("test", "/tmp/mem", None, true);
        assert!(lines[0].starts_with("# test"));
        // When skip_index, there is no "Step 2" line
        assert!(lines.iter().all(|l| !l.contains("Step 2")));
    }

    #[test]
    fn build_memory_lines_with_index() {
        let lines = build_memory_lines("test", "/tmp/mem", None, false);
        assert!(lines.iter().any(|l| l.contains("Step 2")));
    }

    #[test]
    fn build_memory_lines_extra_guidelines() {
        let extras = vec!["custom rule".to_string()];
        let lines = build_memory_lines("test", "/tmp/mem", Some(&extras), false);
        assert!(lines.iter().any(|l| l.contains("custom rule")));
    }
}
