//! Common date utility constants and functions.
//!
//! Adapted from Claude Code's common.ts. Provides date formatting
//! for prompts and session tracking.

use chrono::Local;
use once_cell::sync::Lazy;

/// Returns the LOCAL date in ISO format (YYYY-MM-DD).
///
/// Checks for `COZMIO_OVERRIDE_DATE` env var for testing overrides.
pub fn get_local_iso_date() -> String {
    if let Ok(override_date) = std::env::var("COZMIO_OVERRIDE_DATE") {
        return override_date;
    }
    Local::now().format("%Y-%m-%d").to_string()
}

/// Memoized session start date — captures the date once at session start.
/// Used for prompt-cache stability so the date doesn't change mid-session.
pub static SESSION_START_DATE: Lazy<String> = Lazy::new(get_local_iso_date);

/// Returns "Month YYYY" (e.g. "February 2026") in the user's local timezone.
/// Changes monthly, not daily — used in tool prompts to minimize cache busting.
pub fn get_local_month_year() -> String {
    let date = std::env::var("COZMIO_OVERRIDE_DATE")
        .ok()
        .and_then(|d| chrono::NaiveDate::parse_from_str(&d, "%Y-%m-%d").ok());
    match date {
        Some(d) => d.format("%B %Y").to_string(),
        None => Local::now().format("%B %Y").to_string(),
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn local_iso_date_format() {
        let date = get_local_iso_date();
        assert!(date.len() == 10, "expected YYYY-MM-DD, got: {}", date);
        assert!(date.contains('-'), "expected dashes in date");
    }

    #[test]
    fn session_start_date_is_set() {
        let date = SESSION_START_DATE.as_str();
        assert!(!date.is_empty());
    }

    #[test]
    fn local_month_year_format() {
        let my = get_local_month_year();
        // Should be like "February 2026"
        assert!(my.contains(' '), "expected space in month-year: {}", my);
    }
}
