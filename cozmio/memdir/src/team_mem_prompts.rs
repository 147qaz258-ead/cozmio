//! Team memory prompt construction — gated behind `untranslated` feature.
//! Depends on `paths` and `team_mem_paths` modules which require translation.

use crate::memdir::{
    build_searching_past_context_section, DIRS_EXIST_GUIDANCE, ENTRYPOINT_NAME,
    MAX_ENTRYPOINT_LINES,
};
use crate::memory_types::{
    MEMORY_DRIFT_CAVEAT, MEMORY_FRONTMATTER_EXAMPLE, TRUSTING_RECALL_SECTION,
    TYPES_SECTION_COMBINED, WHAT_NOT_TO_SAVE_SECTION,
};
use crate::paths::get_auto_mem_path;
use crate::team_mem_paths::get_team_mem_path;

/// Build the combined prompt when both auto memory and team memory are enabled.
/// Closed four-type taxonomy (user / feedback / project / reference) with
/// per-type <scope> guidance embedded in XML-style <type> blocks.
pub fn build_combined_memory_prompt(
    extra_guidelines: Option<&[String]>,
    skip_index: bool,
) -> String {
    let auto_dir = get_auto_mem_path();
    let team_dir = get_team_mem_path();
    // Display-form of the team directory path for prompt interpolation.
    // get_team_mem_path() returns PathBuf; get_auto_mem_path() returns String.
    let team_dir_str = team_dir.display().to_string();

    let mut lines: Vec<String> = Vec::new();

    lines.push("# Memory".to_string());
    lines.push(String::new());
    lines.push(format!(
        "You have a persistent, file-based memory system with two directories: a private directory at `{}` and a shared team directory at `{}`. {}",
        auto_dir, team_dir_str, DIRS_EXIST_GUIDANCE
    ));
    lines.push(String::new());
    lines.push(
        "You should build up this memory system over time so that future conversations can have a complete picture of who the user is, how they'd like to collaborate with you, what behaviors to avoid or repeat, and the context behind the work the user gives you.".to_string()
    );
    lines.push(String::new());
    lines.push(
        "If the user explicitly asks you to remember something, save it immediately as whichever type fits best. If they ask you to forget something, find and remove the relevant entry.".to_string()
    );
    lines.push(String::new());
    lines.push("## Memory scope".to_string());
    lines.push(String::new());
    lines.push("There are two scope levels:".to_string());
    lines.push(String::new());
    lines.push(format!(
        "- private: memories that are private between you and the current user. They persist across conversations with only this specific user and are stored at the root `{}`.",
        auto_dir
    ));
    lines.push(format!(
        "- team: memories that are shared with and contributed by all of the users who work within this project directory. Team memories are synced at the beginning of every session and they are stored at `{}`.",
        team_dir_str
    ));
    lines.push(String::new());

    // TYPES_SECTION_COMBINED
    lines.extend(TYPES_SECTION_COMBINED.iter().map(|s| s.to_string()));

    // WHAT_NOT_TO_SAVE_SECTION
    lines.extend(WHAT_NOT_TO_SAVE_SECTION.iter().map(|s| s.to_string()));

    lines.push("- You MUST avoid saving sensitive data within shared team memories. For example, never save API keys or user credentials.".to_string());
    lines.push(String::new());

    // How to save — branches on skip_index
    if skip_index {
        lines.push("## How to save memories".to_string());
        lines.push(String::new());
        lines.push("Write each memory to its own file in the chosen directory (private or team, per the type's scope guidance) using this frontmatter format:".to_string());
        lines.push(String::new());
        lines.extend(MEMORY_FRONTMATTER_EXAMPLE.iter().map(|s| s.to_string()));
        lines.push(String::new());
        lines.push("- Keep the name, description, and type fields in memory files up-to-date with the content".to_string());
        lines.push("- Organize memory semantically by topic, not chronologically".to_string());
        lines.push("- Update or remove memories that turn out to be wrong or outdated".to_string());
        lines.push("- Do not write duplicate memories. First check if there is an existing memory you can update before writing a new one.".to_string());
    } else {
        lines.push("## How to save memories".to_string());
        lines.push(String::new());
        lines.push("Saving a memory is a two-step process:".to_string());
        lines.push(String::new());
        lines.push("**Step 1** \u{2014} write the memory to its own file in the chosen directory (private or team, per the type's scope guidance) using this frontmatter format:".to_string());
        lines.push(String::new());
        lines.extend(MEMORY_FRONTMATTER_EXAMPLE.iter().map(|s| s.to_string()));
        lines.push(String::new());
        lines.push(format!(
            "**Step 2** \u{2014} add a pointer to that file in the same directory's `{}`. Each directory (private and team) has its own `{}` index \u{2014} each entry should be one line, under ~150 characters: `- [Title](file.md) \u{2014} one-line hook`. They have no frontmatter. Never write memory content directly into a `{}`.",
            ENTRYPOINT_NAME, ENTRYPOINT_NAME, ENTRYPOINT_NAME
        ));
        lines.push(String::new());
        lines.push(format!(
            "- Both `{}` indexes are loaded into your conversation context \u{2014} lines after {} will be truncated, so keep them concise",
            ENTRYPOINT_NAME, MAX_ENTRYPOINT_LINES
        ));
        lines.push("- Keep the name, description, and type fields in memory files up-to-date with the content".to_string());
        lines.push("- Organize memory semantically by topic, not chronologically".to_string());
        lines.push("- Update or remove memories that turn out to be wrong or outdated".to_string());
        lines.push("- Do not write duplicate memories. First check if there is an existing memory you can update before writing a new one.".to_string());
    }

    lines.push(String::new());

    lines.push("## When to access memories".to_string());
    lines.push("- When memories (personal or team) seem relevant, or the user references prior work with them or others in their organization.".to_string());
    lines.push(
        "- You MUST access memory when the user explicitly asks you to check, recall, or remember."
            .to_string(),
    );
    lines.push("- If the user says to *ignore* or *not use* memory: proceed as if MEMORY.md were empty. Do not apply remembered facts, cite, compare against, or mention memory content.".to_string());
    lines.push(MEMORY_DRIFT_CAVEAT.to_string());
    lines.push(String::new());

    // TRUSTING_RECALL_SECTION
    lines.extend(TRUSTING_RECALL_SECTION.iter().map(|s| s.to_string()));

    lines.push(String::new());

    lines.push("## Memory and other forms of persistence".to_string());
    lines.push("Memory is one of several persistence mechanisms available to you as you assist the user in a given conversation. The distinction is often that memory can be recalled in future conversations and should not be used for persisting information that is only useful within the scope of the current conversation.".to_string());
    lines.push("- When to use or update a plan instead of memory: If you are about to start a non-trivial implementation task and would like to reach alignment with the user on your approach you should use a Plan rather than saving this information to memory. Similarly, if you already have a plan within the conversation and you have changed your approach persist that change by updating the plan rather than saving a memory.".to_string());
    lines.push("- When to use or update tasks instead of memory: When you need to break your work in current conversation into discrete steps or keep track of your progress use tasks instead of saving to memory. Tasks are great for persisting information about the work that needs to be done in the current conversation, but memory should be reserved for information that will be useful in future conversations.".to_string());

    // Extra guidelines
    if let Some(guidelines) = extra_guidelines {
        lines.extend(guidelines.iter().cloned());
    }

    lines.push(String::new());

    // Searching past context section
    lines.extend(build_searching_past_context_section(&auto_dir));

    lines.join("\n")
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn prompt_contains_both_directory_paths() {
        let prompt = build_combined_memory_prompt(None, false);
        let auto_dir = get_auto_mem_path();
        let team_dir = get_team_mem_path();
        assert!(prompt.contains(&auto_dir));
        assert!(prompt.contains(&team_dir.display().to_string()));
    }

    #[test]
    fn prompt_contains_memory_scope_section() {
        let prompt = build_combined_memory_prompt(None, false);
        assert!(prompt.contains("## Memory scope"));
        assert!(prompt.contains("- private:"));
        assert!(prompt.contains("- team:"));
    }

    #[test]
    fn prompt_contains_types_section() {
        let prompt = build_combined_memory_prompt(None, false);
        assert!(prompt.contains("## Types of memory"));
        assert!(prompt.contains("<types>"));
        assert!(prompt.contains("</types>"));
    }

    #[test]
    fn prompt_contains_what_not_to_save_section() {
        let prompt = build_combined_memory_prompt(None, false);
        assert!(prompt.contains("## What NOT to save in memory"));
    }

    #[test]
    fn prompt_contains_how_to_save_with_index() {
        let prompt = build_combined_memory_prompt(None, false);
        assert!(prompt.contains("## How to save memories"));
        assert!(prompt.contains("**Step 1**"));
        assert!(prompt.contains("**Step 2**"));
        assert!(prompt.contains(ENTRYPOINT_NAME));
    }

    #[test]
    fn prompt_contains_how_to_save_without_index() {
        let prompt = build_combined_memory_prompt(None, true);
        assert!(prompt.contains("## How to save memories"));
        assert!(!prompt.contains("**Step 1**"));
        assert!(!prompt.contains("**Step 2**"));
    }

    #[test]
    fn prompt_contains_when_to_access_section() {
        let prompt = build_combined_memory_prompt(None, false);
        assert!(prompt.contains("## When to access memories"));
        assert!(prompt.contains(MEMORY_DRIFT_CAVEAT));
    }

    #[test]
    fn prompt_contains_trusting_recall_section() {
        let prompt = build_combined_memory_prompt(None, false);
        assert!(prompt.contains("## Before recommending from memory"));
    }

    #[test]
    fn prompt_contains_persistence_section() {
        let prompt = build_combined_memory_prompt(None, false);
        assert!(prompt.contains("## Memory and other forms of persistence"));
    }

    #[test]
    fn prompt_includes_extra_guidelines() {
        let extra = vec![
            "Custom guideline one".to_string(),
            "Custom guideline two".to_string(),
        ];
        let prompt = build_combined_memory_prompt(Some(&extra), false);
        assert!(prompt.contains("Custom guideline one"));
        assert!(prompt.contains("Custom guideline two"));
    }

    #[test]
    fn prompt_without_extra_guidelines() {
        let prompt = build_combined_memory_prompt(None, false);
        assert!(!prompt.contains("Custom guideline"));
    }

    #[test]
    fn skip_index_omits_entrypoint_truncation_line() {
        let with_index = build_combined_memory_prompt(None, false);
        let without_index = build_combined_memory_prompt(None, true);
        assert!(with_index.contains(&format!(
            "lines after {} will be truncated",
            MAX_ENTRYPOINT_LINES
        )));
        assert!(!without_index.contains(&format!(
            "lines after {} will be truncated",
            MAX_ENTRYPOINT_LINES
        )));
    }

    #[test]
    fn prompt_contains_sensitive_data_warning() {
        let prompt = build_combined_memory_prompt(None, false);
        assert!(prompt.contains("You MUST avoid saving sensitive data within shared team memories"));
    }
}
