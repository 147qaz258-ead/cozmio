#[cfg(test)]
use std::path::Path;
#[cfg(test)]
pub(crate) fn read_head(path: &Path, max_lines: usize) -> Option<String> {
    let content = std::fs::read_to_string(path).ok()?;
    if max_lines == usize::MAX {
        return Some(content);
    }
    let lines: Vec<&str> = content.lines().take(max_lines).collect();
    Some(lines.join("\n"))
}

/// Rough token estimate: 1 token per 4 characters (conservative for
/// mixed CJK/Latin text). This is a mechanical approximation, not
/// a precise tokenizer.
pub(crate) fn estimate_tokens(text: &str) -> usize {
    // CJK characters are roughly 1 token each; Latin is ~4 chars/token.
    // Use a weighted heuristic: count CJK chars separately.
    let mut cjk_count: usize = 0;
    let mut other_len: usize = 0;
    for ch in text.chars() {
        if is_cjk(ch) {
            cjk_count += 1;
        } else {
            other_len += ch.len_utf8();
        }
    }
    let latin_tokens = other_len / 4;
    cjk_count + latin_tokens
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
