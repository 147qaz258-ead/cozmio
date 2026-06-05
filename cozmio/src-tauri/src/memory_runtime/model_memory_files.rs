//! Model memory file layout.
//!
//! File names should be plain nouns. Do not use names that imply authority
//! or quality such as core/spine/important/current.

/// The auto-loaded memory index file.
pub const MEMORY_INDEX_FILE: &str = "MEMORY.md";

/// Contract for a model-owned detail memory file.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub struct ModelMemoryFile {
    /// Path relative to `memory/`.
    pub rel_path: &'static str,
    /// Short topic label shown in the memory index.
    pub topic: &'static str,
}

/// The Hermes-like user memory file.
pub const USER_MEMORY_FILE: ModelMemoryFile = ModelMemoryFile {
    rel_path: "USER.md",
    topic: "User profile and preferences",
};

/// Detail memory files referenced from `MEMORY.md`.
pub const MODEL_MEMORY_FILES: &[ModelMemoryFile] = &[USER_MEMORY_FILE];

/// Build the auto-loaded memory index content.
pub fn build_memory_index() -> String {
    let mut lines = vec!["# MEMORY\n".to_string()];
    for file in MODEL_MEMORY_FILES {
        lines.push(format!("- {} — {}", file.rel_path, file.topic));
    }
    lines.push(String::new());
    lines.join("\n")
}
