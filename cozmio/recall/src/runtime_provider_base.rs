use super::*;
pub(crate) const DEFAULT_IDENTITY: &str = "# Identity\n";

/// Token threshold above which a maintenance guide is injected.
pub(crate) const MAINTENANCE_TOKEN_THRESHOLD: usize = 900;

/// PRD §6.7: Hard cap on total resident context tokens.
/// Identity + working-memory + today-evidence + long-term-facts + discovery
/// must not exceed this budget after truncation.
pub(crate) const RESIDENT_TOKEN_BUDGET: usize = 2000;

// ---------------------------------------------------------------------------
// RP-3-3: Database open helpers
// ---------------------------------------------------------------------------

/// Open screen_memory.db read-only. Returns None if the file does not exist
/// or cannot be opened. No world/days fallback — perceive() handles the
/// "no data" case by returning empty content.
pub(crate) fn open_screen_db(data_dir: &Path) -> Option<Connection> {
    let db_path = data_dir
        .join("perception")
        .join("screen")
        .join("db")
        .join("screen_memory.db");
    if !db_path.exists() {
        return None;
    }
    Connection::open_with_flags(
        &db_path,
        rusqlite::OpenFlags::SQLITE_OPEN_READ_ONLY | rusqlite::OpenFlags::SQLITE_OPEN_NO_MUTEX,
    )
    .ok()
}

// ---------------------------------------------------------------------------
// RP-2: Dynamic token budget allocation (PRD §6.7)
// ---------------------------------------------------------------------------

/// RP-2: Dynamic token budget allocation (PRD §6.7, keyword rule matching).
/// Pure mechanical string matching — NOT semantic judgment.
/// The keyword lists are fixed; we do NOT infer user intent.
///
/// Budget is expressed in **tokens** (not lines) to match PRD §6.7.
/// Three columns: active_window (recent activity), long_term_facts, discovery
/// (exploration entry point / high-frequency hints).
#[cfg(test)]
pub(crate) struct BudgetAllocation {
    pub(crate) active_window_tokens: usize,
    pub(crate) long_term_facts_tokens: usize,
    pub(crate) discovery_tokens: usize,
}

#[cfg(test)]
impl BudgetAllocation {
    /// Sum of all three columns — must not exceed RESIDENT_TOKEN_BUDGET.
    pub(crate) fn total(&self) -> usize {
        self.active_window_tokens + self.long_term_facts_tokens + self.discovery_tokens
    }
}

#[cfg(test)]
pub(crate) fn adjust_budget(user_message: Option<&str>) -> BudgetAllocation {
    let msg = user_message.unwrap_or("");
    // Keyword rules (PRD §6.7 dynamic adjustment rules)
    if contains_any(msg, &["刚才", "最近", "今天", "recent", "just", "now"]) {
        BudgetAllocation {
            active_window_tokens: 1000,
            long_term_facts_tokens: 700,
            discovery_tokens: 250,
        }
    } else if contains_any(
        msg,
        &[
            "以前", "之前", "上次", "一般", "通常", "喜欢", "before", "usually", "prefer",
        ],
    ) {
        BudgetAllocation {
            active_window_tokens: 300,
            long_term_facts_tokens: 1500,
            discovery_tokens: 150,
        }
    } else {
        BudgetAllocation {
            active_window_tokens: 800,
            long_term_facts_tokens: 1000,
            discovery_tokens: 150,
        }
    }
}

#[cfg(test)]
pub(crate) fn contains_any(text: &str, keywords: &[&str]) -> bool {
    keywords.iter().any(|k| text.contains(k))
}

// ---------------------------------------------------------------------------
// Token-budgeted text truncation
// ---------------------------------------------------------------------------

/// Truncate text to fit within a token budget.
///
/// Returns the truncated text and whether truncation occurred.
/// Uses `estimate_tokens` for the budget check. Truncates at line
/// boundaries to avoid breaking mid-sentence.
pub(crate) fn truncate_to_token_budget(text: &str, token_budget: usize) -> (String, bool) {
    if estimate_tokens(text) <= token_budget {
        return (text.to_string(), false);
    }
    // Walk lines from the top, accumulating until budget is exceeded.
    let mut accumulated_tokens: usize = 0;
    let mut kept_lines: Vec<&str> = Vec::new();
    for line in text.lines() {
        let line_tokens = estimate_tokens(line);
        if accumulated_tokens + line_tokens > token_budget {
            break;
        }
        accumulated_tokens += line_tokens;
        kept_lines.push(line);
    }
    let truncated =
        !kept_lines.len() == text.lines().count() && estimate_tokens(text) > token_budget;
    (kept_lines.join("\n"), truncated)
}
