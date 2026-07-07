//! Memory Runtime context provider.
//!
//! Declares the filesystem entrypoints that the Recall Agent can use
//! to access memory data. Each entry describes what kind of query it
//! supports, NOT facts about its content.

use std::path::Path;

/// Context root for recall agent. Local type to avoid cyclic dependency.
#[derive(Debug, Clone)]
pub struct ContextRoot {
    pub provider: &'static str,
    pub root_alias: String,
    pub read: bool,
    pub write: bool,
    pub resolver: &'static str,
}

/// Context entry for recall agent. Local type to avoid cyclic dependency.
#[derive(Debug, Clone)]
pub struct ContextEntry {
    pub provider: &'static str,
    pub root_alias: String,
    pub display_path: String,
    pub affordance: ContextAffordance,
    pub mechanical_metadata: Vec<()>,
    pub read: bool,
    pub write: bool,
}

/// Context affordance (description of what the entry provides).
#[derive(Debug, Clone)]
pub struct ContextAffordance {
    pub text: String,
}

/// Provider identifier for all memory runtime entries.
const PROVIDER: &str = "memory_runtime";

/// Return the context roots owned by the memory runtime.
///
/// Currently a single `memory/` root covering all memory files.
pub fn recall_context_roots(_data_dir: &Path) -> Vec<ContextRoot> {
    vec![ContextRoot {
        provider: PROVIDER,
        root_alias: "memory".to_string(),
        read: true,
        write: true,
        resolver: "path_validation",
    }]
}

/// Return the context entries owned by the memory runtime.
///
/// Entries:
/// - `memory/MEMORY.md` — memory index entrypoint
/// - `memory/USER.md` — user long-term memory entrypoint
/// - `memory/workflow.md` — repeated collaboration patterns
/// - `memory/project.md` — project background not recoverable from code
/// - `memory/world.md` — long-lived environment notes
pub fn recall_context_entries(_data_dir: &Path) -> Vec<ContextEntry> {
    let mut entries = vec![ContextEntry {
        provider: PROVIDER,
        root_alias: "memory".to_string(),
        display_path: "memory/MEMORY.md".to_string(),
        affordance: ContextAffordance {
            text: "记忆索引入口，可按索引继续读取正文".to_string(),
        },
        mechanical_metadata: Vec::new(),
        read: true,
        write: true,
    }];

    for file in crate::model_memory_files::MODEL_MEMORY_FILES {
        entries.push(ContextEntry {
            provider: PROVIDER,
            root_alias: "memory".to_string(),
            display_path: format!("memory/{}", file.rel_path),
            affordance: ContextAffordance {
                text: format!("长期记忆正文入口：{}", file.topic),
            },
            mechanical_metadata: Vec::new(),
            read: true,
            write: true,
        });
    }

    entries
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::model_memory_files::{MEMORY_INDEX_FILE, MODEL_MEMORY_FILES};

    #[test]
    fn context_entries_match_model_memory_files() {
        let entries = recall_context_entries(Path::new("."));
        let paths: Vec<&str> = entries.iter().map(|e| e.display_path.as_str()).collect();

        assert!(paths.contains(&"memory/MEMORY.md"));
        for file in MODEL_MEMORY_FILES {
            let expected = format!("memory/{}", file.rel_path);
            assert!(
                paths.contains(&expected.as_str()),
                "missing context entry for {}",
                expected
            );
        }
        assert_eq!(paths.len(), MODEL_MEMORY_FILES.len() + 1);
    }

    #[test]
    fn context_entries_use_canonical_memory_case() {
        let entries = recall_context_entries(Path::new("."));
        let paths: Vec<&str> = entries.iter().map(|e| e.display_path.as_str()).collect();

        assert!(paths.contains(&format!("memory/{}", MEMORY_INDEX_FILE).as_str()));
        assert!(paths.contains(&"memory/USER.md"));
        assert!(paths.contains(&"memory/workflow.md"));
        assert!(paths.contains(&"memory/project.md"));
        assert!(paths.contains(&"memory/world.md"));
        assert!(!paths.contains(&"memory/user.md"));
    }

    #[test]
    fn context_affordances_do_not_claim_content_state() {
        let entries = recall_context_entries(Path::new("."));
        for entry in entries {
            let text = entry.affordance.text;
            for forbidden in ["存在", "缺失", "为空", "非空", "字节", "mtime"] {
                assert!(
                    !text.contains(forbidden),
                    "affordance for {} claims state: {}",
                    entry.display_path,
                    text
                );
            }
        }
    }
}
