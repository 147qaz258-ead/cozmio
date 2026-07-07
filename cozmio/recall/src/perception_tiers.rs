//! Hot/Warm/Cold tiered perception.
//! Hot is current screen, Warm is today's evidence, Cold is on-demand only.
//! All gates are mechanical: no semantic intent, priority, or workflow labels.

use std::path::Path;

use rusqlite::Connection;

use super::perception::estimate_tokens;
use super::perception::{
    perceive, DetailLevel, HistoricalPerceptionEntry, PerceptionResult, PerceptionScope, TimeRange,
};

// Tier types

/// Which perception tier a result belongs to.
///
/// Tiers control injection policy, NOT data semantics.
#[derive(Debug, Clone, PartialEq, Eq)]
pub enum PerceptionTier {
    /// Always injected. Budget: ~2KB. Scope: CurrentScreen.
    Hot,
    /// Conditional injection (task switch or today keyword). Budget: ~50KB.
    /// Scope: Today.
    Warm,
    /// On-demand only. Not auto-injected.
    Cold,
}

/// The assembled tiered perception result for a session turn.
#[derive(Debug, Clone)]
pub struct TieredPerception {
    /// Hot tier: always injected (CurrentScreen, last 5 min).
    pub hot: Option<PerceptionResult>,
    /// Warm tier: conditional injection (Today scope).
    pub warm: Option<PerceptionResult>,
    /// Cold tier: on-demand only. Not populated by default.
    pub cold: Option<PerceptionResult>,
    /// Total estimated token count across all populated tiers.
    pub total_token_count: usize,
}

impl TieredPerception {
    /// Create an empty tiered perception.
    pub fn empty() -> Self {
        Self {
            hot: None,
            warm: None,
            cold: None,
            total_token_count: 0,
        }
    }
}

// Token budgets

/// Token budget for local models.
const LOCAL_MODEL_TOKEN_BUDGET: usize = 2000;
/// Token budget for remote models.
const REMOTE_MODEL_TOKEN_BUDGET: usize = 50000;
/// Size limit for hot tier content (bytes). 2KB target.
const HOT_SIZE_LIMIT_BYTES: usize = 2048;
/// Size limit for warm tier content (bytes). 50KB target.
const WARM_SIZE_LIMIT_BYTES: usize = 51200;
/// Task switch detection window in milliseconds. 30 seconds.
const TASK_SWITCH_WINDOW_MS: i64 = 30_000;

// Core builder

/// Build the tiered perception for a session turn.
///
/// Pure mechanical function — NO model calls.
///
/// # Arguments
///
/// * `data_dir` — application data directory
/// * `screen_db` — open connection to `screen_memory.db`
/// * `user_message` — optional user message for keyword detection
/// * `is_local_model` — true for local models (2000 token budget), false for remote (50000)
///
/// # Forbidden fields
///
/// The output must NOT contain: importance, urgency, focus, is_focused,
/// user_intent, task_stage, is_oscillating, stuck, etc.
pub fn build_tiered_perception(
    data_dir: &Path,
    screen_db: &Connection,
    user_message: Option<&str>,
    is_local_model: bool,
) -> TieredPerception {
    let max_tokens = if is_local_model {
        LOCAL_MODEL_TOKEN_BUDGET
    } else {
        REMOTE_MODEL_TOKEN_BUDGET
    };

    let mut total_token_count: usize = 0;
    let no_historical_entries: &[HistoricalPerceptionEntry] = &[];

    // 1. Hot tier: always inject — CurrentScreen, last 5 min, Low detail.
    let hot = perceive(
        PerceptionScope::CurrentScreen,
        TimeRange::last_5min(),
        DetailLevel::Low,
        screen_db,
        no_historical_entries,
        data_dir,
    )
    .ok()
    .and_then(|r| {
        if r.content.is_empty() {
            None
        } else if r.content.len() > HOT_SIZE_LIMIT_BYTES {
            let downsampled = downsample(&r.content, HOT_SIZE_LIMIT_BYTES / 4);
            Some(PerceptionResult {
                token_count: estimate_tokens(&downsampled),
                content: downsampled,
                source: r.source,
                time_range: r.time_range,
            })
        } else {
            Some(r)
        }
    });

    if let Some(ref h) = hot {
        total_token_count += h.token_count;
    }

    // 2. Warm tier: conditional — Today scope, Medium detail.
    let should_inject_warm =
        is_task_switch(screen_db) || user_message_contains_today_keyword(user_message);

    let warm = if should_inject_warm && total_token_count < max_tokens {
        let warm_budget_tokens = max_tokens.saturating_sub(total_token_count);
        perceive(
            PerceptionScope::Today,
            TimeRange::unbounded(),
            DetailLevel::Medium,
            screen_db,
            no_historical_entries,
            data_dir,
        )
        .ok()
        .and_then(|r| {
            if r.content.is_empty() {
                return None;
            }
            if r.token_count > warm_budget_tokens || r.content.len() > WARM_SIZE_LIMIT_BYTES {
                let target_tokens = warm_budget_tokens.min(WARM_SIZE_LIMIT_BYTES / 4);
                let downsampled = downsample(&r.content, target_tokens);
                Some(PerceptionResult {
                    token_count: estimate_tokens(&downsampled),
                    content: downsampled,
                    source: r.source,
                    time_range: r.time_range,
                })
            } else {
                Some(r)
            }
        })
    } else {
        None
    };

    if let Some(ref w) = warm {
        total_token_count += w.token_count;
    }

    // 3. Cold tier: not auto-injected.
    TieredPerception {
        hot,
        warm,
        cold: None,
        total_token_count,
    }
}

// Task switch detection — purely mechanical

/// Check if a window switch occurred in the last 30 seconds.
///
/// Mechanical: queries `window_events` table for rows with
/// `trigger_reason = 'WindowChange'` within the last 30 seconds.
/// NO semantic judgment about what the switch "means".
pub fn is_task_switch(screen_db: &Connection) -> bool {
    let cutoff_ms = chrono::Utc::now().timestamp_millis() - TASK_SWITCH_WINDOW_MS;

    let count: i64 = screen_db
        .query_row(
            "SELECT COUNT(*) FROM window_events \
             WHERE trigger_reason = 'WindowChange' \
             AND timestamp_ms >= ?1",
            rusqlite::params![cutoff_ms],
            |row| row.get(0),
        )
        .unwrap_or(0);

    count > 0
}

// Today keyword detection — purely mechanical

/// Keywords that indicate the user is asking about current/recent context.
const TODAY_KEYWORDS: &[&str] = &[
    "今天", "today", "刚才", "recent", "最近", "now", "just", "current",
];

/// Check if the user message contains a "today" keyword.
///
/// Mechanical: case-insensitive substring match against a fixed keyword list.
/// NO semantic judgment about what the user "means".
pub fn user_message_contains_today_keyword(msg: Option<&str>) -> bool {
    let msg = match msg {
        Some(m) if !m.is_empty() => m,
        _ => return false,
    };
    let msg_lower = msg.to_lowercase();
    TODAY_KEYWORDS.iter().any(|kw| msg_lower.contains(kw))
}

// Downsample — purely mechanical

/// Downsample content to fit within a target token budget.
///
/// Strategy (purely mechanical, no semantic sorting):
/// 1. Keep all header lines (starting with `#`).
/// 2. Keep lines containing error keywords (`error`, `fail`, `panic`, `crash`).
/// 3. Add remaining lines until target token budget is reached.
/// 4. Append a truncation marker if content was removed.
pub fn downsample(content: &str, target_tokens: usize) -> String {
    if estimate_tokens(content) <= target_tokens {
        return content.to_string();
    }

    let lines: Vec<&str> = content.lines().collect();
    let mut kept = Vec::new();
    let mut token_count: usize = 0;

    // Pass 1: headers.
    for line in &lines {
        if line.trim_start().starts_with('#') {
            kept.push(*line);
            token_count += estimate_tokens(line);
        }
    }

    // Pass 2: error lines.
    for line in &lines {
        if kept.contains(line) {
            continue;
        }
        let lower = line.to_lowercase();
        if lower.contains("error")
            || lower.contains("fail")
            || lower.contains("panic")
            || lower.contains("crash")
        {
            kept.push(*line);
            token_count += estimate_tokens(line);
        }
    }

    // Pass 3: remaining lines until budget.
    for line in &lines {
        if kept.contains(line) {
            continue;
        }
        let line_tokens = estimate_tokens(line);
        if token_count + line_tokens > target_tokens {
            break;
        }
        kept.push(*line);
        token_count += line_tokens;
    }

    let mut result = kept.join("\n");
    if result.len() < content.len() {
        result.push_str("\n... (truncated)");
    }
    result
}

#[cfg(test)]
#[path = "perception_tiers_tests.rs"]
mod tests;

#[cfg(test)]
#[path = "perception_tiers_extra_tests.rs"]
mod extra_tests;
