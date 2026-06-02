//! Context Bundle Builder — Progressive Loading assembly for the Recall Agent.
//!
//! Assembles world/session/compact/daily/handoff excerpts into
//! a Markdown context block for the Recall Agent's system prompt.
//!
//! The bundle replaces the `<world-snapshot>` placeholder in `system.md`
//! with actual file content so the model knows what world facts exist
//! and can use `read` / `grep` / `glob` to drill deeper.
//!
//! Progressive Loading (Plan 14 RP-4):
//!   L1 (always loaded):
//!     - Memory Spine excerpt (hard cap)
//!     - Branch index summary from tree_index.json
//!     - Latest handoff path + excerpt
//!     - Project memory meta (path + mtime + chars)
//!   L2 (loaded when under budget):
//!     - Small project memory full content
//!     - Session summary excerpt
//!     - Compact summary excerpt
//!     - Current world excerpt
//!   L3 (loaded by tool only — not injected):
//!     - Full branch / chunk / project memory / handoff
//!     - Raw world files (current.md, days/*.md, sessions/*.md)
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
//! - No semantic interpretation — just file excerpts.
//! - No model call — pure mechanical assembly.

use std::path::{Path, PathBuf};

// ---- Ladder caps ----

/// L-1: Maximum characters for context spine content.
const SPINE_MAX_CHARS: usize = 8_000;
/// L0: Maximum characters to include from `world/current.md`.
const CURRENT_MD_MAX_CHARS: usize = 2_000;
/// L1: Maximum characters to include from session `.md` file.
const SESSION_MD_MAX_CHARS: usize = 3_000;
/// L2: Maximum characters for compact summary.
const COMPACT_SUMMARY_MAX_CHARS: usize = 6_000;
/// L2: Maximum characters for session summary.
const SESSION_SUMMARY_MAX_CHARS: usize = 4_000;
/// Maximum number of daily summary paths to list (L3).
const MAX_DAILY_PATHS: usize = 3;
/// Maximum number of skill files to list (L4).
const MAX_SKILL_FILES: usize = 10;
/// Maximum characters for direct project memory injection.
/// Files larger than this are listed as path + mtime + char count only.
const PROJECT_MEMORY_INJECT_MAX_CHARS: usize = 8 * 1024;

/// Build a Markdown context bundle following the Consumption Ladder.
///
/// The bundle is structured as sections the model reads in order:
/// 1. Context Spine (stable entry point)
/// 2. Current world excerpt
/// 3. Current session excerpt
/// 4. Latest compact/session summaries
/// 5. Daily summary paths
/// 6. Profile/skills paths
/// 7. How-to-ground instructions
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

    // ---- L-1: Memory Spine (new) + Branch Index ----
    let spine_path = memory_root.join("spine.md");
    match read_truncated_chars(&spine_path, SPINE_MAX_CHARS) {
        Some(content) => {
            parts.push(format!(
                "## Memory Spine\n\n来源：{}\n{}",
                tilde_path(&spine_path, data_dir),
                content
            ));
        }
        None => {
            // Fallback: try old context_spine.md for backward compatibility
            let old_spine = memory_root.join("context_spine.md");
            match read_truncated_chars(&old_spine, SPINE_MAX_CHARS) {
                Some(content) => {
                    parts.push(format!(
                        "## Memory Spine (legacy)\n\n来源：{}\n{}",
                        tilde_path(&old_spine, data_dir),
                        content
                    ));
                }
                None => {
                    parts.push(
                        "## Memory Spine\n\n（spine.md 不存在。用 memory_runtime::bootstrap 创建。）\n"
                            .to_string(),
                    );
                }
            }
        }
    }

    // Branch index summary from tree_index.json
    let tree_index_path = memory_root.join("tree_index.json");
    if let Ok(data) = std::fs::read_to_string(&tree_index_path) {
        if let Ok(idx) = serde_json::from_str::<serde_json::Value>(&data) {
            let branches = idx
                .get("branches")
                .and_then(|b| b.as_array())
                .map(|a| {
                    a.iter()
                        .filter_map(|entry| {
                            let path = entry.get("path")?.as_str()?;
                            let size = entry.get("byte_size")?.as_u64()?;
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
            if !branches.is_empty() {
                parts.push(format!("## Branch Index\n\n{}", branches));
            }
        }
    }

    // ---- L1: Latest Handoff (Plan 14 RP-4) ----
    // Handoff summaries are model-generated context compressions from
    // previous turns. Always load the latest handoff path + excerpt.
    let handoff_dir = memory_root.join("handoffs").join(session_id);
    if let Some(handoff_path) = find_latest_handoff_md(&handoff_dir) {
        let excerpt = read_truncated_chars(&handoff_path, 2000);
        let mut handoff_section = format!(
            "## Latest Handoff\n\n来源：{}",
            tilde_path(&handoff_path, data_dir),
        );
        if let Some(ref content) = excerpt {
            handoff_section.push_str(&format!("\n{}", content));
        }
        parts.push(handoff_section);
    }

    // ---- Project Memory ----
    let project_path = memory_root.join("project.md");
    if project_path.exists() {
        match std::fs::metadata(&project_path) {
            Ok(meta) => {
                let char_count = std::fs::read_to_string(&project_path)
                    .map(|c| c.chars().count())
                    .unwrap_or(0);
                if char_count <= PROJECT_MEMORY_INJECT_MAX_CHARS {
                    // Small enough — inject full content.
                    if let Some(content) = read_truncated_chars(&project_path, PROJECT_MEMORY_INJECT_MAX_CHARS) {
                        parts.push(format!(
                            "## Project Memory\n\n来源：{}\n{}",
                            tilde_path(&project_path, data_dir),
                            content
                        ));
                    }
                } else {
                    // Too large — inject path + meta only.
                    let mtime_str = meta.modified()
                        .ok()
                        .and_then(|t| {
                            let dt: chrono::DateTime<chrono::Local> = t.into();
                            Some(dt.format("%Y-%m-%d %H:%M:%S").to_string())
                        })
                        .unwrap_or_else(|| "unknown".to_string());
                    parts.push(format!(
                        "## Project Memory\n\n来源：{} (mtime: {}, {} 字符)\n\n（project.md 超过 {} 字符，请用 read 工具查看。）",
                        tilde_path(&project_path, data_dir),
                        mtime_str,
                        char_count,
                        PROJECT_MEMORY_INJECT_MAX_CHARS
                    ));
                }
            }
            Err(_) => {
                // Can't read metadata — list path only.
                parts.push(format!(
                    "## Project Memory\n\n来源：{}\n",
                    tilde_path(&project_path, data_dir)
                ));
            }
        }
    }

    // ---- L0: Current world excerpt ----
    let current_path = world_root.join("current.md");
    match read_truncated_chars(&current_path, CURRENT_MD_MAX_CHARS) {
        Some(content) => {
            parts.push(format!(
                "## 当前世界\n\n来源：{}\n{}",
                tilde_path(&current_path, data_dir),
                content
            ));
        }
        None => {
            parts.push("## 当前世界\n\n（暂无屏幕活动记录。）\n".to_string());
        }
    }

    // ---- L1: Current session excerpt ----
    let session_md = world_root
        .join("sessions")
        .join(format!("{}.md", session_id));
    match read_truncated_chars(&session_md, SESSION_MD_MAX_CHARS) {
        Some(content) => {
            parts.push(format!(
                "## 本会话最近内容\n\n来源：{}\n{}",
                tilde_path(&session_md, data_dir),
                content
            ));
        }
        None => {
            // Fallback: try to find any recent session
            let sessions_dir = world_root.join("sessions");
            let recent = find_latest_session_md(&sessions_dir);
            if let Some(ref path) = recent {
                if let Some(content) = read_truncated_chars(path, SESSION_MD_MAX_CHARS) {
                    parts.push(format!(
                        "## 本会话最近内容\n\n来源：{}\n{}",
                        tilde_path(path, data_dir),
                        content
                    ));
                }
            }
        }
    }

    // ---- L2: Compact + session summaries ----
    let mut summary_parts: Vec<String> = Vec::new();

    // Latest compact summary for this session
    let compact_dir = memory_root.join("compact").join(session_id);
    if let Some(compact_path) = find_latest_summary_md(&compact_dir) {
        if let Some(content) = read_truncated_chars(&compact_path, COMPACT_SUMMARY_MAX_CHARS) {
            summary_parts.push(format!(
                "### 压缩摘要\n\n来源：{}\n{}",
                tilde_path(&compact_path, data_dir),
                content
            ));
        }
    }

    // Session summary
    let session_summary = memory_root
        .join("session")
        .join(format!("{}.summary.md", session_id));
    if let Some(content) = read_truncated_chars(&session_summary, SESSION_SUMMARY_MAX_CHARS) {
        summary_parts.push(format!(
            "### 会话摘要\n\n来源：{}\n{}",
            tilde_path(&session_summary, data_dir),
            content
        ));
    }

    if !summary_parts.is_empty() {
        parts.push(format!(
            "## 已压缩上下文\n\n{}",
            summary_parts.join("\n\n")
        ));
    }

    // ---- L3: Daily summary paths ----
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

    // ---- Inhabited World Entry ----
    // Instead of an imperative checklist, we describe the world the agent
    // is already living in. The model decides whether/when to reach out.
    let current_path_ref = world_root.join("current.md");
    let current_freshness = freshness_description(&current_path_ref);
    let world_entry = format!(
        "\n## 你当前所在的世界\n\n\
         你现在在 Cozmio 的本地世界里。\n\n\
         原始世界证据的当前入口是：\n\
         ~/.cozmio/world/current.md\n\
         {}\n\n\
         今天的连续时间线在：\n\
         ~/.cozmio/world/days/{}.md\n\n\
         本会话的时间线在：\n\
         ~/.cozmio/world/sessions/<session-id>.md\n\n\
         这些文件是证据层，不是长期记忆入口。\
         当 Memory Spine 和 Branch Index 不能回答时，你可以伸手查看这些文件。\
         工具返回的是这个世界里的事实，不是结论。\n",
        current_freshness,
        chrono::Local::now().format("%Y-%m-%d"),
    );
    parts.push(world_entry);

    // ---- Memory Entrances ----
    let mut memory_lines: Vec<String> = Vec::new();
    memory_lines.push(format!("- {}", tilde_path(&spine_path, data_dir)));
    if tree_index_path.exists() {
        memory_lines.push(format!("- {}", tilde_path(&tree_index_path, data_dir)));
    }
    let branches_dir = memory_root.join("branches");
    if branches_dir.exists() {
        let count = std::fs::read_dir(&branches_dir)
            .ok()
            .map(|entries| entries.filter_map(|e| e.ok()).count())
            .unwrap_or(0);
        memory_lines.push(format!("- ~/.cozmio/memory/branches/ ({} 个入口)", count));
    }
    let chunks_dir = memory_root.join("chunks");
    if chunks_dir.exists() {
        let count = std::fs::read_dir(&chunks_dir)
            .ok()
            .map(|entries| entries.filter_map(|e| e.ok()).count())
            .unwrap_or(0);
        memory_lines.push(format!("- ~/.cozmio/memory/chunks/ ({} 个入口)", count));
    }
    // Latest curator run digest.
    let runs_dir = data_dir.join("memory").join("curator_runs");
    if let Some(latest_run) = find_latest_run_digest(&runs_dir) {
        memory_lines.push(format!(
            "- 最近一次记忆整理：{}",
            tilde_path(&latest_run, data_dir)
        ));
    }
    if !memory_lines.is_empty() {
        parts.push(format!(
            "## 你已经拥有的长期记忆入口\n\n{}",
            memory_lines.join("\n")
        ));
    }

    if parts.is_empty() {
        "（世界文件为空，尚未记录任何屏幕活动。）".to_string()
    } else {
        parts.join("\n\n")
    }
}

/// Read a file, truncating to `max_chars` (char-boundary safe).
/// Returns `None` if the file doesn't exist or is empty.
fn read_truncated_chars(path: &Path, max_chars: usize) -> Option<String> {
    let content = std::fs::read_to_string(path).ok()?;
    if content.trim().is_empty() {
        return None;
    }
    let char_count = content.chars().count();
    if char_count <= max_chars {
        Some(content)
    } else {
        let truncated: String = content.chars().take(max_chars).collect();
        Some(format!(
            "{}…\n\n<!-- truncated at {} chars -->",
            truncated, max_chars
        ))
    }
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

/// Find skill `.md` files in the skills directory.
fn find_skill_files(skills_dir: &Path, max_count: usize) -> Vec<PathBuf> {
    let entries = match std::fs::read_dir(skills_dir) {
        Ok(e) => e,
        Err(_) => return Vec::new(),
    };
    let mut files: Vec<PathBuf> = entries
        .filter_map(|e| e.ok())
        .map(|e| e.path())
        .filter(|p| p.extension().map(|e| e == "md").unwrap_or(false))
        .collect();
    files.sort();
    files.into_iter().take(max_count).collect()
}

/// Describe the freshness of a file as a mechanical fact.
/// Returns a human-readable string like "最新写入时间是 2 分钟前" or
/// "该文件不存在" for the inhabited world entry.
fn freshness_description(path: &Path) -> String {
    match std::fs::metadata(path) {
        Ok(meta) => match meta.modified() {
            Ok(mtime) => {
                let now = std::time::SystemTime::now();
                let age = now.duration_since(mtime).unwrap_or_default();
                let secs = age.as_secs();
                if secs < 60 {
                    format!("最新写入时间是 {} 秒前。", secs)
                } else if secs < 3600 {
                    format!("最新写入时间是 {} 分钟前。", secs / 60)
                } else {
                    format!("最新写入时间是 {} 小时前。", secs / 3600)
                }
            }
            Err(_) => "（无法读取文件修改时间。）".to_string(),
        },
        Err(_) => "（该文件尚不存在。）".to_string(),
    }
}

/// Find the latest run digest in `memory_curator/runs/`.
fn find_latest_run_digest(runs_dir: &Path) -> Option<PathBuf> {
    let entries = std::fs::read_dir(runs_dir).ok()?;
    let mut files: Vec<PathBuf> = entries
        .filter_map(|e| e.ok())
        .map(|e| e.path())
        .filter(|p| p.extension().map(|e| e == "md").unwrap_or(false))
        .collect();
    files.sort();
    files.pop()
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
    fn build_context_bundle_reads_current_md() {
        let tmp = tempfile::tempdir().unwrap();
        let world = tmp.path().join("world");
        std::fs::create_dir_all(&world).unwrap();
        std::fs::write(
            world.join("current.md"),
            "---\nevent_count: 5\n---\n\n## 12:00:00 WindowChange\nwindow_title: VS Code\n",
        )
        .unwrap();

        let bundle = build_context_bundle(tmp.path());
        assert!(bundle.contains("当前世界"));
        assert!(bundle.contains("event_count: 5"));
        assert!(bundle.contains("VS Code"));
    }

    #[test]
    fn build_context_bundle_includes_spine_when_present() {
        let tmp = tempfile::tempdir().unwrap();
        let memory = tmp.path().join("memory");
        std::fs::create_dir_all(&memory).unwrap();
        std::fs::write(
            memory.join("spine.md"),
            "# Memory Spine\n\ngenerated_at: 2026-05-31\n\n## Now\n\n- test entry\n",
        )
        .unwrap();

        let bundle = build_context_bundle(tmp.path());
        assert!(bundle.contains("Memory Spine"));
        assert!(bundle.contains("test entry"));
    }

    #[test]
    fn build_context_bundle_includes_compact_summary() {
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
        assert!(bundle.contains("已压缩上下文"));
        assert!(bundle.contains("压缩摘要"));
        assert!(bundle.contains("用户在测试压缩"));
    }

    #[test]
    fn build_context_bundle_includes_session_summary() {
        let tmp = tempfile::tempdir().unwrap();
        let session_dir = tmp.path().join("memory").join("session");
        std::fs::create_dir_all(&session_dir).unwrap();
        std::fs::write(
            session_dir.join("sess-1.summary.md"),
            "# Session Summary\n\n会话内容摘要。\n",
        )
        .unwrap();

        let bundle = build_context_bundle_for_session(tmp.path(), "sess-1");
        assert!(bundle.contains("会话摘要"));
        assert!(bundle.contains("会话内容摘要"));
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
    fn build_context_bundle_lists_profile_and_skills() {
        let tmp = tempfile::tempdir().unwrap();
        let memory = tmp.path().join("memory");
        let skills = memory.join("skills");
        std::fs::create_dir_all(&skills).unwrap();
        std::fs::write(memory.join("profile.md"), "# Profile").unwrap();
        std::fs::write(skills.join("coding.md"), "# Coding").unwrap();

        let bundle = build_context_bundle(tmp.path());
        assert!(bundle.contains("profile.md"));
        assert!(bundle.contains("skills/coding.md"));
    }

    #[test]
    fn build_context_bundle_has_inhabited_world_entry() {
        let tmp = tempfile::tempdir().unwrap();
        let bundle = build_context_bundle(tmp.path());
        assert!(bundle.contains("你当前所在的世界"));
        assert!(bundle.contains("~/.cozmio/world/current.md"));
        assert!(bundle.contains("伸手查看"));
        assert!(bundle.contains("world/days"));
    }

    #[test]
    fn build_context_bundle_empty_when_no_files() {
        let tmp = tempfile::tempdir().unwrap();
        let bundle = build_context_bundle(tmp.path());
        // Should have at least the spine placeholder and inhabited world entry
        assert!(
            bundle.contains("暂无") || bundle.contains("不存在") || bundle.contains("你当前所在的世界")
        );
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
    fn read_truncated_chars_respects_char_boundaries() {
        let tmp = tempfile::tempdir().unwrap();
        let file = tmp.path().join("test.md");
        // Multi-byte Chinese characters
        std::fs::write(&file, "你好世界测试内容").unwrap();
        let result = read_truncated_chars(&file, 4).unwrap();
        assert!(result.starts_with("你好世界"));
        assert!(result.contains("truncated"));
    }

    #[test]
    fn read_truncated_chars_returns_none_for_empty() {
        let tmp = tempfile::tempdir().unwrap();
        let file = tmp.path().join("empty.md");
        std::fs::write(&file, "").unwrap();
        assert!(read_truncated_chars(&file, 100).is_none());
    }

    #[test]
    fn read_truncated_chars_returns_none_for_missing() {
        let tmp = tempfile::tempdir().unwrap();
        assert!(read_truncated_chars(&tmp.path().join("nope.md"), 100).is_none());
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

        // Requesting sess-A should only show sess-A compact
        let bundle = build_context_bundle_for_session(tmp.path(), "sess-A");
        assert!(bundle.contains("session A compact"));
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
    fn build_context_bundle_includes_small_project_memory_content() {
        let tmp = tempfile::tempdir().unwrap();
        let memory = tmp.path().join("memory");
        std::fs::create_dir_all(&memory).unwrap();
        std::fs::write(
            memory.join("project.md"),
            "# Project Principles\n\nCode only passes facts.\n",
        )
        .unwrap();

        let bundle = build_context_bundle(tmp.path());
        assert!(bundle.contains("Project Memory"));
        assert!(bundle.contains("Code only passes facts"));
    }

    #[test]
    fn build_context_bundle_includes_project_memory_path_when_large() {
        let tmp = tempfile::tempdir().unwrap();
        let memory = tmp.path().join("memory");
        std::fs::create_dir_all(&memory).unwrap();
        // Create a project.md larger than PROJECT_MEMORY_INJECT_MAX_CHARS.
        let large_content = "x".repeat(PROJECT_MEMORY_INJECT_MAX_CHARS + 1000);
        std::fs::write(memory.join("project.md"), &large_content).unwrap();

        let bundle = build_context_bundle(tmp.path());
        assert!(bundle.contains("Project Memory"));
        assert!(bundle.contains("project.md"));
        assert!(
            !bundle.contains("xxxxx"),
            "large project memory must not be inlined"
        );
        assert!(bundle.contains("请用 read 工具查看"));
    }

    #[test]
    fn build_context_bundle_no_project_memory_section_when_missing() {
        let tmp = tempfile::tempdir().unwrap();
        // Don't create project.md.
        let bundle = build_context_bundle(tmp.path());
        assert!(
            !bundle.contains("Project Memory"),
            "no Project Memory section when file doesn't exist"
        );
    }

    #[test]
    fn build_context_bundle_project_memory_appear_after_spine() {
        let tmp = tempfile::tempdir().unwrap();
        let memory = tmp.path().join("memory");
        std::fs::create_dir_all(&memory).unwrap();
        std::fs::write(memory.join("spine.md"), "# Spine\n\nspine content\n").unwrap();
        std::fs::write(memory.join("project.md"), "# Project\n\nproject content\n").unwrap();

        let bundle = build_context_bundle(tmp.path());
        let spine_pos = bundle.find("Memory Spine").unwrap();
        let project_pos = bundle.find("Project Memory").unwrap();
        assert!(
            spine_pos < project_pos,
            "Project Memory must appear after Context Spine"
        );
    }

    #[test]
    fn build_context_bundle_inhabited_world_shows_freshness_fact() {
        let tmp = tempfile::tempdir().unwrap();
        let world = tmp.path().join("world");
        std::fs::create_dir_all(&world).unwrap();
        std::fs::write(world.join("current.md"), "# content\n").unwrap();

        let bundle = build_context_bundle(tmp.path());
        // Should show some freshness fact (seconds ago).
        assert!(
            bundle.contains("秒前") || bundle.contains("分钟前"),
            "inhabited world entry must show freshness fact"
        );
    }

    #[test]
    fn build_context_bundle_lists_memory_entrances() {
        let tmp = tempfile::tempdir().unwrap();
        let memory = tmp.path().join("memory");
        let facts = memory.join("facts");
        std::fs::create_dir_all(&facts).unwrap();
        std::fs::write(memory.join("profile.md"), "# Profile\n").unwrap();
        std::fs::write(facts.join("one.md"), "# Fact\n").unwrap();

        let bundle = build_context_bundle(tmp.path());
        assert!(bundle.contains("长期记忆入口"));
        assert!(bundle.contains("profile.md"));
        assert!(bundle.contains("facts/"));
        assert!(bundle.contains("1 个文件"));
    }

    #[test]
    fn freshness_description_reports_seconds_for_recent_file() {
        let tmp = tempfile::tempdir().unwrap();
        let file = tmp.path().join("test.md");
        std::fs::write(&file, "content").unwrap();
        let desc = freshness_description(&file);
        assert!(desc.contains("秒前") || desc.contains("分钟前"));
    }

    #[test]
    fn freshness_description_handles_missing_file() {
        let tmp = tempfile::tempdir().unwrap();
        let desc = freshness_description(&tmp.path().join("missing.md"));
        assert!(desc.contains("尚不存在"));
    }

    #[test]
    fn find_latest_run_digest_returns_newest() {
        let tmp = tempfile::tempdir().unwrap();
        let runs = tmp.path().join("runs");
        std::fs::create_dir_all(&runs).unwrap();
        std::fs::write(runs.join("run-a.md"), "# Run A\n").unwrap();
        std::fs::write(runs.join("run-b.md"), "# Run B\n").unwrap();
        let latest = find_latest_run_digest(&runs);
        assert!(latest.is_some());
        // Should be the last one alphabetically (run-b.md).
        assert!(latest.unwrap().ends_with("run-b.md"));
    }

    #[test]
    fn find_latest_run_digest_returns_none_for_empty() {
        let tmp = tempfile::tempdir().unwrap();
        assert!(find_latest_run_digest(&tmp.path().join("runs")).is_none());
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
}
