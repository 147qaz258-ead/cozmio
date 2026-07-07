//! Perception helpers: token estimation, timestamp conversion, text truncation.

/// Rough token estimate: CJK characters ~1 token each, Latin ~4 chars/token.
pub(crate) fn estimate_tokens(text: &str) -> usize {
    let mut cjk_count: usize = 0;
    let mut other_len: usize = 0;
    for ch in text.chars() {
        if is_cjk(ch) {
            cjk_count += 1;
        } else {
            other_len += ch.len_utf8();
        }
    }
    cjk_count + (other_len / 4)
}

/// Check if a character is in a CJK Unicode block.
pub(crate) fn is_cjk(ch: char) -> bool {
    matches!(ch,
        '\u{4E00}'..='\u{9FFF}'   |  // CJK Unified Ideographs
        '\u{3400}'..='\u{4DBF}'   |  // CJK Unified Ideographs Extension A
        '\u{20000}'..='\u{2A6DF}' |  // CJK Unified Ideographs Extension B
        '\u{2A700}'..='\u{2B73F}' |  // CJK Unified Ideographs Extension C
        '\u{2B740}'..='\u{2B81F}' |  // CJK Unified Ideographs Extension D
        '\u{F900}'..='\u{FAFF}'   |  // CJK Compatibility Ideographs
        '\u{2F800}'..='\u{2FA1F}' |  // CJK Compatibility Ideographs Supplement
        '\u{3000}'..='\u{303F}'   |  // CJK Symbols and Punctuation
        '\u{3040}'..='\u{309F}'   |  // Hiragana
        '\u{30A0}'..='\u{30FF}'   |  // Katakana
        '\u{FF00}'..='\u{FFEF}'      // Halfwidth and Fullwidth Forms
    )
}

/// Convert Unix milliseconds to ISO 8601 string (UTC).
pub(crate) fn ms_to_iso8601(ms: i64) -> String {
    chrono::DateTime::from_timestamp_millis(ms)
        .map(|dt| dt.format("%Y-%m-%dT%H:%M:%S").to_string())
        .unwrap_or_else(|| "1970-01-01T00:00:00".to_string())
}

/// Convert YYYY-MM-DD to Unix milliseconds (start of day, UTC).
pub(crate) fn date_to_ms(date: &str) -> i64 {
    chrono::NaiveDate::parse_from_str(date, "%Y-%m-%d")
        .ok()
        .and_then(|d| d.and_hms_opt(0, 0, 0))
        .map(|dt| dt.and_utc().timestamp_millis())
        .unwrap_or(0)
}

/// Format a Unix timestamp (seconds) as HH:MM UTC.
pub(crate) fn format_timestamp(unix_secs: i64) -> String {
    chrono::DateTime::from_timestamp(unix_secs, 0)
        .map(|dt| dt.format("%H:%M").to_string())
        .unwrap_or_else(|| "unknown".to_string())
}

/// Truncate a summary string to `max_len` characters, appending "..." if truncated.
pub(crate) fn truncate_summary(text: &str, max_len: usize) -> String {
    if text.chars().count() <= max_len {
        return text.to_string();
    }
    let mut end = char_boundary_after_chars(text, max_len);
    if end > 3 {
        if let Some(space_pos) = text[..end].rfind(' ') {
            if space_pos > end / 2 {
                end = space_pos;
            }
        }
    }
    format!("{}...", &text[..end])
}

fn char_boundary_after_chars(text: &str, max_chars: usize) -> usize {
    text.char_indices()
        .nth(max_chars)
        .map(|(idx, _)| idx)
        .unwrap_or(text.len())
}

#[cfg(test)]
mod tests {
    use super::truncate_summary;

    #[test]
    fn truncate_summary_handles_cjk_boundaries() {
        let text = "本目录是 Cozmio Agent 的记忆空间";
        let truncated = truncate_summary(text, 10);
        assert!(truncated.ends_with("..."));
    }
}
