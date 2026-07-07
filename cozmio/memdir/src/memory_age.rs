//! Days elapsed since mtime and human-readable staleness notes.
//!
//! Models are poor at date arithmetic -- a raw ISO timestamp doesn't trigger
//! staleness reasoning the way "47 days ago" does. The freshness functions
//! produce point-in-time caveats for memories older than 1 day.

use chrono::Utc;

/// Milliseconds per day (86_400_000).
const MS_PER_DAY: i64 = 86_400_000;

/// Days elapsed since `mtime_ms`. Floor-rounded: 0 for today, 1 for
/// yesterday, 2+ for older. Negative inputs (future mtime, clock skew)
/// clamp to 0.
pub fn memory_age_days(mtime_ms: f64) -> i64 {
    let now_ms = Utc::now().timestamp_millis();
    let elapsed = now_ms - mtime_ms as i64;
    let days = elapsed / MS_PER_DAY;
    days.max(0)
}

/// Human-readable age string. Models are poor at date arithmetic --
/// a raw ISO timestamp doesn't trigger staleness reasoning the way
/// "47 days ago" does.
pub fn memory_age(mtime_ms: f64) -> String {
    let d = memory_age_days(mtime_ms);
    match d {
        0 => "today".to_string(),
        1 => "yesterday".to_string(),
        _ => format!("{} days ago", d),
    }
}

/// Plain-text staleness caveat for memories >1 day old. Returns `""`
/// for fresh (today/yesterday) memories -- warning there is noise.
///
/// Use this when the consumer already provides its own wrapping
/// (e.g. messages relevant_memories -> wrap_messages_in_system_reminder).
///
/// Motivated by user reports of stale code-state memories (file:line
/// citations to code that has since changed) being asserted as fact --
/// the citation makes the stale claim sound more authoritative, not less.
pub fn memory_freshness_text(mtime_ms: f64) -> String {
    let d = memory_age_days(mtime_ms);
    if d <= 1 {
        return String::new();
    }
    format!(
        "This memory is {} days old. \
         Memories are point-in-time observations, not live state \u{2014} \
         claims about code behavior or file:line citations may be outdated. \
         Verify against current code before asserting as fact.",
        d
    )
}

/// Per-memory staleness note wrapped in `<system-reminder>` tags.
/// Returns `""` for memories <= 1 day old. Use this for callers that
/// don't add their own system-reminder wrapper (e.g. FileReadTool output).
pub fn memory_freshness_note(mtime_ms: f64) -> String {
    let text = memory_freshness_text(mtime_ms);
    if text.is_empty() {
        return String::new();
    }
    format!("<system-reminder>{}</system-reminder>\n", text)
}

// ---------------------------------------------------------------------------
// Tests
// ---------------------------------------------------------------------------

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn memory_age_days_recent_is_zero() {
        // mtime of "right now" should be 0 days old.
        let now_ms = Utc::now().timestamp_millis() as f64;
        assert_eq!(memory_age_days(now_ms), 0);
    }

    #[test]
    fn memory_age_days_one_day_ago() {
        let now_ms = Utc::now().timestamp_millis() as f64;
        let one_day_ago = now_ms - MS_PER_DAY as f64;
        assert_eq!(memory_age_days(one_day_ago), 1);
    }

    #[test]
    fn memory_age_days_future_clamps_to_zero() {
        // Clock skew: mtime in the future.
        let future_ms = (Utc::now().timestamp_millis() + 100_000) as f64;
        assert_eq!(memory_age_days(future_ms), 0);
    }

    #[test]
    fn memory_age_today() {
        let now_ms = Utc::now().timestamp_millis() as f64;
        assert_eq!(memory_age(now_ms), "today");
    }

    #[test]
    fn memory_age_yesterday() {
        let now_ms = Utc::now().timestamp_millis() as f64;
        let yesterday = now_ms - MS_PER_DAY as f64;
        assert_eq!(memory_age(yesterday), "yesterday");
    }

    #[test]
    fn memory_age_older() {
        let now_ms = Utc::now().timestamp_millis() as f64;
        let five_days = now_ms - (5 * MS_PER_DAY) as f64;
        assert_eq!(memory_age(five_days), "5 days ago");
    }

    #[test]
    fn memory_freshness_text_fresh_is_empty() {
        let now_ms = Utc::now().timestamp_millis() as f64;
        assert!(memory_freshness_text(now_ms).is_empty());
    }

    #[test]
    fn memory_freshness_text_yesterday_is_empty() {
        let now_ms = Utc::now().timestamp_millis() as f64;
        let yesterday = now_ms - MS_PER_DAY as f64;
        assert!(memory_freshness_text(yesterday).is_empty());
    }

    #[test]
    fn memory_freshness_text_stale_contains_warning() {
        let now_ms = Utc::now().timestamp_millis() as f64;
        let five_days = now_ms - (5 * MS_PER_DAY) as f64;
        let text = memory_freshness_text(five_days);
        assert!(text.contains("5 days old"));
        assert!(text.contains("point-in-time"));
        assert!(text.contains("Verify against current code"));
    }

    #[test]
    fn memory_freshness_note_fresh_is_empty() {
        let now_ms = Utc::now().timestamp_millis() as f64;
        assert!(memory_freshness_note(now_ms).is_empty());
    }

    #[test]
    fn memory_freshness_note_stale_wrapped() {
        let now_ms = Utc::now().timestamp_millis() as f64;
        let five_days = now_ms - (5 * MS_PER_DAY) as f64;
        let note = memory_freshness_note(five_days);
        assert!(note.starts_with("<system-reminder>"));
        assert!(note.ends_with("</system-reminder>\n"));
    }
}
