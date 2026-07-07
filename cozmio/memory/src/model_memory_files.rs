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
    topic: "user profile, stable preferences, and explicit rejected directions",
};

/// Stable collaboration patterns and repeated procedures.
pub const WORKFLOW_MEMORY_FILE: ModelMemoryFile = ModelMemoryFile {
    rel_path: "workflow.md",
    topic: "confirmed collaboration patterns and repeated procedures",
};

/// Project background not recoverable from current code or git.
pub const PROJECT_MEMORY_FILE: ModelMemoryFile = ModelMemoryFile {
    rel_path: "project.md",
    topic: "project background not recoverable from code or git",
};

/// Long-lived notes about the user's environment, always secondary to world evidence.
pub const WORLD_MEMORY_FILE: ModelMemoryFile = ModelMemoryFile {
    rel_path: "world.md",
    topic: "long-lived world notes maintained by the model",
};

/// Identity anchor: the agent's self-concept and stable role definition.
pub const IDENTITY_MEMORY_FILE: ModelMemoryFile = ModelMemoryFile {
    rel_path: "identity.md",
    topic: "身份锚，Agent 自我认知",
};

/// Working memory: agent-maintained task state and recent decisions.
pub const WORKING_MEMORY_FILE: ModelMemoryFile = ModelMemoryFile {
    rel_path: "working.md",
    topic: "工作记忆，Agent 自维护",
};

/// Detail memory files referenced from `MEMORY.md`.
pub const MODEL_MEMORY_FILES: &[ModelMemoryFile] = &[
    IDENTITY_MEMORY_FILE,
    WORKING_MEMORY_FILE,
    USER_MEMORY_FILE,
    WORKFLOW_MEMORY_FILE,
    PROJECT_MEMORY_FILE,
    WORLD_MEMORY_FILE,
];

/// Build the auto-loaded memory index content.
pub fn build_memory_index() -> String {
    let mut lines = vec!["# MEMORY".to_string(), String::new()];
    for file in MODEL_MEMORY_FILES {
        lines.push(format!(
            "- [{}]({}) - {}",
            file.rel_path, file.rel_path, file.topic
        ));
    }
    lines.push(String::new());
    lines.join("\n")
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn memory_index_lists_user_memory_with_canonical_case() {
        let index = build_memory_index();
        assert!(index.contains("- [USER.md](USER.md) - user profile"));
        assert!(!index.contains("user.md"));
    }

    #[test]
    fn model_memory_files_are_stage1_lifecycle_entries() {
        let rel_paths: Vec<&str> = MODEL_MEMORY_FILES.iter().map(|f| f.rel_path).collect();
        assert_eq!(
            rel_paths,
            vec![
                "identity.md",
                "working.md",
                "USER.md",
                "workflow.md",
                "project.md",
                "world.md"
            ]
        );
    }

    #[test]
    fn memory_index_is_navigation_not_prose() {
        let index = build_memory_index();
        for line in index.lines().filter(|line| line.starts_with("- ")) {
            assert!(line.len() <= 150, "index line too long: {}", line);
            assert!(
                line.contains("]("),
                "index line should be a pointer: {}",
                line
            );
        }
    }
}
