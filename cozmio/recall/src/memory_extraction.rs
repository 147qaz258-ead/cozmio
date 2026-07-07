//! Dormant memory extraction fixture (legacy RP-6).
//!
//! This file is compiled only for focused tests from `lib.rs`.
//!
//! `cozmio_recall` is the main agent loop/harness. It no longer owns the
//! runtime path that turns memory candidates into durable records. The active
//! ownership path is memory/curator: candidate -> decision -> record. Keep the
//! parser/prompt fixtures here only to document and constrain the legacy shape
//! until read/retrieval callers finish moving away from the historical module.

use std::path::Path;

use crate::provider::ChatMessage;

/// Summarize the recent history for the extraction prompt.
///
/// Extracts the last few user/assistant messages, clipping content to keep
/// the prompt small. Pure mechanical extraction 鈥?no semantic judgment.
fn summarize_history(history: &[ChatMessage]) -> String {
    history
        .iter()
        .rev()
        .take(4)
        .filter_map(|m| {
            if m.role == "user" || m.role == "assistant" {
                let clipped: String = m.content.chars().take(200).collect();
                Some(format!("[{}] {}", m.role, clipped))
            } else {
                None
            }
        })
        .collect::<Vec<_>>()
        .into_iter()
        .rev()
        .collect::<Vec<_>>()
        .join("\n")
}

/// Build the legacy memory extraction prompt for parser fixture coverage.
///
/// The prompt:
/// 1. Tells the model its role.
/// 2. Shows what happened this turn.
/// 3. Shows current working.md.
/// 4. Gives explicit judgment standards.
/// 5. Tells it to respond with candidate text, or "NO_WRITE" if nothing.
fn build_memory_extraction_prompt(data_dir: &Path, history: &[ChatMessage]) -> String {
    let working_path = data_dir.join("memory").join("working.md");
    let working_content = std::fs::read_to_string(&working_path).unwrap_or_default();
    let history_summary = summarize_history(history);
    let today = chrono::Local::now().format("%Y-%m-%d").to_string();

    format!(
        r#"你是 Cozmio 的记忆候选提取助手。
你的任务：回顾本轮对话，判断是否有值得追加到 memory/working.md 的短期工作记忆候选。

本轮发生的事：
{history_summary}

当前 memory/working.md：
{working_content}

只允许记录这些可追溯事实：
1. 用户明确要求“记住”的内容。
2. 用户明确表达的偏好、约束、拒绝方向或项目事实。
3. 用户纠正了上一条回答中的具体错误。
4. 本轮已经由工具结果或用户原话证明、且会影响后续协作的项目事实。

不要记录：
- 你自己的排障建议、解释、寒暄或免责声明。
- 工具失败后的猜测。
- 没有用户原话或工具证据支撑的判断。
- 长段回答、代码块、标题、表格或操作教程。

输出格式：
- 如果没有合格候选，只输出 NO_WRITE。
- 如果有合格候选，只输出一到三条 Markdown 列表项。
- 每条必须完全符合：- [created: {today}, touched: {today}] <一句事实>
- 不要输出标题、解释、代码块或 JSON。
"#,
        history_summary = history_summary,
        working_content = working_content,
        today = today,
    )
}

/// Parse the model response for a legacy candidate directive.
///
/// Returns `None` if the model says "NO_WRITE" or the response is empty.
/// Returns `Some(content)` for valid candidate text. This parser does not
/// persist anything; curator/memory owns durable candidate handling.
fn parse_extraction_response(response: &str) -> Option<String> {
    let trimmed = response.trim();
    if trimmed.is_empty() || trimmed == "NO_WRITE" || trimmed.starts_with("NO_WRITE") {
        return None;
    }

    let candidate_lines: Vec<&str> = trimmed
        .lines()
        .map(str::trim)
        .filter(|line| !line.is_empty())
        .collect();

    if candidate_lines.is_empty() || candidate_lines.len() > 3 {
        return None;
    }

    if candidate_lines
        .iter()
        .all(|line| is_valid_memory_candidate_line(line))
    {
        Some(candidate_lines.join("\n"))
    } else {
        None
    }
}

fn is_valid_memory_candidate_line(line: &str) -> bool {
    if line.len() > 500 {
        return false;
    }
    if line.contains("```") || line.starts_with('#') || line.contains("|") {
        return false;
    }
    line.starts_with("- [created: ")
        && line.contains(", touched: ")
        && line.contains("] ")
        && line.split("] ").nth(1).unwrap_or("").trim().chars().count() >= 8
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::provider::ChatMessage;

    fn msg(role: &str, content: &str) -> ChatMessage {
        ChatMessage {
            role: role.to_string(),
            content: content.to_string(),
            thinking: None,
            tool_calls: None,
            images: None,
        }
    }

    #[test]
    fn summarize_history_clips_long_content() {
        let long = "x".repeat(300);
        let history = vec![msg("user", &long)];
        let summary = summarize_history(&history);
        assert!(summary.chars().count() <= 210); // "[user] " + 200 chars
    }

    #[test]
    fn summarize_history_takes_last_four() {
        let mut history = Vec::new();
        for i in 0..6 {
            history.push(msg("user", &format!("message {}", i)));
        }
        let summary = summarize_history(&history);
        assert!(summary.contains("message 2"));
        assert!(summary.contains("message 5"));
        assert!(!summary.contains("message 0"));
        assert!(!summary.contains("message 1"));
    }

    #[test]
    fn summarize_history_skips_tool_roles() {
        let history = vec![
            msg("user", "hello"),
            msg("tool", "raw data"),
            msg("assistant", "hi there"),
        ];
        let summary = summarize_history(&history);
        assert!(summary.contains("hello"));
        assert!(summary.contains("hi there"));
        assert!(!summary.contains("raw data"));
    }

    #[test]
    fn build_prompt_includes_history_and_working_md() {
        let tmp = tempfile::tempdir().unwrap();
        let memory = tmp.path().join("memory");
        std::fs::create_dir_all(&memory).unwrap();
        std::fs::write(memory.join("working.md"), "existing content").unwrap();

        let history = vec![msg("user", "鎴戝枩娆?Rust")];
        let prompt = build_memory_extraction_prompt(tmp.path(), &history);

        assert!(prompt.contains("鎴戝枩娆?Rust"));
        assert!(prompt.contains("existing content"));
        assert!(prompt.contains("只允许记录"));
        assert!(prompt.contains("memory/working.md"));
    }

    #[test]
    fn build_prompt_handles_missing_working_md() {
        let tmp = tempfile::tempdir().unwrap();
        let history = vec![msg("user", "test")];
        // Should not panic when working.md does not exist
        let prompt = build_memory_extraction_prompt(tmp.path(), &history);
        assert!(prompt.contains("只允许记录"));
    }

    #[test]
    fn parse_extraction_response_no_write_returns_none() {
        assert!(parse_extraction_response("NO_WRITE").is_none());
        assert!(parse_extraction_response("  NO_WRITE  ").is_none());
        assert!(parse_extraction_response("NO_WRITE nothing to add").is_none());
        assert!(parse_extraction_response("").is_none());
        assert!(parse_extraction_response("   ").is_none());
    }

    #[test]
    fn parse_extraction_response_content_returns_some() {
        let content = "- [created: 2026-06-20, touched: 2026-06-20] 用户明确偏好 Rust 方案。";
        let result = parse_extraction_response(content);
        assert!(result.is_some());
        assert!(result.unwrap().contains("Rust"));
    }

    #[test]
    fn parse_extraction_response_rejects_narrative_answer() {
        let content = "### 解决方案\n\n请执行 chmod u+w memory/working.md，然后检查 lsof。";
        assert!(parse_extraction_response(content).is_none());
    }

    #[test]
    fn memory_extraction_fixture_does_not_write_working_md() {
        let tmp = tempfile::tempdir().unwrap();
        let history = vec![msg("user", "remember: use curator-owned memory writes")];
        let _prompt = build_memory_extraction_prompt(tmp.path(), &history);
        assert!(
            !tmp.path().join("memory").join("working.md").exists(),
            "recall memory extraction fixtures must not create working.md"
        );
    }
}
