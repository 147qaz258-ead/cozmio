//! Mechanical entry structures for runtime context.
//!
//! These structures describe what entrypoints the Recall Agent has
//! to the world and memory layers. No semantic interpretation —
//! just paths, affordances, and read/write capabilities.
//!
//! Types live in cozmio_core::context_types to break the memory ↔ recall cyclic dependency.
//! Re-exported here for backward compatibility.

pub use cozmio_core::context_types::{
    ContextAffordance, ContextEntry, ContextRoot, ResidentContent, ResidentContext, RuntimeState,
};

#[cfg(test)]
mod tests {
    #[test]
    fn affordance_text_must_not_contain_forbidden_fields() {
        let forbidden = [
            "exists",
            "missing",
            "mtime",
            "bytes",
            "size",
            "contains",
            "latest",
            "importance",
            "user_intent",
            "task_stage",
        ];

        // Build all entries from the placeholder provider
        let (_roots, entries) =
            crate::runtime_context::providers::build_recall_runtime_context_parts(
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
