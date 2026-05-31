//! Core daily context summary logic.
//!
//! This module provides the mechanical functions to:
//! 1. Build a daily packet from source entries.
//! 2. Build a prompt for the model.
//! 3. Execute daily summary generation (write artifacts).
//!
//! The daily summary is a pending-review artifact. It does NOT auto-write
//! to profile, skills, or any long-term storage.

use super::paths::DailyContextSummaryPaths;
use super::types::*;
use std::path::Path;

const MAX_DAILY_SOURCES: usize = 120;
const MAX_SOURCE_BODY_CHARS: usize = 4_000;

/// Build a daily summary packet from source entries.
///
/// Sorts by created_at, caps body length, and truncates to MAX_DAILY_SOURCES.
pub fn build_daily_packet(
    date: &str,
    mut entries: Vec<DailySourceEntry>,
    created_at: i64,
) -> DailySummaryPacket {
    entries.sort_by(|a, b| {
        a.created_at
            .cmp(&b.created_at)
            .then(a.source_ref.cmp(&b.source_ref))
    });
    entries.truncate(MAX_DAILY_SOURCES);

    let mut source_refs = Vec::new();
    let mut total_line_count = 0usize;
    let mut total_char_count = 0usize;

    for entry in &mut entries {
        entry.body = take_char_prefix(&entry.body, MAX_SOURCE_BODY_CHARS);
        entry.line_count = entry.body.lines().count();
        entry.char_count = entry.body.chars().count();
        total_line_count += entry.line_count;
        total_char_count += entry.char_count;
        push_ref(&mut source_refs, entry.source_ref.clone());
        for sr in &entry.source_refs {
            push_ref(&mut source_refs, sr.clone());
        }
    }

    let packet_id = format!("daily_{date}_{created_at}");

    DailySummaryPacket {
        packet_id,
        date: date.to_string(),
        created_at,
        source_refs,
        entries,
        total_line_count,
        total_char_count,
    }
}

/// Build a prompt for the model to produce a daily summary.
///
/// The prompt asks for a natural-language Markdown review — no JSON,
/// no schema, no structured fields.
pub fn build_daily_prompt(packet: &DailySummaryPacket) -> String {
    let source_refs_json =
        serde_json::to_string_pretty(&packet.source_refs).unwrap_or_else(|_| "[]".to_string());
    let entries = packet
        .entries
        .iter()
        .map(|entry| {
            format!(
                "SOURCE_REF: {}\nSOURCE_KIND: {:?}\nCREATED_AT: {}\nTITLE: {}\nSOURCE_REFS: {}\nBODY:\n{}",
                entry.source_ref,
                entry.source_kind,
                entry.created_at,
                entry.title,
                serde_json::to_string(&entry.source_refs).unwrap_or_else(|_| "[]".to_string()),
                entry.body
            )
        })
        .collect::<Vec<_>>()
        .join("\n---\n");

    format!(
        r#"你正在为 Cozmio 编写 {date} 的每日上下文摘要。

这是一个每日回顾任务。你不是运行时观察者，不是压缩 agent，也不是长期记忆 agent。
你的输出是一个待审阅的回顾文件，不会自动写入画像、技能或长期记忆。

规则：
- 只使用下面的源事实。用自然语言写一段中文每日回顾。
- 在重要处引用 source_refs（如 [frame_id:XXX] 或 [segment_id:XXX]）。
- 当源事实不足或缺失时，保持不确定性可见。
- 不要输出 JSON、schema、后端字段、生命周期指令、嵌入指令。
- 不要声称此文件已被用户审阅或批准。

源材料统计：
- packet_id: {packet_id}
- date: {date}
- created_at: {created_at}
- source_count: {source_count}
- total_line_count: {total_line_count}
- total_char_count: {total_char_count}

可用 source_refs：
{source_refs_json}

源事实：
{entries}
"#,
        date = packet.date,
        packet_id = packet.packet_id,
        created_at = packet.created_at,
        source_count = packet.entries.len(),
        total_line_count = packet.total_line_count,
        total_char_count = packet.total_char_count,
    )
}

/// Execute daily summary generation: write packet, prompt, and (if model
/// output provided) summary to disk.
///
/// This function does NOT call the model — it only writes artifacts.
/// The caller is responsible for calling the model with the prompt and
/// passing the response text.
pub fn run_daily_summary(
    paths: &DailyContextSummaryPaths,
    date: &str,
    packet: DailySummaryPacket,
    prompt: &str,
    model_output: Option<&str>,
    generated_at: i64,
) -> DailySummaryResult {
    if let Err(e) = paths.ensure_dirs() {
        return DailySummaryResult {
            status: DailyResultStatus::Failed,
            packet_path: None,
            prompt_path: None,
            summary_path: None,
            date: date.to_string(),
            generated_at,
            failure_reason: Some(format!("create_dir_failed: {e}")),
        };
    }

    // Write packet JSON
    let packet_path = paths.packet_path(date);
    if let Err(e) = write_json(&packet_path, &packet) {
        return DailySummaryResult {
            status: DailyResultStatus::Failed,
            packet_path: None,
            prompt_path: None,
            summary_path: None,
            date: date.to_string(),
            generated_at,
            failure_reason: Some(format!("write_packet_failed: {e}")),
        };
    }

    // Write prompt
    let prompt_path = paths.prompt_path(date);
    if let Err(e) = std::fs::write(&prompt_path, prompt) {
        return DailySummaryResult {
            status: DailyResultStatus::Failed,
            packet_path: Some(packet_path.display().to_string()),
            prompt_path: None,
            summary_path: None,
            date: date.to_string(),
            generated_at,
            failure_reason: Some(format!("write_prompt_failed: {e}")),
        };
    }

    // Write summary if model output is provided
    let summary_path = if let Some(output) = model_output {
        let summary_path = paths.summary_path(date);
        let source_refs_json =
            serde_json::to_string(&packet.source_refs).unwrap_or_else(|_| "[]".to_string());
        let summary_content = format!(
            "# Daily Context Summary — {date}\n\nsource_refs: {source_refs_json}\ndate: {date}\ngenerated_at: {generated_at}\n\n{output}\n",
        );
        match std::fs::write(&summary_path, summary_content) {
            Ok(()) => Some(summary_path.display().to_string()),
            Err(e) => {
                return DailySummaryResult {
                    status: DailyResultStatus::Failed,
                    packet_path: Some(packet_path.display().to_string()),
                    prompt_path: Some(prompt_path.display().to_string()),
                    summary_path: None,
                    date: date.to_string(),
                    generated_at,
                    failure_reason: Some(format!("write_summary_failed: {e}")),
                };
            }
        }
    } else {
        None
    };

    let status = if summary_path.is_some() {
        DailyResultStatus::Generated
    } else {
        DailyResultStatus::NoSources
    };

    DailySummaryResult {
        status,
        packet_path: Some(packet_path.display().to_string()),
        prompt_path: Some(prompt_path.display().to_string()),
        summary_path,
        date: date.to_string(),
        generated_at,
        failure_reason: None,
    }
}

fn take_char_prefix(value: &str, max_chars: usize) -> String {
    value.chars().take(max_chars).collect()
}

fn push_ref(refs: &mut Vec<String>, value: String) {
    let value = value.trim().to_string();
    if value.is_empty() || refs.contains(&value) {
        return;
    }
    refs.push(value);
}

fn write_json<T: serde::Serialize>(path: &Path, value: &T) -> Result<(), String> {
    let body = serde_json::to_string_pretty(value).map_err(|e| e.to_string())?;
    std::fs::write(path, body).map_err(|e| e.to_string())
}

/// Maximum characters to read from a day file for daily summary sources.
const DAY_FILE_MAX_CHARS: usize = 8_000;

/// Check if a daily summary is needed for the given date.
///
/// Returns true if `memory/daily/YYYY-MM-DD.summary.md` does not exist.
pub fn daily_summary_needed(data_dir: &Path, date: &str) -> bool {
    let paths = DailyContextSummaryPaths::from_data_dir(data_dir);
    !paths.summary_path(date).exists()
}

/// Collect source entries for a daily summary from the data directory.
///
/// Sources are collected from:
/// 1. `world/days/YYYY-MM-DD.md` (capped excerpt)
/// 2. `world/sessions/*.md` created on that date
/// 3. `memory/compact/*/*.summary.md` created on that date
///
/// This is a mechanical collection — no semantic filtering.
pub fn collect_daily_sources(data_dir: &Path, date: &str) -> Vec<DailySourceEntry> {
    let mut entries: Vec<DailySourceEntry> = Vec::new();
    let world_root = data_dir.join("world");
    let memory_root = data_dir.join("memory");

    // 1. Day file
    let day_file = world_root.join("days").join(format!("{}.md", date));
    if day_file.exists() {
        if let Ok(content) = std::fs::read_to_string(&day_file) {
            let body = take_char_prefix(&content, DAY_FILE_MAX_CHARS);
            entries.push(DailySourceEntry {
                source_ref: format!("world/days/{}.md", date),
                source_kind: DailySourceKind::WorldFacts,
                created_at: file_mtime_unix(&day_file),
                title: format!("Day file {}", date),
                body,
                source_refs: vec![format!("world/days/{}.md", date)],
                line_count: 0,
                char_count: 0,
            });
        }
    }

    // 2. Session files for that date
    let sessions_dir = world_root.join("sessions");
    if let Ok(session_entries) = std::fs::read_dir(&sessions_dir) {
        for entry in session_entries.filter_map(|e| e.ok()) {
            let path = entry.path();
            if path.extension().map(|e| e == "md").unwrap_or(false) {
                let mtime = file_mtime_unix(&path);
                let mtime_date = chrono::NaiveDateTime::from_timestamp_opt(mtime, 0)
                    .map(|dt| dt.format("%Y-%m-%d").to_string());
                if mtime_date.as_deref() == Some(date) {
                    if let Ok(content) = std::fs::read_to_string(&path) {
                        let body = take_char_prefix(&content, MAX_SOURCE_BODY_CHARS);
                        let name = path
                            .file_stem()
                            .and_then(|s| s.to_str())
                            .unwrap_or("unknown");
                        entries.push(DailySourceEntry {
                            source_ref: format!("world/sessions/{}.md", name),
                            source_kind: DailySourceKind::SessionActivity,
                            created_at: mtime,
                            title: format!("Session {}", name),
                            body,
                            source_refs: vec![format!("world/sessions/{}.md", name)],
                            line_count: 0,
                            char_count: 0,
                        });
                    }
                }
            }
        }
    }

    // 3. Compact summaries for that date
    let compact_root = memory_root.join("compact");
    if let Ok(session_dirs) = std::fs::read_dir(&compact_root) {
        for session_dir in session_dirs.filter_map(|e| e.ok()) {
            let session_path = session_dir.path();
            if session_path.is_dir() {
                if let Ok(compact_entries) = std::fs::read_dir(&session_path) {
                    for entry in compact_entries.filter_map(|e| e.ok()) {
                        let path = entry.path();
                        if path
                            .extension()
                            .map(|e| e == "md")
                            .unwrap_or(false)
                            && path
                                .file_stem()
                                .and_then(|s| s.to_str())
                                .map(|s| s.ends_with(".summary"))
                                .unwrap_or(false)
                        {
                            let mtime = file_mtime_unix(&path);
                            let mtime_date =
                                chrono::NaiveDateTime::from_timestamp_opt(mtime, 0)
                                    .map(|dt| dt.format("%Y-%m-%d").to_string());
                            if mtime_date.as_deref() == Some(date) {
                                if let Ok(content) = std::fs::read_to_string(&path) {
                                    let body =
                                        take_char_prefix(&content, MAX_SOURCE_BODY_CHARS);
                                    let session_name = session_path
                                        .file_name()
                                        .and_then(|s| s.to_str())
                                        .unwrap_or("unknown");
                                    let compact_name = path
                                        .file_stem()
                                        .and_then(|s| s.to_str())
                                        .unwrap_or("unknown");
                                    entries.push(DailySourceEntry {
                                        source_ref: format!(
                                            "memory/compact/{}/{}.md",
                                            session_name, compact_name
                                        ),
                                        source_kind: DailySourceKind::CompactSummary,
                                        created_at: mtime,
                                        title: format!(
                                            "Compact {} / {}",
                                            session_name, compact_name
                                        ),
                                        body,
                                        source_refs: vec![format!(
                                            "memory/compact/{}/{}.md",
                                            session_name, compact_name
                                        )],
                                        line_count: 0,
                                        char_count: 0,
                                    });
                                }
                            }
                        }
                    }
                }
            }
        }
    }

    // Update line_count and char_count
    for entry in &mut entries {
        entry.line_count = entry.body.lines().count();
        entry.char_count = entry.body.chars().count();
    }

    entries
}

/// Get file mtime as Unix timestamp. Returns 0 on error.
fn file_mtime_unix(path: &Path) -> i64 {
    std::fs::metadata(path)
        .and_then(|m| m.modified())
        .map(|t| {
            t.duration_since(std::time::UNIX_EPOCH)
                .unwrap_or_default()
                .as_secs() as i64
        })
        .unwrap_or(0)
}

#[cfg(test)]
mod tests {
    use super::*;

    fn make_entry(
        source_ref: &str,
        kind: DailySourceKind,
        created_at: i64,
        body: &str,
    ) -> DailySourceEntry {
        DailySourceEntry {
            source_ref: source_ref.to_string(),
            source_kind: kind,
            created_at,
            title: source_ref.to_string(),
            body: body.to_string(),
            source_refs: vec![],
            line_count: 0,
            char_count: 0,
        }
    }

    #[test]
    fn build_packet_sorts_by_created_at() {
        let entries = vec![
            make_entry("b", DailySourceKind::SessionActivity, 200, "second"),
            make_entry("a", DailySourceKind::SessionActivity, 100, "first"),
        ];
        let packet = build_daily_packet("2026-05-31", entries, 300);
        assert_eq!(packet.entries[0].source_ref, "a");
        assert_eq!(packet.entries[1].source_ref, "b");
    }

    #[test]
    fn build_packet_truncates_body() {
        let long_body = "x".repeat(5000);
        let entries = vec![make_entry(
            "a",
            DailySourceKind::SessionActivity,
            100,
            &long_body,
        )];
        let packet = build_daily_packet("2026-05-31", entries, 300);
        assert!(packet.entries[0].char_count <= MAX_SOURCE_BODY_CHARS);
    }

    #[test]
    fn build_packet_counts_lines_and_chars() {
        let entries = vec![make_entry(
            "a",
            DailySourceKind::SessionActivity,
            100,
            "line1\nline2\nline3",
        )];
        let packet = build_daily_packet("2026-05-31", entries, 300);
        assert_eq!(packet.entries[0].line_count, 3);
        assert_eq!(packet.total_line_count, 3);
        assert!(packet.total_char_count > 0);
    }

    #[test]
    fn build_prompt_contains_source_refs_and_entries() {
        let entries = vec![make_entry(
            "test:1",
            DailySourceKind::SessionActivity,
            100,
            "用户在测试",
        )];
        let packet = build_daily_packet("2026-05-31", entries, 300);
        let prompt = build_daily_prompt(&packet);
        assert!(prompt.contains("test:1"));
        assert!(prompt.contains("用户在测试"));
        assert!(prompt.contains("2026-05-31"));
        assert!(prompt.contains("自然语言"));
    }

    #[test]
    fn build_prompt_no_json_request() {
        let entries = vec![make_entry(
            "test",
            DailySourceKind::SessionActivity,
            100,
            "body",
        )];
        let packet = build_daily_packet("2026-05-31", entries, 300);
        let prompt = build_daily_prompt(&packet);
        assert!(!prompt.contains("Return JSON"));
        assert!(prompt.contains("不要输出 JSON"));
    }

    #[test]
    fn run_daily_summary_writes_packet_and_prompt() {
        let tmp = tempfile::tempdir().unwrap();
        let paths = DailyContextSummaryPaths::from_data_dir(tmp.path());
        let entries = vec![make_entry(
            "test",
            DailySourceKind::SessionActivity,
            100,
            "test body",
        )];
        let packet = build_daily_packet("2026-05-31", entries, 300);
        let prompt = build_daily_prompt(&packet);
        let result = run_daily_summary(&paths, "2026-05-31", packet, &prompt, None, 300);

        assert_eq!(result.status, DailyResultStatus::NoSources);
        assert!(result.packet_path.is_some());
        assert!(result.prompt_path.is_some());
        assert!(result.summary_path.is_none());
    }

    #[test]
    fn run_daily_summary_writes_summary_when_model_output_provided() {
        let tmp = tempfile::tempdir().unwrap();
        let paths = DailyContextSummaryPaths::from_data_dir(tmp.path());
        let entries = vec![make_entry(
            "test",
            DailySourceKind::SessionActivity,
            100,
            "test body",
        )];
        let packet = build_daily_packet("2026-05-31", entries, 300);
        let prompt = build_daily_prompt(&packet);
        let summary = "# 每日回顾\n\n今天主要在测试。";
        let result =
            run_daily_summary(&paths, "2026-05-31", packet, &prompt, Some(summary), 300);

        assert_eq!(result.status, DailyResultStatus::Generated);
        assert!(result.summary_path.is_some());

        let summary_file = std::path::PathBuf::from(result.summary_path.unwrap());
        let content = std::fs::read_to_string(&summary_file).unwrap();
        assert!(content.contains("今天主要在测试"));
        assert!(content.contains("source_refs"));
        assert!(content.contains("2026-05-31"));
    }

    #[test]
    fn run_daily_summary_preserves_source_refs() {
        let tmp = tempfile::tempdir().unwrap();
        let paths = DailyContextSummaryPaths::from_data_dir(tmp.path());
        let entries = vec![make_entry(
            "ref:xyz",
            DailySourceKind::CompactSummary,
            100,
            "compact body",
        )];
        let packet = build_daily_packet("2026-05-31", entries, 300);
        let prompt = build_daily_prompt(&packet);
        let result = run_daily_summary(
            &paths,
            "2026-05-31",
            packet,
            &prompt,
            Some("summary"),
            300,
        );

        let summary_file = std::path::PathBuf::from(result.summary_path.unwrap());
        let content = std::fs::read_to_string(&summary_file).unwrap();
        assert!(content.contains("ref:xyz"));
    }
}
