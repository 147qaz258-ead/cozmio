//! Context Bundle Builder — entrypoint assembly for the Recall Agent.
//!
//! Assembles a small Markdown entrypoint map for the Recall Agent's
//! system prompt.
//!
//! The bundle replaces the `<world-snapshot>` placeholder in `system.md`
//! with file paths, roles, and mechanical metadata so the model knows
//! what world facts exist and can use `read` / `grep` / `glob` to drill
//! deeper.
//!
//! Entrypoint Loading:
//!   L1 (always loaded):
//!     - Root/file roles + existence/mtime/byte counts
//!     - Latest concrete entrypoints for world/session/memory files
//!   L2/L3 (loaded by tool only — not injected):
//!     - world/current.md, world/days/*.md, world/sessions/*.md
//!     - memory/MEMORY.md, user.md, world.md, workflow.md, handoffs,
//!       compact summaries, project memory, branch/chunk files
//!
//! Profile and skills are NOT default-injected. They are available
//! via `read` / `grep` tools when the model needs them.
//!
//! Anchors:
//! - `docs/superpowers/plans/2026-06-02-stage1-14-runtime-context-compressor-and-progressive-loading-plan.md` RP-4
//! - `docs/superpowers/plans/2026-05-31-stage1-02-biological-memory-compression-plan.md` RP-1
//! - `docs/superpowers/specs/2026-05-31-stage1-context-compression-and-world-agent-design.md` §4
//!
//! Hard rules:
//! - No `FORBIDDEN_FIELDS` in output.
//! - No semantic interpretation — just entrypoints and mechanical facts.
//! - No model call — pure mechanical assembly.

use std::io::Read;
use std::path::{Path, PathBuf};

use crate::memory_runtime::model_memory_files::MEMORY_INDEX_FILE;

/// Maximum number of daily summary paths to list (L3).
const MAX_DAILY_PATHS: usize = 3;

/// Build a Markdown context bundle following the Consumption Ladder.
///
/// The bundle lists entrypoints; it does not inject world/memory file
/// bodies. Concrete evidence must be loaded by tools.
pub fn build_context_bundle(data_dir: &Path) -> String {
    build_context_bundle_for_session(data_dir, "default")
}

/// Build a context bundle with a specific session ID.
///
/// The session ID is used to find session-specific compact summaries
/// and session md files.
pub fn build_context_bundle_for_session(data_dir: &Path, session_id: &str) -> String {
    let memory_root = data_dir.join("memory");
    let world_root = data_dir.join("world");
    let mut parts: Vec<String> = Vec::new();

    // ---- World Workspace: Capability Root Index (Plan 15 RP-6) ----
    let roots_json_path = data_dir.join("capabilities").join("roots.json");
    if let Ok(roots_data) = std::fs::read_to_string(&roots_json_path) {
        if let Ok(manifest) = serde_json::from_str::<crate::memory_runtime::CapabilityManifest>(&roots_data) {
            let mut root_lines: Vec<String> = Vec::new();
            for root in &manifest.roots {
                let caps = match (root.read, root.write) {
                    (true, true) => "read/write",
                    (true, false) => "read-only",
                    (false, true) => "write-only",
                    (false, false) => "none",
                };
                root_lines.push(format!("- `{}/` — {}", root.alias, caps));
            }
            if !root_lines.is_empty() {
                parts.push(format!(
                    "## Capability Roots\n\n路径和权限来自根索引。根是物理能力，不是语义分类。\n\n{}",
                    root_lines.join("\n")
                ));
            }
        }
    }

    // ---- Minimal Root Contract (Plan 17 RP-3) ----
    // Tells the model what kind of container each root is.
    // No per-file metadata, no freshness claims, no semantic labels.
    // The model discovers files with glob and inspects them with read.
    parts.push(
        "## Runtime roots\n\n\
         - `world/`: projected evidence from captured screen/window/OCR material.\n\
         - `memory/`: read/write root for model-authored files.\n\
         - `traces/`: audit records for model/tool/runtime calls.\n\
         - `memory/packets/`: intermediate/backlog material, not final memory.\n"
            .to_string(),
    );

    // ---- RP-7: Screen Memory Discoverability ----
    // Tell the model about the screen_memory provenance convention without
    // pretending the current generic tools can read the SQLite database.
    let today = chrono::Local::now().format("%Y-%m-%d").to_string();
    let current_md_path = world_root.join("current.md");
    let day_md_path = world_root.join("days").join(format!("{}.md", today));
    let sessions_dir = world_root.join("sessions");
    let latest_session = find_latest_session_md(&sessions_dir);
    let sm_db_path = data_dir.join("screen_memory").join("screen_memory.db");

    let mut world_lines = vec![
        "## World Entrypoints".to_string(),
        String::new(),
        "- These are entrypoints only. Use `read`, `grep`, or `glob` to load evidence before answering questions about past activity.".to_string(),
        "- `screen_memory.db` is Bronze provenance; current generic model tools consume the markdown projections, not the SQLite file directly.".to_string(),
        file_entry_line(
            data_dir,
            &current_md_path,
            "current 30-minute screen/window/OCR projection",
        ),
        file_entry_line(
            data_dir,
            &day_md_path,
            "today's screen/window/OCR timeline",
        ),
        format!(
            "- `{}/` — session timelines; use `glob` then `read` for older sessions",
            tilde_path(&sessions_dir, data_dir)
        ),
    ];
    if let Some(ref path) = latest_session {
        world_lines.push(file_entry_line(data_dir, path, "latest known session timeline"));
    }
    world_lines.push(file_entry_line(
        data_dir,
        &sm_db_path,
        "Bronze SQLite provenance, not a default readable prompt body",
    ));
    parts.push(world_lines.join("\n"));

    // ---- Memory/file entrypoints ----
    let memory_index_path = memory_root.join(MEMORY_INDEX_FILE);
    let user_memory_path = memory_root.join("user.md");
    let world_memory_path = memory_root.join("world.md");
    let workflow_memory_path = memory_root.join("workflow.md");
    let project_path = memory_root.join("project.md");
    let time_index_latest = data_dir.join("world").join("time_index").join("latest.md");
    let handoff_dir = memory_root.join("handoffs").join(session_id);
    let latest_handoff = find_latest_handoff_md(&handoff_dir);
    let compact_dir = memory_root.join("compact").join(session_id);
    let latest_compact = find_latest_summary_md(&compact_dir);
    let session_summary = memory_root
        .join("session")
        .join(format!("{}.summary.md", session_id));

    let mut memory_lines = vec![
        "## Memory Entrypoints".to_string(),
        String::new(),
        "- Memory files are not injected by default. Read them only when the user's question needs that scope.".to_string(),
        file_entry_line(data_dir, &memory_index_path, "model-maintained memory index"),
        file_entry_line(data_dir, &user_memory_path, "long-term user preferences/profile"),
        file_entry_line(data_dir, &world_memory_path, "model-authored world notes"),
        file_entry_line(data_dir, &workflow_memory_path, "model-authored repeated workflow notes"),
        file_entry_line(data_dir, &project_path, "project memory"),
        file_entry_line(data_dir, &time_index_latest, "mechanical time index"),
        file_entry_line(data_dir, &session_summary, "current session summary"),
    ];
    if let Some(ref path) = latest_handoff {
        memory_lines.push(file_entry_line(data_dir, path, "latest handoff packet"));
    }
    if let Some(ref path) = latest_compact {
        memory_lines.push(file_entry_line(data_dir, path, "latest compact summary"));
    }
    parts.push(memory_lines.join("\n"));

    // Branch index metadata from tree_index.json. It lists branch/chunk
    // addresses only; branch content itself is tool-loaded.
    if let Some(branch_index) = render_branch_index_metadata(data_dir, &memory_root) {
        parts.push(branch_index);
    }

    // ---- Long-term summary paths ----
    let daily_dir = memory_root.join("daily");
    let daily_paths = find_recent_daily_summaries(&daily_dir, MAX_DAILY_PATHS);
    if !daily_paths.is_empty() {
        let mut daily_lines = vec!["## 可查长期文件\n".to_string()];
        daily_lines.push("Daily summaries:".to_string());
        for p in &daily_paths {
            daily_lines.push(format!("- {}", tilde_path(p, data_dir)));
        }
        parts.push(daily_lines.join("\n"));
    }

    parts.join("\n\n")
}

fn render_branch_index_metadata(data_dir: &Path, memory_root: &Path) -> Option<String> {
    let tree_index_path = memory_root.join("tree_index.json");
    let data = std::fs::read_to_string(&tree_index_path).ok()?;
    let idx = serde_json::from_str::<serde_json::Value>(&data).ok()?;
    let branches = idx
        .get("branches")
        .and_then(|b| b.as_array())
        .map(|a| {
            a.iter()
                .take(12)
                .filter_map(|entry| {
                    let path = entry.get("path")?.as_str()?;
                    let size = entry.get("byte_size").and_then(|v| v.as_u64()).unwrap_or(0);
                    let refs = entry
                        .get("source_ref_count")
                        .and_then(|v| v.as_u64())
                        .unwrap_or(0);
                    Some(format!("- {} ({:.1} KB, {} refs)", path, size as f64 / 1024.0, refs))
                })
                .collect::<Vec<_>>()
                .join("\n")
        })
        .unwrap_or_default();
    if branches.is_empty() {
        return None;
    }
    Some(format!(
        "## Branch Index\n\n来源：{}\n{}",
        tilde_path(&tree_index_path, data_dir),
        branches
    ))
}

fn file_entry_line(data_dir: &Path, path: &Path, role: &str) -> String {
    let display = tilde_path(path, data_dir);
    match std::fs::metadata(path) {
        Ok(meta) => {
            let mtime = meta
                .modified()
                .ok()
                .map(|t| {
                    let dt: chrono::DateTime<chrono::Local> = t.into();
                    dt.to_rfc3339_opts(chrono::SecondsFormat::Secs, false)
                })
                .unwrap_or_else(|| "unknown".to_string());
            let event_count = read_event_count_prefix(path)
                .map(|count| format!(", event_count={}", count))
                .unwrap_or_default();
            format!(
                "- `{}` — {} (exists, {} bytes, mtime={}{}).",
                display,
                role,
                meta.len(),
                mtime,
                event_count
            )
        }
        Err(_) => format!("- `{}` — {} (missing).", display, role),
    }
}

fn read_event_count_prefix(path: &Path) -> Option<String> {
    let mut file = std::fs::File::open(path).ok()?;
    let mut buf = vec![0u8; 4096];
    let n = file.read(&mut buf).ok()?;
    let prefix = String::from_utf8_lossy(&buf[..n]);
    prefix.lines().find_map(|line| {
        let value = line.strip_prefix("event_count:")?.trim();
        if value.is_empty() {
            None
        } else {
            Some(value.to_string())
        }
    })
}

/// Find the most recent `.summary.md` file in a directory.
fn find_latest_summary_md(dir: &Path) -> Option<PathBuf> {
    let entries = std::fs::read_dir(dir).ok()?;
    let mut summaries: Vec<PathBuf> = entries
        .filter_map(|e| e.ok())
        .map(|e| e.path())
        .filter(|p| {
            p.extension().map(|e| e == "md").unwrap_or(false)
                && p.file_stem()
                    .and_then(|s| s.to_str())
                    .map(|s| s.ends_with(".summary"))
                    .unwrap_or(false)
        })
        .collect();
    summaries.sort();
    summaries.pop()
}

/// Find the most recent session `.md` file in a directory.
fn find_latest_session_md(sessions_dir: &Path) -> Option<PathBuf> {
    let entries = std::fs::read_dir(sessions_dir).ok()?;
    let mut files: Vec<(PathBuf, std::time::SystemTime)> = entries
        .filter_map(|entry| {
            let entry = entry.ok()?;
            let path = entry.path();
            if path.extension().map(|e| e == "md").unwrap_or(false) {
                let mtime = entry.metadata().ok()?.modified().ok()?;
                Some((path, mtime))
            } else {
                None
            }
        })
        .collect();
    files.sort_by(|a, b| b.1.cmp(&a.1));
    files.into_iter().next().map(|(p, _)| p)
}

/// Find recent daily summary paths, sorted by name descending (newest first).
fn find_recent_daily_summaries(daily_dir: &Path, max_count: usize) -> Vec<PathBuf> {
    let entries = match std::fs::read_dir(daily_dir) {
        Ok(e) => e,
        Err(_) => return Vec::new(),
    };
    let mut files: Vec<PathBuf> = entries
        .filter_map(|e| e.ok())
        .map(|e| e.path())
        .filter(|p| {
            p.extension().map(|e| e == "md").unwrap_or(false)
                && p.file_stem()
                    .and_then(|s| s.to_str())
                    .map(|s| s.ends_with(".summary"))
                    .unwrap_or(false)
        })
        .collect();
    files.sort();
    files.reverse();
    files.into_iter().take(max_count).collect()
}

/// Find the latest handoff `.md` file in a session's handoff directory.
/// Excludes `.packet.json` and `.prompt.md` files.
fn find_latest_handoff_md(handoff_dir: &Path) -> Option<PathBuf> {
    let entries = std::fs::read_dir(handoff_dir).ok()?;
    let mut files: Vec<PathBuf> = entries
        .filter_map(|e| e.ok())
        .map(|e| e.path())
        .filter(|p| {
            p.extension().map(|e| e == "md").unwrap_or(false)
                && !p
                    .file_stem()
                    .and_then(|s| s.to_str())
                    .map(|s| s.ends_with(".packet") || s.ends_with(".prompt"))
                    .unwrap_or(false)
        })
        .collect();
    files.sort();
    files.pop()
}

/// Convert an absolute path to a tilde-relative path for display.
fn tilde_path(path: &Path, data_dir: &Path) -> String {
    let path_str = path.display().to_string();
    let data_str = data_dir.display().to_string();
    if let Some(rest) = path_str.strip_prefix(&data_str) {
        let rest = rest.trim_start_matches('\\').trim_start_matches('/');
        format!("~/.cozmio/{}", rest)
    } else {
        path_str
    }
}

/// Replace the `<world-snapshot>` placeholder in the system prompt
/// with the actual context bundle content.
pub fn inject_context_bundle(prompt: &str, bundle: &str) -> String {
    let start_tag = "<world-snapshot>";
    let end_tag = "</world-snapshot>";

    let start = prompt.find(start_tag);
    let end = prompt.find(end_tag);

    match (start, end) {
        (Some(s), Some(e)) if s < e => {
            let before = &prompt[..s];
            let after = &prompt[e + end_tag.len()..];
            format!(
                "{}<world-snapshot>\n{}\n</world-snapshot>{}",
                before, bundle, after
            )
        }
        _ => {
            log::warn!(
                "[context_bundle] <world-snapshot> placeholder not found in system prompt"
            );
            prompt.to_string()
        }
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn build_context_bundle_lists_current_md_without_body() {
        let tmp = tempfile::tempdir().unwrap();
        let world = tmp.path().join("world");
        std::fs::create_dir_all(&world).unwrap();
        std::fs::write(
            world.join("current.md"),
            "---\nevent_count: 5\n---\n\n## 12:00:00 WindowChange\nwindow_title: VS Code\n",
        )
        .unwrap();

        let bundle = build_context_bundle(tmp.path());
        assert!(bundle.contains("World Entrypoints"));
        assert!(bundle.contains("current.md"));
        assert!(bundle.contains("event_count=5"));
        assert!(!bundle.contains("VS Code"));
    }

    #[test]
    fn build_context_bundle_lists_memory_files_but_not_memory_bodies() {
        let tmp = tempfile::tempdir().unwrap();
        let memory = tmp.path().join("memory");
        std::fs::create_dir_all(&memory).unwrap();
        std::fs::write(
            memory.join("MEMORY.md"),
            "# MEMORY\n\n- USER.md — User profile and preferences\n",
        )
        .unwrap();
        std::fs::write(
            memory.join("USER.md"),
            "用户明确说过：不要让程序替模型判断语义。\n",
        )
        .unwrap();

        let bundle = build_context_bundle(tmp.path());
        assert!(bundle.contains("Memory Entrypoints"));
        assert!(bundle.contains("MEMORY.md"));
        assert!(bundle.contains("user.md"));
        assert!(!bundle.contains("User profile and preferences"));
        assert!(
            !bundle.contains("不要让程序替模型判断语义"),
            "USER.md body must be read on demand, not default-injected"
        );
    }

    #[test]
    fn build_context_bundle_does_not_default_inject_spine_or_core() {
        let tmp = tempfile::tempdir().unwrap();
        let memory = tmp.path().join("memory");
        std::fs::create_dir_all(&memory).unwrap();
        std::fs::write(memory.join("spine.md"), "# Spine\n\nold spine content\n").unwrap();
        std::fs::write(memory.join("core.md"), "# Core\n\nold core content\n").unwrap();

        let bundle = build_context_bundle(tmp.path());
        assert!(!bundle.contains("old spine content"));
        assert!(!bundle.contains("old core content"));
    }

    #[test]
    fn build_context_bundle_lists_compact_summary_without_body() {
        let tmp = tempfile::tempdir().unwrap();
        let compact_dir = tmp
            .path()
            .join("memory")
            .join("compact")
            .join("sess-1");
        std::fs::create_dir_all(&compact_dir).unwrap();
        std::fs::write(
            compact_dir.join("c-001.summary.md"),
            "# Context Compact Summary\n\nsource_refs: []\nsession_id: sess-1\n\n用户在测试压缩。\n",
        )
        .unwrap();

        let bundle = build_context_bundle_for_session(tmp.path(), "sess-1");
        assert!(bundle.contains("c-001.summary.md"));
        assert!(bundle.contains("latest compact summary"));
        assert!(!bundle.contains("用户在测试压缩"));
    }

    #[test]
    fn build_context_bundle_lists_session_summary_without_body() {
        let tmp = tempfile::tempdir().unwrap();
        let session_dir = tmp.path().join("memory").join("session");
        std::fs::create_dir_all(&session_dir).unwrap();
        std::fs::write(
            session_dir.join("sess-1.summary.md"),
            "# Session Summary\n\n会话内容摘要。\n",
        )
        .unwrap();

        let bundle = build_context_bundle_for_session(tmp.path(), "sess-1");
        assert!(bundle.contains("sess-1.summary.md"));
        assert!(bundle.contains("current session summary"));
        assert!(!bundle.contains("会话内容摘要"));
    }

    #[test]
    fn build_context_bundle_lists_daily_paths() {
        let tmp = tempfile::tempdir().unwrap();
        let daily_dir = tmp.path().join("memory").join("daily");
        std::fs::create_dir_all(&daily_dir).unwrap();
        std::fs::write(
            daily_dir.join("2026-05-31.summary.md"),
            "# Daily Summary\n\n今天。\n",
        )
        .unwrap();

        let bundle = build_context_bundle(tmp.path());
        assert!(bundle.contains("2026-05-31.summary.md"));
    }

    #[test]
    fn build_context_bundle_does_not_default_inject_profile_and_skills() {
        let tmp = tempfile::tempdir().unwrap();
        let memory = tmp.path().join("memory");
        let skills = memory.join("skills");
        std::fs::create_dir_all(&skills).unwrap();
        std::fs::write(memory.join("profile.md"), "# Profile").unwrap();
        std::fs::write(skills.join("coding.md"), "# Coding").unwrap();

        let bundle = build_context_bundle(tmp.path());
        assert!(!bundle.contains("profile.md"));
        assert!(!bundle.contains("skills/coding.md"));
    }

    #[test]
    fn build_context_bundle_has_minimal_root_contract() {
        let tmp = tempfile::tempdir().unwrap();
        let bundle = build_context_bundle(tmp.path());
        assert!(bundle.contains("## Runtime roots"));
        assert!(bundle.contains("`world/`"));
        assert!(bundle.contains("`memory/`"));
        assert!(bundle.contains("`traces/`"));
    }

    #[test]
    fn build_context_bundle_empty_when_no_files() {
        let tmp = tempfile::tempdir().unwrap();
        let bundle = build_context_bundle(tmp.path());
        assert!(bundle.contains("## Runtime roots"));
    }

    #[test]
    fn build_context_bundle_no_forbidden_field_names() {
        let tmp = tempfile::tempdir().unwrap();
        let world = tmp.path().join("world");
        std::fs::create_dir_all(&world).unwrap();
        std::fs::write(world.join("current.md"), "event_count: 1\n").unwrap();

        let bundle = build_context_bundle(tmp.path());
        for forbidden in [
            "is_oscillating",
            "just_arrived",
            "last_switch_direction",
            "stuck",
            "task_stage",
            "user_intent",
            "workspace_hint",
            "urgency",
            "importance",
            "is_focused",
            "auto_remember_model_output",
        ] {
            assert!(
                !bundle.contains(forbidden),
                "FORBIDDEN field '{}' must not appear in context bundle",
                forbidden
            );
        }
    }

    #[test]
    fn build_context_bundle_does_not_contain_old_field_names() {
        let tmp = tempfile::tempdir().unwrap();
        let bundle = build_context_bundle(tmp.path());
        assert!(!bundle.contains("current_screen"));
        assert!(!bundle.contains("task_context"));
        assert!(!bundle.contains("long_term_memory"));
    }

    #[test]
    fn file_entry_line_reads_event_count_from_prefix_without_body() {
        let tmp = tempfile::tempdir().unwrap();
        let file = tmp.path().join("current.md");
        std::fs::write(&file, "---\nevent_count: 42\n---\n\nsecret body").unwrap();
        let result = file_entry_line(tmp.path(), &file, "current");
        assert!(result.contains("event_count=42"));
        assert!(result.contains("bytes"));
        assert!(!result.contains("secret body"));
    }

    #[test]
    fn file_entry_line_marks_empty_file_without_body() {
        let tmp = tempfile::tempdir().unwrap();
        let file = tmp.path().join("empty.md");
        std::fs::write(&file, "").unwrap();
        let result = file_entry_line(tmp.path(), &file, "empty");
        assert!(result.contains("exists"));
        assert!(result.contains("0 bytes"));
    }

    #[test]
    fn file_entry_line_marks_missing_file() {
        let tmp = tempfile::tempdir().unwrap();
        let result = file_entry_line(tmp.path(), &tmp.path().join("nope.md"), "missing");
        assert!(result.contains("missing"));
    }

    #[test]
    fn inject_context_bundle_replaces_placeholder() {
        let prompt = "Hello\n<world-snapshot>\n（保留位）\n</world-snapshot>\nWorld";
        let bundle = "## 世界快照\n\nactual content";
        let result = inject_context_bundle(prompt, bundle);
        assert!(result.contains("actual content"));
        assert!(!result.contains("保留位"));
        assert!(result.contains("<world-snapshot>"));
        assert!(result.contains("</world-snapshot>"));
    }

    #[test]
    fn inject_context_bundle_noop_when_placeholder_missing() {
        let prompt = "No placeholder here";
        let bundle = "content";
        let result = inject_context_bundle(prompt, bundle);
        assert_eq!(result, "No placeholder here");
    }

    #[test]
    fn build_context_bundle_session_specific_compact() {
        let tmp = tempfile::tempdir().unwrap();
        // Create compact for sess-A
        let compact_a = tmp
            .path()
            .join("memory")
            .join("compact")
            .join("sess-A");
        std::fs::create_dir_all(&compact_a).unwrap();
        std::fs::write(
            compact_a.join("c-001.summary.md"),
            "# Summary\n\nsession A compact\n",
        )
        .unwrap();

        // Create compact for sess-B
        let compact_b = tmp
            .path()
            .join("memory")
            .join("compact")
            .join("sess-B");
        std::fs::create_dir_all(&compact_b).unwrap();
        std::fs::write(
            compact_b.join("c-002.summary.md"),
            "# Summary\n\nsession B compact\n",
        )
        .unwrap();

        // Requesting sess-A should only show sess-A compact entrypoint.
        let bundle = build_context_bundle_for_session(tmp.path(), "sess-A");
        assert!(bundle.contains("c-001.summary.md"));
        assert!(!bundle.contains("session A compact"));
        assert!(!bundle.contains("session B compact"));
    }

    #[test]
    fn build_context_bundle_excludes_huge_day_files() {
        let tmp = tempfile::tempdir().unwrap();
        let world = tmp.path().join("world");
        let days = world.join("days");
        std::fs::create_dir_all(&days).unwrap();
        // Create a 100KB day file
        std::fs::write(days.join("2026-05-28.md"), "x".repeat(100_000)).unwrap();

        let bundle = build_context_bundle(tmp.path());
        // The day file should NOT be directly included in the bundle
        assert!(
            !bundle.contains("xxxxx"),
            "huge day file must not be inlined"
        );
    }

    #[test]
    fn tilde_path_converts_correctly() {
        let data_dir = Path::new("C:\\Users\\test\\AppData\\Local\\cozmio");
        let full = Path::new("C:\\Users\\test\\AppData\\Local\\cozmio\\memory\\spine.md");
        assert_eq!(
            tilde_path(full, data_dir),
            "~/.cozmio/memory/spine.md"
        );
    }

    // ---- Project Memory tests ----

    #[test]
    fn build_context_bundle_lists_project_memory_without_content() {
        let tmp = tempfile::tempdir().unwrap();
        let memory = tmp.path().join("memory");
        std::fs::create_dir_all(&memory).unwrap();
        std::fs::write(
            memory.join("project.md"),
            "# Project Principles\n\nCode only passes facts.\n",
        )
        .unwrap();

        let bundle = build_context_bundle(tmp.path());
        assert!(bundle.contains("project.md"));
        assert!(bundle.contains("project memory"));
        assert!(!bundle.contains("Code only passes facts"));
    }

    #[test]
    fn build_context_bundle_lists_large_project_memory_without_content() {
        let tmp = tempfile::tempdir().unwrap();
        let memory = tmp.path().join("memory");
        std::fs::create_dir_all(&memory).unwrap();
        let large_content = "x".repeat(64 * 1024);
        std::fs::write(memory.join("project.md"), &large_content).unwrap();

        let bundle = build_context_bundle(tmp.path());
        assert!(bundle.contains("project.md"));
        assert!(
            !bundle.contains("xxxxx"),
            "large project memory must not be inlined"
        );
        assert!(bundle.contains("bytes"));
    }

    #[test]
    fn build_context_bundle_lists_project_memory_entry_when_missing() {
        let tmp = tempfile::tempdir().unwrap();
        // Don't create project.md.
        let bundle = build_context_bundle(tmp.path());
        assert!(
            bundle.contains("project.md"),
            "project memory entrypoint should still be visible"
        );
        assert!(bundle.contains("missing"));
    }

    #[test]
    fn build_context_bundle_project_memory_appears_after_memory_index_entry() {
        let tmp = tempfile::tempdir().unwrap();
        let memory = tmp.path().join("memory");
        std::fs::create_dir_all(&memory).unwrap();
        std::fs::write(memory.join("MEMORY.md"), "# MEMORY\n").unwrap();
        std::fs::write(memory.join("project.md"), "# Project\n\nproject content\n").unwrap();

        let bundle = build_context_bundle(tmp.path());
        let memory_index_pos = bundle.find("MEMORY.md").unwrap();
        let project_pos = bundle.find("project.md").unwrap();
        assert!(
            memory_index_pos < project_pos,
            "Project Memory must appear after MEMORY.md"
        );
    }

    #[test]
    fn build_context_bundle_does_not_add_state_or_memory_entrance_sections() {
        let tmp = tempfile::tempdir().unwrap();
        let world = tmp.path().join("world");
        let memory = tmp.path().join("memory");
        std::fs::create_dir_all(&world).unwrap();
        std::fs::create_dir_all(memory.join("branches")).unwrap();
        std::fs::write(world.join("current.md"), "# content\n").unwrap();

        let bundle = build_context_bundle(tmp.path());
        assert!(!bundle.contains("你当前所在的世界"));
        assert!(!bundle.contains("最新写入时间"));
        assert!(!bundle.contains("长期记忆入口"));
        assert!(!bundle.contains("memory/branches/ (0 个入口)"));
    }

    #[test]
    fn build_context_bundle_project_memory_no_forbidden_fields() {
        let tmp = tempfile::tempdir().unwrap();
        let memory = tmp.path().join("memory");
        std::fs::create_dir_all(&memory).unwrap();
        std::fs::write(memory.join("project.md"), "# Project\n\ntest\n").unwrap();

        let bundle = build_context_bundle(tmp.path());
        for forbidden in [
            "is_oscillating",
            "just_arrived",
            "last_switch_direction",
            "stuck",
            "task_stage",
            "user_intent",
            "workspace_hint",
            "urgency",
            "importance",
            "is_focused",
            "auto_remember_model_output",
        ] {
            assert!(
                !bundle.contains(forbidden),
                "FORBIDDEN field '{}' must not appear in context bundle",
                forbidden
            );
        }
    }

    // ---- Minimal Root Contract tests (Plan 17) ----

    #[test]
    fn bundle_has_runtime_roots_section() {
        let tmp = tempfile::tempdir().unwrap();
        let bundle = build_context_bundle(tmp.path());
        assert!(bundle.contains("## Runtime roots"));
        assert!(bundle.contains("world/:"));
        assert!(bundle.contains("memory/:"));
        assert!(bundle.contains("traces/:"));
        assert!(bundle.contains("memory/packets/:"));
    }

    #[test]
    fn bundle_has_no_wide_file_index() {
        let tmp = tempfile::tempdir().unwrap();
        let memory = tmp.path().join("memory");
        std::fs::create_dir_all(&memory).unwrap();
        std::fs::write(memory.join("USER.md"), "").unwrap();

        let bundle = build_context_bundle(tmp.path());
        assert!(
            !bundle.contains("Wide File Index"),
            "old Wide File Index section must be removed"
        );
    }

    #[test]
    fn bundle_has_no_scaffold_file_listing() {
        let tmp = tempfile::tempdir().unwrap();
        let memory = tmp.path().join("memory");
        std::fs::create_dir_all(&memory).unwrap();
        std::fs::write(memory.join("USER.md"), "").unwrap();
        std::fs::write(memory.join("world.md"), "").unwrap();
        std::fs::write(memory.join("workflow.md"), "").unwrap();

        let bundle = build_context_bundle(tmp.path());
        // The runtime roots section should not list individual scaffold files
        let roots_start = bundle.find("## Runtime roots").unwrap();
        let roots_end = bundle[roots_start..].find("\n## ").map(|i| roots_start + i).unwrap_or(bundle.len());
        let roots_section = &bundle[roots_start..roots_end];
        assert!(!roots_section.contains("USER.md"));
        assert!(!roots_section.contains("world.md"));
        assert!(!roots_section.contains("workflow.md"));
    }

    #[test]
    fn runtime_roots_no_forbidden_fields() {
        let tmp = tempfile::tempdir().unwrap();
        let bundle = build_context_bundle(tmp.path());
        for forbidden in [
            "is_oscillating", "just_arrived", "last_switch_direction",
            "stuck", "task_stage", "user_intent", "workspace_hint",
            "urgency", "importance", "is_focused", "auto_remember_model_output",
            "useful", "useless", "important", "unimportant", "relevant", "irrelevant",
            "stale", "fresh", "active", "empty",
        ] {
            let roots_start = bundle.find("## Runtime roots").unwrap();
            let roots_end = bundle[roots_start..].find("\n## ").map(|i| roots_start + i).unwrap_or(bundle.len());
            let roots_section = &bundle[roots_start..roots_end];
            assert!(
                !roots_section.contains(forbidden),
                "FORBIDDEN field '{}' must not appear in runtime roots",
                forbidden
            );
        }
    }
}
