//! Compaction prompt templates.
//!
//! Provides system and user prompts for the compaction model call,
//! plus a summary formatter that strips XML-style tags.
//! Uses `regex::Regex` for format_compact_summary.

use regex::Regex;
use super::types::PartialCompactDirection;

const NO_TOOLS_PREAMBLE: &str = "\
CRITICAL: Respond with TEXT ONLY. Do NOT call any tools.

- Do NOT use Read, Bash, Grep, Glob, Edit, Write, or ANY other tool.
- You already have all the context you need in the conversation above.
- Tool calls will be REJECTED and will waste your only turn — you will fail the task.
- Your entire response must be plain text: an <analysis> block followed by a <summary> block.

";

const NO_TOOLS_TRAILER: &str = "\

REMINDER: Do NOT call any tools. Respond with plain text only — \
an <analysis> block followed by a <summary> block. \
Tool calls will be rejected and you will fail the task.";

const BASE_COMPACT_PROMPT: &str = "\
Your task is to create a detailed summary of the conversation so far, \
paying close attention to the user's explicit requests and your previous actions. \
This summary should be thorough in capturing technical details, code patterns, \
and architectural decisions that would be essential for continuing development \
work without losing context.

Your summary should include the following sections:

1. Primary Request and Intent: Capture all of the user's explicit requests and intents in detail
2. Key Technical Concepts: List all important technical concepts, technologies, and frameworks discussed.
3. Files and Code Sections: Enumerate specific files and code sections examined, modified, or created.
4. Errors and fixes: List all errors that you ran into, and how you fixed them.
5. Problem Solving: Document problems solved and any ongoing troubleshooting efforts.
6. All user messages: List ALL user messages that are not tool results.
7. Pending Tasks: Outline any pending tasks.
8. Current Work: Describe in detail precisely what was being worked on immediately before this summary request.
9. Optional Next Step: List the next step that you will take that is directly in line with the most recent work.

Please provide your summary based on the conversation so far, following this \
structure and ensuring precision and thoroughness in your response.";

const PARTIAL_COMPACT_PROMPT: &str = "\
Your task is to create a detailed summary of the RECENT portion of the conversation \
— the messages that follow earlier retained context. The earlier messages are being \
kept intact and do NOT need to be summarized. Focus your summary on what was discussed, \
learned, and accomplished in the recent messages only.

Your summary should include the following sections:

1. Primary Request and Intent: Capture the user's explicit requests and intents from the recent messages
2. Key Technical Concepts: List important technical concepts, technologies, and frameworks discussed recently.
3. Files and Code Sections: Enumerate specific files and code sections examined, modified, or created.
4. Errors and fixes: List errors encountered and how they were fixed.
5. Problem Solving: Document problems solved and any ongoing troubleshooting efforts.
6. All user messages: List ALL user messages from the recent portion that are not tool results.
7. Pending Tasks: Outline any pending tasks from the recent messages.
8. Current Work: Describe precisely what was being worked on immediately before this summary request.
9. Optional Next Step: List the next step related to the most recent work.

Please provide your summary based on the RECENT messages only (after the retained \
earlier context), following this structure and ensuring precision and thoroughness \
in your response.";

const PARTIAL_COMPACT_UP_TO_PROMPT: &str = "\
Your task is to create a detailed summary of this conversation. This summary will \
be placed at the start of a continuing session; newer messages that build on this \
context will follow after your summary (you do not see them here). Summarize \
thoroughly so that someone reading only your summary and then the newer messages \
can fully understand what happened and continue the work.

Your summary should include the following sections:

1. Primary Request and Intent: Capture the user's explicit requests and intents in detail
2. Key Technical Concepts: List important technical concepts, technologies, and frameworks discussed.
3. Files and Code Sections: Enumerate specific files and code sections examined, modified, or created.
4. Errors and fixes: List errors encountered and how they were fixed.
5. Problem Solving: Document problems solved and any ongoing troubleshooting efforts.
6. All user messages: List ALL user messages that are not tool results.
7. Pending Tasks: Outline any pending tasks.
8. Work Completed: Describe what was accomplished by the end of this portion.
9. Context for Continuing Work: Summarize any context, decisions, or state that would be needed \
to understand and continue the work in subsequent messages.

Please provide your summary following this structure, ensuring precision and \
thoroughness in your response.";

/// Build the full compaction system prompt.
pub fn get_compact_prompt() -> String {
    format!("{}{}{}", NO_TOOLS_PREAMBLE, BASE_COMPACT_PROMPT, NO_TOOLS_TRAILER)
}

/// Build the partial compaction system prompt for a given direction.
pub fn get_partial_compact_prompt(direction: PartialCompactDirection) -> String {
    let template = match direction {
        PartialCompactDirection::UpTo => PARTIAL_COMPACT_UP_TO_PROMPT,
        PartialCompactDirection::From => PARTIAL_COMPACT_PROMPT,
    };
    format!("{}{}{}", NO_TOOLS_PREAMBLE, template, NO_TOOLS_TRAILER)
}

/// Format a raw compaction summary by stripping the `<analysis>` scratchpad
/// and extracting the `<summary>` block content. Collapses extra whitespace.
pub fn format_compact_summary(raw: &str) -> String {
    let re_analysis = match Regex::new(r"<analysis>[\s\S]*?</analysis>") {
        Ok(re) => re,
        Err(_) => return raw.trim().to_string(),
    };
    let re_summary = match Regex::new(r"<summary>([\s\S]*?)</summary>") {
        Ok(re) => re,
        Err(_) => return raw.trim().to_string(),
    };
    let re_whitespace = match Regex::new(r"\n\n+") {
        Ok(re) => re,
        Err(_) => return raw.trim().to_string(),
    };

    let mut formatted = raw.to_string();

    // Strip analysis section.
    formatted = re_analysis.replace(&formatted, "").to_string();

    // Extract and format summary section.
    if let Some(caps) = re_summary.captures(&formatted) {
        let content = caps.get(1).map(|m| m.as_str()).unwrap_or("");
        formatted = re_summary
            .replace(&formatted, &format!("Summary:\n{}", content.trim()))
            .to_string();
    }

    // Clean up extra whitespace.
    formatted = re_whitespace.replace_all(&formatted, "\n\n").to_string();
    formatted.trim().to_string()
}

/// Build the user-facing summary message shown after compaction.
///
/// Displays token reduction statistics when both pre and post counts
/// are available.
pub fn get_compact_user_summary_message(
    pre_tokens: Option<usize>,
    post_tokens: Option<usize>,
) -> String {
    match (pre_tokens, post_tokens) {
        (Some(pre), Some(post)) => {
            let reduction = if pre > 0 {
                ((pre.saturating_sub(post)) * 100) / pre
            } else {
                0
            };
            format!(
                "Context compacted: {} -> {} tokens ({}% reduction)",
                pre, post, reduction
            )
        }
        (Some(pre), None) => format!("Context compacted from {} tokens", pre),
        (None, Some(post)) => format!("Context compacted to {} tokens", post),
        (None, None) => "Context compacted".to_string(),
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn compact_prompt_contains_key_sections() {
        let prompt = get_compact_prompt();
        assert!(prompt.contains("CRITICAL: Respond with TEXT ONLY"));
        assert!(prompt.contains("Primary Request and Intent"));
    }

    #[test]
    fn partial_compact_prompt_from_direction() {
        let prompt = get_partial_compact_prompt(PartialCompactDirection::From);
        assert!(prompt.contains("RECENT portion"));
        assert!(prompt.contains("CRITICAL: Respond with TEXT ONLY"));
    }

    #[test]
    fn partial_compact_prompt_up_to_direction() {
        let prompt = get_partial_compact_prompt(PartialCompactDirection::UpTo);
        assert!(prompt.contains("continuing session"));
    }

    #[test]
    fn format_summary_strips_analysis() {
        let input = "<analysis>thinking here</analysis>\n\n<summary>the summary</summary>";
        let result = format_compact_summary(input);
        assert!(!result.contains("thinking here"));
        assert!(result.contains("the summary"));
    }

    #[test]
    fn format_summary_extracts_summary_block() {
        let input = "<summary>1. Request: fix bug\n2. Files: main.rs</summary>";
        let result = format_compact_summary(input);
        assert!(result.contains("Summary:"));
        assert!(result.contains("fix bug"));
    }

    #[test]
    fn user_summary_both_tokens() {
        let msg = get_compact_user_summary_message(Some(100_000), Some(30_000));
        assert!(msg.contains("100000"));
        assert!(msg.contains("30000"));
        assert!(msg.contains("70%"));
    }

    #[test]
    fn user_summary_no_tokens() {
        let msg = get_compact_user_summary_message(None, None);
        assert_eq!(msg, "Context compacted");
    }

    #[test]
    fn user_summary_pre_only() {
        let msg = get_compact_user_summary_message(Some(50_000), None);
        assert!(msg.contains("50000"));
        assert!(msg.contains("from"));
    }

    #[test]
    fn user_summary_zero_pre_tokens() {
        let msg = get_compact_user_summary_message(Some(0), Some(0));
        assert!(msg.contains("0%"));
    }
}
