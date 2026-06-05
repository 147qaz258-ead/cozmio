//! Mechanical entry structures for runtime context.
//!
//! These structures describe what entrypoints the Recall Agent has
//! to the world and memory layers. No semantic interpretation —
//! just paths, affordances, and read/write capabilities.

/// A root directory or namespace that the Recall Agent can access.
#[derive(Debug, Clone)]
pub struct ContextRoot {
    /// Which module provides this root (e.g. "placeholder", "world_projector").
    pub provider: &'static str,
    /// Short alias for the root (e.g. "world", "memory").
    pub root_alias: String,
    /// Whether entries under this root can be read.
    pub read: bool,
    /// Whether entries under this root can be written.
    pub write: bool,
    /// Which path_validation resolver handles this root.
    pub resolver: &'static str,
}

/// A specific entrypoint file or path that the Recall Agent can access.
#[derive(Debug, Clone)]
pub struct ContextEntry {
    /// Which module provides this entry.
    pub provider: &'static str,
    /// The root this entry belongs to.
    pub root_alias: String,
    /// Human-readable relative path for display in the prompt.
    pub display_path: String,
    /// What this entry is good for — purely mechanical description.
    pub affordance: ContextAffordance,
    /// Whether this entry can be read.
    pub read: bool,
    /// Whether this entry can be written.
    pub write: bool,
}

/// Mechanical description of what a context entry is suitable for.
///
/// `text` must describe the *kind of query* this entry supports,
/// NOT facts about the entry's content. Forbidden fields:
/// exists, missing, mtime, bytes, size, contains, latest,
/// importance, user_intent, task_stage.
#[derive(Debug, Clone)]
pub struct ContextAffordance {
    pub text: String,
}

#[cfg(test)]
mod tests {
    #[test]
    fn affordance_text_must_not_contain_forbidden_fields() {
        let forbidden = [
            "exists", "missing", "mtime", "bytes", "size", "contains", "latest",
            "importance", "user_intent", "task_stage",
        ];

        // Build all entries from the placeholder provider
        let (_roots, entries) =
            crate::recall_agent::runtime_context::providers::build_recall_runtime_context(
                std::path::Path::new("/tmp"),
                "test-session",
            );

        for entry in &entries {
            let lower = entry.affordance.text.to_lowercase();
            for bad in &forbidden {
                assert!(
                    !lower.contains(bad),
                    "Affordance for '{}' contains forbidden field '{}': \"{}\"",
                    entry.display_path,
                    bad,
                    entry.affordance.text,
                );
            }
        }
    }
}
