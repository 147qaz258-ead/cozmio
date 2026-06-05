//! World Projector context provider.
//!
//! Declares the filesystem entrypoints that the Recall Agent can use
//! to access world-projected data. Each entry describes what kind of
//! query it supports, NOT facts about its content.

use std::path::Path;

use crate::recall_agent::runtime_context::entry::{ContextAffordance, ContextEntry, ContextRoot};

/// Provider identifier for all world projector entries.
const PROVIDER: &str = "world_projector";

/// Return the context roots owned by the world projector.
///
/// Currently a single `world/` root covering all projected views.
pub fn recall_context_roots(_data_dir: &Path) -> Vec<ContextRoot> {
    vec![ContextRoot {
        provider: PROVIDER,
        root_alias: "world".to_string(),
        read: true,
        write: false,
        resolver: "path_validation",
    }]
}

/// Return the context entries owned by the world projector.
///
/// Entries:
/// - `world/current.md` — recent screen world projection
/// - `world/days/<YYYY-MM-DD>.md` — today's screen world projection
/// - `world/sessions/` — secondary/debug session timeline directory
pub fn recall_context_entries(_data_dir: &Path) -> Vec<ContextEntry> {
    vec![
        ContextEntry {
            provider: PROVIDER,
            root_alias: "world".to_string(),
            display_path: "world/current.md".to_string(),
            affordance: ContextAffordance {
                text: "最近屏幕世界投影，可用于查刚才发生过什么".to_string(),
            },
            read: true,
            write: false,
        },
        ContextEntry {
            provider: PROVIDER,
            root_alias: "world".to_string(),
            display_path: format!(
                "world/days/{}.md",
                chrono::Local::now().format("%Y-%m-%d")
            ),
            affordance: ContextAffordance {
                text: "当日屏幕世界投影，可用于按日期查证".to_string(),
            },
            read: true,
            write: false,
        },
        ContextEntry {
            provider: PROVIDER,
            root_alias: "world".to_string(),
            display_path: "world/sessions/".to_string(),
            affordance: ContextAffordance {
                text: "secondary/debug 会话时间线目录，不默认作为第一检索入口".to_string(),
            },
            read: true,
            write: false,
        },
    ]
}
