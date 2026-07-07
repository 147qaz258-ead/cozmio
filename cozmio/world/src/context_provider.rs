//! World Projector context provider.
//!
//! Declares the filesystem entrypoints that the Recall Agent can use
//! to access world-projected data. Each entry describes what kind of
//! query it supports, NOT facts about its content.

use std::path::Path;

use crate::paths::AppPaths;
use cozmio_core::context_types::{ContextAffordance, ContextEntry, ContextRoot};
use cozmio_perception::paths::ScreenMemoryPaths;
use cozmio_perception::storage::reader::{ScreenCoverage, ScreenMemoryReader};

/// Provider identifier for all world projector entries.
const PROVIDER: &str = "world_projector";

/// Return the context roots owned by the world projector.
///
/// Currently a single `world/` model-facing root covering all projected views.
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
/// - `world/terrain_packet.json` — LatentWorld attention terrain (Gold layer)
pub fn recall_context_entries(data_dir: &Path) -> Vec<ContextEntry> {
    let current_path = "world/current.md";
    let current_physical_path = "state/world/current.md";
    let day_path = format!("world/days/{}.md", chrono::Local::now().format("%Y-%m-%d"));
    let day_physical_path = format!(
        "state/world/days/{}.md",
        chrono::Local::now().format("%Y-%m-%d")
    );
    let screen_metadata = read_screen_coverage_metadata(data_dir);

    let app_paths = AppPaths::new(data_dir);
    let terrain_metadata = super::daemon::read_terrain_metadata(&app_paths.state.world);

    vec![
        ContextEntry {
            provider: PROVIDER,
            root_alias: "world".to_string(),
            display_path: current_path.to_string(),
            affordance: ContextAffordance {
                text: "最近屏幕世界投影，可用于查刚才发生过什么".to_string(),
            },
            mechanical_metadata: join_metadata(
                read_entry_header_metadata(data_dir, current_physical_path),
                screen_metadata.clone(),
            ),
            read: true,
            write: false,
        },
        ContextEntry {
            provider: PROVIDER,
            root_alias: "world".to_string(),
            display_path: day_path.clone(),
            affordance: ContextAffordance {
                text: "当日屏幕世界投影，可用于按日期查证".to_string(),
            },
            mechanical_metadata: join_metadata(
                read_entry_header_metadata(data_dir, &day_physical_path),
                screen_metadata,
            ),
            read: true,
            write: false,
        },
        ContextEntry {
            provider: PROVIDER,
            root_alias: "world".to_string(),
            display_path: "world/terrain_packet.json".to_string(),
            affordance: ContextAffordance {
                text: "注意力场三层消费格式，可用于查当前活跃区域和预测".to_string(),
            },
            mechanical_metadata: terrain_metadata,
            read: true,
            write: false,
        },
    ]
}

fn join_metadata(mut base: Vec<String>, extra: Vec<String>) -> Vec<String> {
    base.truncate(5);
    base.extend(extra);
    base.into_iter().take(8).collect()
}

fn read_screen_coverage_metadata(_data_dir: &Path) -> Vec<String> {
    let paths = ScreenMemoryPaths::default_paths();
    let db_path = paths.db_dir.join("screen_memory.db");
    let coverage = ScreenMemoryReader::new(&db_path)
        .coverage()
        .unwrap_or_default();
    render_screen_coverage_metadata(&coverage)
}

fn render_screen_coverage_metadata(coverage: &ScreenCoverage) -> Vec<String> {
    let mut out = vec![format!("screen_frame_count={}", coverage.frame_count)];
    if let Some(from_ts) = coverage.from_ts_ms {
        out.push(format!("screen_from_ts_ms={}", from_ts));
    }
    if let Some(to_ts) = coverage.to_ts_ms {
        out.push(format!("screen_to_ts_ms={}", to_ts));
    }
    out
}

fn read_entry_header_metadata(data_dir: &Path, rel_path: &str) -> Vec<String> {
    let Ok(text) = std::fs::read_to_string(data_dir.join(rel_path)) else {
        return Vec::new();
    };

    let mut lines = text.lines();
    let header_lines: Vec<&str> = if matches!(lines.next(), Some("---")) {
        lines.by_ref().take_while(|line| *line != "---").collect()
    } else {
        text.lines()
            .take_while(|line| {
                let trimmed = line.trim();
                !trimmed.is_empty() && !trimmed.starts_with('#')
            })
            .collect()
    };

    header_lines
        .into_iter()
        .filter_map(|line| {
            let trimmed = line.trim();
            let (key, value) = trimmed.split_once(':')?;
            let key = key.trim();
            let value = value.trim().trim_matches('"');
            if key.is_empty() || value.is_empty() {
                return None;
            }
            if !key
                .chars()
                .all(|c| c.is_ascii_alphanumeric() || c == '_' || c == '-')
            {
                return None;
            }
            if value.len() > 80 {
                return None;
            }
            Some(format!("{}={}", key, value))
        })
        .take(8)
        .collect()
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn context_roots_use_model_visible_world_alias() {
        let roots = recall_context_roots(Path::new("."));
        assert_eq!(roots.len(), 1);
        assert_eq!(roots[0].root_alias, "world");
    }

    #[test]
    fn context_entries_use_model_callable_world_paths() {
        let tmp = tempfile::tempdir().unwrap();
        let entries = recall_context_entries(tmp.path());
        let paths: Vec<&str> = entries
            .iter()
            .map(|entry| entry.display_path.as_str())
            .collect();

        assert!(paths.contains(&"world/current.md"));
        assert!(paths.contains(&"world/terrain_packet.json"));
        assert!(paths.iter().any(|path| path.starts_with("world/days/")));
        assert!(
            !paths.iter().any(|path| path.starts_with("state/world")),
            "world context must not expose legacy physical paths: {:?}",
            paths
        );
        assert!(
            !paths.iter().any(|path| path.starts_with("state/self")),
            "world context must not expose non-tool roots: {:?}",
            paths
        );
    }
}
