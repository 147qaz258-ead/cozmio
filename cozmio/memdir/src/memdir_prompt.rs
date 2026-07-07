//! Memory-directory prompt construction: searching-past-context section,
//! assistant daily-log prompt, and the unified `load_memory_prompt` entry point.

use crate::memdir::{
    build_memory_lines, ensure_memory_dir_exists, log_memory_dir_counts, ENTRYPOINT_NAME,
};
use crate::memory_types::WHAT_NOT_TO_SAVE_SECTION;
use crate::paths::{get_auto_mem_path, is_auto_memory_enabled};

/// Grep tool name — matches the tool registration in `tools::grep::prompt::NAME`.
const GREP_TOOL_NAME: &str = "Grep";

/// Build the "Searching past context" section.
///
/// In the original TS codebase this was gated by
/// `getFeatureValue_CACHED_MAY_BE_STALE('tengu_coral_fern', false)`.
/// In Cozmio the search-past-context section is always included since the grep
/// tool is always available.
pub fn build_searching_past_context_section(auto_mem_dir: &str) -> Vec<String> {
    let project_dir = get_project_dir();
    let embedded = has_embedded_search_tools() || is_repl_mode_enabled();

    let mem_search = if embedded {
        format!(
            "grep -rn \"<search term>\" {} --include=\"*.md\"",
            auto_mem_dir
        )
    } else {
        format!(
            "{} with pattern=\"<search term>\" path=\"{}\" glob=\"*.md\"",
            GREP_TOOL_NAME, auto_mem_dir
        )
    };

    let transcript_search = if embedded {
        format!(
            "grep -rn \"<search term>\" {}/ --include=\"*.jsonl\"",
            project_dir
        )
    } else {
        format!(
            "{} with pattern=\"<search term>\" path=\"{}/\" glob=\"*.jsonl\"",
            GREP_TOOL_NAME, project_dir
        )
    };

    vec![
        "## Searching past context".to_string(),
        String::new(),
        "When looking for past context:".to_string(),
        "1. Search topic files in your memory directory:".to_string(),
        "```".to_string(),
        mem_search,
        "```".to_string(),
        "2. Session transcript logs (last resort — large files, slow):".to_string(),
        "```".to_string(),
        transcript_search,
        "```".to_string(),
        "Use narrow search terms (error messages, file paths, function names) rather than broad keywords.".to_string(),
        String::new(),
    ]
}

/// Assistant-mode daily-log prompt. Gated behind feature("kairos").
///
/// Assistant sessions are effectively perpetual, so the agent writes memories
/// append-only to a date-named log file rather than maintaining MEMORY.md as
/// a live index. A separate nightly /dream skill distills logs into topic
/// files + MEMORY.md. MEMORY.md is still loaded into context (via claudemd.ts)
/// as the distilled index — this prompt only changes where NEW memories go.
#[cfg(feature = "kairos")]
fn build_assistant_daily_log_prompt(skip_index: bool) -> String {
    let memory_dir = get_auto_mem_path();
    // Describe the path as a pattern rather than inlining today's literal path:
    // this prompt is cached by systemPromptSection('memory', ...) and NOT
    // invalidated on date change. The model derives the current date from the
    // date_change attachment rather than the user-context message.
    let log_path_pattern = format!("{}/logs/YYYY/MM/YYYY-MM-DD.md", memory_dir);

    let mut lines: Vec<String> = vec![
        "# auto memory".to_string(),
        String::new(),
        format!(
            "You have a persistent, file-based memory system found at: `{}`",
            memory_dir
        ),
        String::new(),
        "This session is long-lived. As you work, record anything worth remembering by **appending** to today's daily log file:".to_string(),
        String::new(),
        format!("`{}`", log_path_pattern),
        String::new(),
        "Substitute today's date (from `currentDate` in your context) for `YYYY-MM-DD`. When the date rolls over mid-session, start appending to the new day's file.".to_string(),
        String::new(),
        "Write each entry as a short timestamped bullet. Create the file (and parent directories) on first write if it does not exist. Do not rewrite or reorganize the log — it is append-only. A separate nightly process distills these logs into `MEMORY.md` and topic files.".to_string(),
        String::new(),
        "## What to log".to_string(),
        "- User corrections and preferences (\"use bun, not npm\"; \"stop summarizing diffs\")".to_string(),
        "- Facts about the user, their role, or their goals".to_string(),
        "- Project context that is not derivable from the code (deadlines, incidents, decisions and their rationale)".to_string(),
        "- Pointers to external systems (dashboards, Linear projects, Slack channels)".to_string(),
        "- Anything the user explicitly asks you to remember".to_string(),
        String::new(),
    ];

    lines.extend(WHAT_NOT_TO_SAVE_SECTION.iter().map(|s| s.to_string()));
    lines.push(String::new());

    if !skip_index {
        lines.push(format!("## {}", ENTRYPOINT_NAME));
        lines.push(format!(
            "`{}` is the distilled index (maintained nightly from your logs) and is loaded into your context automatically. Read it for orientation, but do not edit it directly — record new information in today's log instead.",
            ENTRYPOINT_NAME
        ));
        lines.push(String::new());
    }

    lines.extend(build_searching_past_context_section(&memory_dir));

    lines.join("\n")
}

/// Load the unified memory prompt for inclusion in the system prompt.
/// Dispatches based on which memory systems are enabled:
///   - auto + team: combined prompt (both directories)
///   - auto only: memory lines (single directory)
/// Team memory requires auto memory (enforced by is_team_memory_enabled), so
/// there is no team-only branch.
///
/// Returns None when auto memory is disabled.
pub async fn load_memory_prompt() -> Option<String> {
    let auto_enabled = is_auto_memory_enabled();

    // In Cozmio, skip_index maps to a feature flag. Default: false (include
    // the index section). The original TS code used
    // getFeatureValue_CACHED_MAY_BE_STALE('tengu_moth_copse', false).
    let skip_index = get_skip_index_flag();

    // KAIROS daily-log mode takes precedence over TEAMMEM: the append-only
    // log paradigm does not compose with team sync (which expects a shared
    // MEMORY.md that both sides read + write).
    #[cfg(feature = "kairos")]
    {
        if auto_enabled && get_kairos_active() {
            log_memory_dir_counts(&get_auto_mem_path(), "auto");
            return Some(build_assistant_daily_log_prompt(skip_index));
        }
    }

    // Cowork injects memory-policy text via env var; thread into all builders.
    let extra_guidelines = std::env::var("CLAUDE_COWORK_MEMORY_EXTRA_GUIDELINES")
        .ok()
        .and_then(|s| {
            if s.trim().is_empty() {
                None
            } else {
                Some(vec![s])
            }
        });

    #[cfg(feature = "teammem")]
    {
        if crate::memdir::team_mem_paths::is_team_memory_enabled() {
            let auto_dir = get_auto_mem_path();
            let team_dir = crate::memdir::team_mem_paths::get_team_mem_path();
            // Harness guarantees these directories exist so the model can write
            // without checking. The prompt text reflects this ("already exists").
            // Only creating teamDir is sufficient: get_team_mem_path() is defined as
            // join(get_auto_mem_path(), 'team'), so recursive mkdir of the team dir
            // creates the auto dir as a side effect.
            ensure_memory_dir_exists(&team_dir).await;
            log_memory_dir_counts(&auto_dir, "auto");
            log_memory_dir_counts(&team_dir, "team");
            return Some(
                crate::memdir::team_mem_prompts::build_combined_memory_prompt(
                    extra_guidelines.as_deref(),
                    skip_index,
                ),
            );
        }
    }

    if auto_enabled {
        let auto_dir = get_auto_mem_path();
        // Harness guarantees the directory exists so the model can write without
        // checking. The prompt text reflects this ("already exists").
        ensure_memory_dir_exists(&auto_dir).await;
        log_memory_dir_counts(&auto_dir, "auto");
        return Some(
            build_memory_lines(
                "auto memory",
                &auto_dir,
                extra_guidelines.as_deref(),
                skip_index,
            )
            .join("\n"),
        );
    }

    // Memory disabled — log telemetry
    let disabled_by_env_var = is_env_truthy(
        std::env::var("CLAUDE_CODE_DISABLE_AUTO_MEMORY")
            .ok()
            .as_deref(),
    );
    let disabled_by_setting =
        !disabled_by_env_var && get_initial_settings_auto_memory() == Some(false);
    log::info!(
        "tengu_memdir_disabled: disabled_by_env_var={} disabled_by_setting={}",
        disabled_by_env_var,
        disabled_by_setting
    );

    // Gate on the team-memory feature flag directly, not is_team_memory_enabled() —
    // that function checks is_auto_memory_enabled() first, which is definitionally
    // false in this branch. We want "was this user in the team-memory cohort at all."
    #[cfg(feature = "teammem")]
    {
        log::info!("tengu_team_memdir_disabled");
    }

    None
}

// ---------------------------------------------------------------------------
// Internal helpers
// ---------------------------------------------------------------------------

/// Check whether the env var value is truthy ("1", "true", "yes").
fn is_env_truthy(val: Option<&str>) -> bool {
    match val {
        Some(v) => matches!(v.to_lowercase().as_str(), "1" | "true" | "yes"),
        None => false,
    }
}

/// Check whether embedded search tools (ugrep) are available.
/// In Cozmio the grep tool is always present, so this defaults to false
/// (meaning we use the tool form, not the raw shell form).
fn has_embedded_search_tools() -> bool {
    false
}

/// Check whether REPL mode is enabled.
fn is_repl_mode_enabled() -> bool {
    // Cozmio does not currently have REPL mode.
    false
}

/// Get the project directory for transcript search paths.
/// Falls back to the current working directory.
fn get_project_dir() -> String {
    std::env::current_dir()
        .map(|p| p.display().to_string())
        .unwrap_or_else(|_| ".".to_string())
}

/// Whether to skip the index (MEMORY.md) section in prompts.
/// Maps to the `tengu_moth_copse` feature flag in the original TS codebase.
/// In Cozmio this defaults to false (include the index).
fn get_skip_index_flag() -> bool {
    false
}

/// Read the autoMemoryEnabled setting from initial settings.
/// Returns None if the setting is not present (meaning: use the default,
/// which is enabled).
fn get_initial_settings_auto_memory() -> Option<bool> {
    // In Cozmio, the effective config does not yet carry an explicit
    // `auto_memory_enabled` field. When it is added to `MemoryConfig`,
    // this function should read it from there. For now, return None
    // (meaning: no explicit opt-out, default to enabled).
    None
}

/// Check whether KAIROS mode is active.
/// Only compiled when the `kairos` feature is enabled.
#[cfg(feature = "kairos")]
fn get_kairos_active() -> bool {
    // In Cozmio, KAIROS mode is controlled by an env var.
    is_env_truthy(std::env::var("COZMIO_KAIROS_ACTIVE").ok().as_deref())
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn searching_past_context_section_contains_header() {
        let section = build_searching_past_context_section("/tmp/mem");
        assert!(section[0].contains("Searching past context"));
    }

    #[test]
    fn searching_past_context_section_has_two_code_blocks() {
        let section = build_searching_past_context_section("/tmp/mem");
        let code_block_count = section.iter().filter(|l| *l == "```").count();
        assert_eq!(code_block_count, 4); // 2 opening + 2 closing
    }

    #[test]
    fn is_env_truthy_handles_common_cases() {
        assert!(is_env_truthy(Some("1")));
        assert!(is_env_truthy(Some("true")));
        assert!(is_env_truthy(Some("True")));
        assert!(is_env_truthy(Some("YES")));
        assert!(!is_env_truthy(Some("0")));
        assert!(!is_env_truthy(Some("false")));
        assert!(!is_env_truthy(Some("no")));
        assert!(!is_env_truthy(None));
        assert!(!is_env_truthy(Some("")));
    }
}
