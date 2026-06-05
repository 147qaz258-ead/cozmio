//! Memory Runtime context provider.
//!
//! Declares the filesystem entrypoints that the Recall Agent can use
//! to access memory data. Each entry describes what kind of query it
//! supports, NOT facts about its content.

use std::path::Path;

use crate::recall_agent::runtime_context::entry::{ContextAffordance, ContextEntry, ContextRoot};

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
/// - `memory/user.md` — user long-term profile, preferences, stable principles
/// - `memory/world.md` — model long-term world notes
/// - `memory/workflow.md` — recurring workflow and collaboration patterns
pub fn recall_context_entries(_data_dir: &Path) -> Vec<ContextEntry> {
    vec![
        ContextEntry {
            provider: PROVIDER,
            root_alias: "memory".to_string(),
            display_path: "memory/MEMORY.md".to_string(),
            affordance: ContextAffordance {
                text: "记忆索引入口，可按索引继续读取正文".to_string(),
            },
            read: true,
            write: true,
        },
        ContextEntry {
            provider: PROVIDER,
            root_alias: "memory".to_string(),
            display_path: "memory/user.md".to_string(),
            affordance: ContextAffordance {
                text: "用户长期画像、偏好、稳定原则和明确拒绝方向入口".to_string(),
            },
            read: true,
            write: true,
        },
        ContextEntry {
            provider: PROVIDER,
            root_alias: "memory".to_string(),
            display_path: "memory/world.md".to_string(),
            affordance: ContextAffordance {
                text: "模型长期世界笔记入口".to_string(),
            },
            read: true,
            write: true,
        },
        ContextEntry {
            provider: PROVIDER,
            root_alias: "memory".to_string(),
            display_path: "memory/workflow.md".to_string(),
            affordance: ContextAffordance {
                text: "反复工作流程和协作方式入口".to_string(),
            },
            read: true,
            write: true,
        },
    ]
}
