//! Context Spine Writer — builds the stable `memory/context_spine.md` entry point.
//!
//! The context spine is Cozmio's "first second of presence" carrier. It is:
//! - Small (target ≤ 4 KB, hard cap 8 KB)
//! - Machine-generated (no model call for v1)
//! - Every Recall turn's default injected context entry
//! - Contains source paths, mtimes, and one-line excerpts from latest summaries
//!
//! Anchors:
//! - `docs/superpowers/plans/2026-05-31-stage1-02-biological-memory-compression-plan.md` RP-0
//!
//! Hard rules:
//! - No `FORBIDDEN_FIELDS` in output.
//! - No semantic interpretation — just paths, mtimes, excerpts.
//! - Source paths always included.

use std::path::{Path, PathBuf};

/// Target size for the context spine (4 KB).
const SPINE_TARGET_BYTES: usize = 4_096;
/// Hard cap for the context spine (8 KB).
const SPINE_MAX_BYTES: usize = 8_192;
/// Maximum number of daily summary paths to list.
const MAX_DAILY_PATHS: usize = 3;
/// Maximum number of skill files to list.
const MAX_SKILL_FILES: usize = 10;
/// Maximum chars for a single excerpt line.
const EXCERPT_MAX_CHARS: usize = 200;

/// Build the context spine content as a Markdown string.
///
/// The spine is a mechanical assembly of:
/// - Data directory path
/// - Paths to world files with mtimes
/// - Paths to latest compact/session/daily summaries
/// - One-line excerpts from the latest summary files
/// - Paths to profile.md and skills/
///
/// No model call. No semantic labels. Pure mechanical assembly.
pub fn build_context_spine(data_dir: &Path, session_id: &str) -> String {
    let memory_root = data_dir.join("memory");
    let world_root = data_dir.join("world");

    let mut parts: Vec<String> = Vec::new();

    // Header
    let now = chrono::Utc::now().to_rfc3339_opts(chrono::SecondsFormat::Secs, true);
    parts.push(format!(
        "# Cozmio Context Spine\n\ngenerated_at: {}\ndata_dir: {}\n",
        now,
        data_dir.display()
    ));

    // ---- Now section ----
    parts.push("## Now\n".to_string());
    let current_path = world_root.join("current.md");
    if current_path.exists() {
        let mtime_str = mtime_display(&current_path);
        parts.push(format!(
            "- 当前世界入口：{} (mtime: {})",
            tilde_path(&current_path, data_dir),
            mtime_str
        ));
    } else {
        parts.push("- 当前世界入口：（不存在）".to_string());
    }

    let session_md = world_root.join("sessions").join(format!("{}.md", session_id));
    if session_md.exists() {
        let mtime_str = mtime_display(&session_md);
        parts.push(format!(
            "- 最近会话入口：{} (mtime: {})",
            tilde_path(&session_md, data_dir),
            mtime_str
        ));
    }

    // Latest compact summary for this session
    let compact_dir = memory_root.join("compact").join(session_id);
    if let Some(latest_compact) = find_latest_summary_md(&compact_dir) {
        let mtime_str = mtime_display(&latest_compact);
        parts.push(format!(
            "- 最近压缩摘要：{} (mtime: {})",
            tilde_path(&latest_compact, data_dir),
            mtime_str
        ));
    }

    // Latest session summary
    let session_summary = memory_root
        .join("session")
        .join(format!("{}.summary.md", session_id));
    if session_summary.exists() {
        let mtime_str = mtime_display(&session_summary);
        parts.push(format!(
            "- 会话摘要：{} (mtime: {})",
            tilde_path(&session_summary, data_dir),
            mtime_str
        ));
    }

    // ---- Recent Continuity section ----
    parts.push("\n## Recent Continuity\n".to_string());
    let mut continuity_lines: Vec<String> = Vec::new();

    // One-line excerpt from latest compact summary
    if let Some(ref compact_path) = find_latest_summary_md(&compact_dir) {
        if let Some(excerpt) = first_non_header_line(compact_path) {
            continuity_lines.push(format!(
                "- [compact] {} — {}",
                tilde_path(compact_path, data_dir),
                clip_chars(&excerpt, EXCERPT_MAX_CHARS)
            ));
        }
    }

    // One-line excerpt from session summary
    if session_summary.exists() {
        if let Some(excerpt) = first_non_header_line(&session_summary) {
            continuity_lines.push(format!(
                "- [session] {} — {}",
                tilde_path(&session_summary, data_dir),
                clip_chars(&excerpt, EXCERPT_MAX_CHARS)
            ));
        }
    }

    // One-line excerpt from latest daily summary
    let daily_dir = memory_root.join("daily");
    if let Some(latest_daily) = find_latest_summary_md(&daily_dir) {
        if let Some(excerpt) = first_non_header_line(&latest_daily) {
            continuity_lines.push(format!(
                "- [daily] {} — {}",
                tilde_path(&latest_daily, data_dir),
                clip_chars(&excerpt, EXCERPT_MAX_CHARS)
            ));
        }
    }

    if continuity_lines.is_empty() {
        parts.push("（暂无压缩或摘要记录。）\n".to_string());
    } else {
        parts.push(continuity_lines.join("\n"));
        parts.push(String::new());
    }

    // ---- Useful Memory Paths section ----
    parts.push("## Useful Memory Paths\n".to_string());

    // Daily summaries
    let daily_paths = find_recent_daily_summaries(&daily_dir, MAX_DAILY_PATHS);
    if !daily_paths.is_empty() {
        parts.push("- Daily summaries:".to_string());
        for p in &daily_paths {
            parts.push(format!("  - {}", tilde_path(p, data_dir)));
        }
    }

    // Profile
    let profile_path = memory_root.join("profile.md");
    if profile_path.exists() {
        parts.push(format!(
            "- Profile: {}",
            tilde_path(&profile_path, data_dir)
        ));
    }

    // Skills
    let skills_dir = memory_root.join("skills");
    let skill_files = find_skill_files(&skills_dir, MAX_SKILL_FILES);
    if !skill_files.is_empty() {
        parts.push("- Skills:".to_string());
        for p in &skill_files {
            parts.push(format!("  - {}", tilde_path(p, data_dir)));
        }
    }

    // ---- How To Ground Answers section ----
    parts.push("\n## How To Ground Answers\n".to_string());
    parts.push("- 最近问题先读 ~/.cozmio/world/current.md 和最近 session。".to_string());
    parts.push("- 旧问题先 grep ~/.cozmio/world/days 或 ~/.cozmio/memory/daily。".to_string());
    parts.push("- 不确定时说明没有足够可用记忆。\n".to_string());

    let result = parts.join("\n");

    // Enforce size cap
    if result.len() > SPINE_MAX_BYTES {
        // Rebuild with just paths and no excerpts
        build_context_spine_minimal(data_dir, session_id)
    } else {
        result
    }
}

/// Minimal fallback spine — paths only, no excerpts. Used when the full
/// spine exceeds SPINE_MAX_BYTES.
fn build_context_spine_minimal(data_dir: &Path, session_id: &str) -> String {
    let memory_root = data_dir.join("memory");
    let world_root = data_dir.join("world");

    let now = chrono::Utc::now().to_rfc3339_opts(chrono::SecondsFormat::Secs, true);
    let mut parts = vec![format!(
        "# Cozmio Context Spine\n\ngenerated_at: {}\ndata_dir: {}\n",
        now,
        data_dir.display()
    )];

    parts.push("## Paths\n".to_string());

    let current_path = world_root.join("current.md");
    if current_path.exists() {
        parts.push(format!("- {}", tilde_path(&current_path, data_dir)));
    }

    let session_md = world_root.join("sessions").join(format!("{}.md", session_id));
    if session_md.exists() {
        parts.push(format!("- {}", tilde_path(&session_md, data_dir)));
    }

    let compact_dir = memory_root.join("compact").join(session_id);
    if let Some(p) = find_latest_summary_md(&compact_dir) {
        parts.push(format!("- {}", tilde_path(&p, data_dir)));
    }

    let session_summary = memory_root
        .join("session")
        .join(format!("{}.summary.md", session_id));
    if session_summary.exists() {
        parts.push(format!("- {}", tilde_path(&session_summary, data_dir)));
    }

    parts.push(format!(
        "- {}",
        tilde_path(&memory_root.join("profile.md"), data_dir)
    ));

    parts.push("\n## How To Ground Answers\n".to_string());
    parts.push("- 用 read/grep/glob 查上述路径。\n".to_string());

    parts.join("\n")
}

/// Write the context spine to disk using atomic tmp + rename.
pub fn write_context_spine(data_dir: &Path, session_id: &str) -> Result<PathBuf, String> {
    let memory_root = data_dir.join("memory");
    std::fs::create_dir_all(&memory_root).map_err(|e| format!("create memory dir: {e}"))?;

    let spine_path = memory_root.join("context_spine.md");
    let content = build_context_spine(data_dir, session_id);

    // Atomic write: tmp + rename
    let tmp_path = memory_root.join(".context_spine.md.tmp");
    std::fs::write(&tmp_path, &content).map_err(|e| format!("write tmp spine: {e}"))?;
    std::fs::rename(&tmp_path, &spine_path).map_err(|e| format!("rename spine: {e}"))?;

    Ok(spine_path)
}

/// Check if the context spine needs a refresh.
///
/// Returns true if any of:
/// - spine file doesn't exist
/// - spine file exceeds SPINE_MAX_BYTES
/// - spine file is older than 5 minutes
/// - a newer compact summary exists
pub fn spine_needs_refresh(data_dir: &Path, session_id: &str) -> bool {
    let memory_root = data_dir.join("memory");
    let spine_path = memory_root.join("context_spine.md");

    // Missing
    if !spine_path.exists() {
        return true;
    }

    // Too large
    if let Ok(meta) = std::fs::metadata(&spine_path) {
        if meta.len() > SPINE_MAX_BYTES as u64 {
            return true;
        }
        // Stale (> 5 minutes)
        if let Ok(mtime) = meta.modified() {
            let age = mtime.elapsed().unwrap_or_default();
            if age > std::time::Duration::from_secs(300) {
                return true;
            }
        }
    }

    // Newer compact summary exists
    let compact_dir = memory_root.join("compact").join(session_id);
    if let Some(compact_path) = find_latest_summary_md(&compact_dir) {
        if let (Ok(spine_meta), Ok(compact_meta)) = (
            std::fs::metadata(&spine_path),
            std::fs::metadata(&compact_path),
        ) {
            if let (Ok(spine_mtime), Ok(compact_mtime)) =
                (spine_meta.modified(), compact_meta.modified())
            {
                if compact_mtime > spine_mtime {
                    return true;
                }
            }
        }
    }

    false
}

// ---- helpers ----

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

/// Find skill .md files in the skills directory.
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

/// Read the first non-header, non-empty line from a Markdown file.
fn first_non_header_line(path: &Path) -> Option<String> {
    let content = std::fs::read_to_string(path).ok()?;
    for line in content.lines() {
        let trimmed = line.trim();
        if trimmed.is_empty() || trimmed.starts_with('#') {
            continue;
        }
        // Skip provenance lines (source_refs:, session_id:, etc.)
        if trimmed.starts_with("source_refs:")
            || trimmed.starts_with("session_id:")
            || trimmed.starts_with("compact_id:")
            || trimmed.starts_with("created_at:")
            || trimmed.starts_with("date:")
            || trimmed.starts_with("generated_at:")
        {
            continue;
        }
        return Some(trimmed.to_string());
    }
    None
}

/// Format mtime as a human-readable string.
fn mtime_display(path: &Path) -> String {
    match std::fs::metadata(path).and_then(|m| m.modified()) {
        Ok(mtime) => {
            let dt: chrono::DateTime<chrono::Local> = mtime.into();
            dt.format("%Y-%m-%d %H:%M:%S").to_string()
        }
        Err(_) => "unknown".to_string(),
    }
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

/// Clip a string to max chars (char-boundary safe).
fn clip_chars(s: &str, max: usize) -> String {
    if s.chars().count() <= max {
        s.to_string()
    } else {
        let mut out: String = s.chars().take(max).collect();
        out.push('…');
        out
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn build_context_spine_includes_data_dir() {
        let tmp = tempfile::tempdir().unwrap();
        let spine = build_context_spine(tmp.path(), "test-session");
        assert!(spine.contains("data_dir:"));
        assert!(spine.contains("Cozmio Context Spine"));
    }

    #[test]
    fn build_context_spine_includes_current_md_when_exists() {
        let tmp = tempfile::tempdir().unwrap();
        let world = tmp.path().join("world");
        std::fs::create_dir_all(&world).unwrap();
        std::fs::write(world.join("current.md"), "test content").unwrap();

        let spine = build_context_spine(tmp.path(), "sess-1");
        assert!(spine.contains("world/current.md"));
    }

    #[test]
    fn build_context_spine_includes_session_md_when_exists() {
        let tmp = tempfile::tempdir().unwrap();
        let sessions = tmp.path().join("world").join("sessions");
        std::fs::create_dir_all(&sessions).unwrap();
        std::fs::write(sessions.join("sess-1.md"), "session content").unwrap();

        let spine = build_context_spine(tmp.path(), "sess-1");
        assert!(spine.contains("sessions/sess-1.md"));
    }

    #[test]
    fn build_context_spine_includes_compact_summary_excerpt() {
        let tmp = tempfile::tempdir().unwrap();
        let compact_dir = tmp.path().join("memory").join("compact").join("sess-1");
        std::fs::create_dir_all(&compact_dir).unwrap();
        std::fs::write(
            compact_dir.join("compact-001.summary.md"),
            "# Context Compact Summary\n\nsource_refs: []\nsession_id: sess-1\ncompact_id: c-001\ncreated_at: 1000\n\n用户在测试压缩功能。\n",
        )
        .unwrap();

        let spine = build_context_spine(tmp.path(), "sess-1");
        assert!(spine.contains("compact-001.summary.md"));
        assert!(spine.contains("用户在测试压缩功能"));
    }

    #[test]
    fn build_context_spine_includes_daily_summary() {
        let tmp = tempfile::tempdir().unwrap();
        let daily_dir = tmp.path().join("memory").join("daily");
        std::fs::create_dir_all(&daily_dir).unwrap();
        std::fs::write(
            daily_dir.join("2026-05-31.summary.md"),
            "# Daily Summary\n\nsource_refs: []\ndate: 2026-05-31\n\n今天主要在开发。\n",
        )
        .unwrap();

        let spine = build_context_spine(tmp.path(), "sess-1");
        assert!(spine.contains("2026-05-31.summary.md"));
    }

    #[test]
    fn build_context_spine_includes_profile_and_skills() {
        let tmp = tempfile::tempdir().unwrap();
        let memory = tmp.path().join("memory");
        let skills = memory.join("skills");
        std::fs::create_dir_all(&skills).unwrap();
        std::fs::write(memory.join("profile.md"), "# Profile\n\n用户偏好。").unwrap();
        std::fs::write(skills.join("coding.md"), "# Coding Skill").unwrap();

        let spine = build_context_spine(tmp.path(), "sess-1");
        assert!(spine.contains("profile.md"));
        assert!(spine.contains("skills/coding.md"));
    }

    #[test]
    fn build_context_spine_no_forbidden_fields() {
        let tmp = tempfile::tempdir().unwrap();
        let spine = build_context_spine(tmp.path(), "sess-1");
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
                !spine.contains(forbidden),
                "spine must not contain FORBIDDEN field '{}'",
                forbidden
            );
        }
    }

    #[test]
    fn build_context_spine_has_how_to_ground_section() {
        let tmp = tempfile::tempdir().unwrap();
        let spine = build_context_spine(tmp.path(), "sess-1");
        assert!(spine.contains("How To Ground Answers"));
        assert!(spine.contains("world/current.md"));
        assert!(spine.contains("world/days"));
    }

    #[test]
    fn write_context_spine_creates_file() {
        let tmp = tempfile::tempdir().unwrap();
        let path = write_context_spine(tmp.path(), "sess-1").unwrap();
        assert!(path.exists());
        let content = std::fs::read_to_string(&path).unwrap();
        assert!(content.contains("Cozmio Context Spine"));
    }

    #[test]
    fn spine_needs_refresh_when_missing() {
        let tmp = tempfile::tempdir().unwrap();
        assert!(spine_needs_refresh(tmp.path(), "sess-1"));
    }

    #[test]
    fn spine_does_not_need_refresh_when_fresh() {
        let tmp = tempfile::tempdir().unwrap();
        write_context_spine(tmp.path(), "sess-1").unwrap();
        assert!(!spine_needs_refresh(tmp.path(), "sess-1"));
    }

    #[test]
    fn spine_needs_refresh_when_newer_compact_exists() {
        let tmp = tempfile::tempdir().unwrap();
        // Write spine first
        write_context_spine(tmp.path(), "sess-1").unwrap();
        // Small sleep to ensure different mtime
        std::thread::sleep(std::time::Duration::from_millis(50));
        // Create a newer compact summary
        let compact_dir = tmp
            .path()
            .join("memory")
            .join("compact")
            .join("sess-1");
        std::fs::create_dir_all(&compact_dir).unwrap();
        std::fs::write(
            compact_dir.join("new.summary.md"),
            "# Summary\n\nnew content\n",
        )
        .unwrap();
        assert!(spine_needs_refresh(tmp.path(), "sess-1"));
    }

    #[test]
    fn tilde_path_converts_correctly() {
        let data_dir = Path::new("C:\\Users\\test\\AppData\\Local\\cozmio");
        let full = Path::new("C:\\Users\\test\\AppData\\Local\\cozmio\\memory\\context_spine.md");
        assert_eq!(tilde_path(full, data_dir), "~/.cozmio/memory/context_spine.md");
    }

    #[test]
    fn clip_chars_handles_short_strings() {
        assert_eq!(clip_chars("hello", 10), "hello");
        assert_eq!(clip_chars("hello", 3), "hel…");
        assert_eq!(clip_chars("你好世界", 2), "你好…");
    }

    #[test]
    fn first_non_header_line_skips_headers_and_metadata() {
        let tmp = tempfile::tempdir().unwrap();
        let file = tmp.path().join("test.md");
        std::fs::write(
            &file,
            "# Header\n\nsource_refs: []\nsession_id: x\n\n实际内容在这里。\n",
        )
        .unwrap();
        let line = first_non_header_line(&file).unwrap();
        assert_eq!(line, "实际内容在这里。");
    }

    #[test]
    fn find_latest_summary_md_returns_none_on_empty() {
        let tmp = tempfile::tempdir().unwrap();
        assert!(find_latest_summary_md(tmp.path()).is_none());
    }

    #[test]
    fn find_latest_summary_md_returns_newest() {
        let tmp = tempfile::tempdir().unwrap();
        std::fs::write(tmp.path().join("a.summary.md"), "a").unwrap();
        std::fs::write(tmp.path().join("b.summary.md"), "b").unwrap();
        let result = find_latest_summary_md(tmp.path()).unwrap();
        assert!(result.ends_with("b.summary.md"));
    }

    #[test]
    fn build_context_spine_size_within_limit() {
        let tmp = tempfile::tempdir().unwrap();
        // Create some files
        let world = tmp.path().join("world");
        std::fs::create_dir_all(&world).unwrap();
        std::fs::write(world.join("current.md"), "x".repeat(1000)).unwrap();

        let spine = build_context_spine(tmp.path(), "sess-1");
        assert!(
            spine.len() <= SPINE_MAX_BYTES,
            "spine must be <= {} bytes, got {}",
            SPINE_MAX_BYTES,
            spine.len()
        );
    }
}
