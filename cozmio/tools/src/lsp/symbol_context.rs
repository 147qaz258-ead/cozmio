//! Extract the symbol/word at a specific position in a file.
//!
//! Used to show context in tool use messages. Reads only the first 64 KB
//! of the file; if the target line is past that window, returns `None`.

use std::fs;
use std::path::Path;

const MAX_READ_BYTES: usize = 64 * 1024;
const MAX_SYMBOL_LEN: usize = 30;

/// Extract the symbol at the given 0-based line and character position.
///
/// Returns `None` if the file cannot be read, the line is out of range,
/// or no symbol pattern matches at the given character.
pub fn get_symbol_at_position(file_path: &str, line: usize, character: usize) -> Option<String> {
    let path = Path::new(file_path);
    let bytes = fs::read(path).ok()?;
    let len = bytes.len().min(MAX_READ_BYTES);
    let content = String::from_utf8_lossy(&bytes[..len]);
    let lines: Vec<&str> = content.split('\n').collect();

    if line >= lines.len() {
        return None;
    }
    // If we filled the full buffer the file continues past our window,
    // so the last split element may be truncated mid-line.
    if len == MAX_READ_BYTES && line == lines.len() - 1 {
        return None;
    }

    let line_content = lines[line];
    if character >= line_content.len() {
        return None;
    }

    // Pattern matches identifiers, Rust lifetimes, Rust macros, and operators.
    for m in symbol_matches(line_content) {
        if character >= m.start && character < m.end {
            let symbol = &line_content[m.start..m.end];
            let truncated = if symbol.len() > MAX_SYMBOL_LEN {
                &symbol[..MAX_SYMBOL_LEN]
            } else {
                symbol
            };
            return Some(truncated.to_string());
        }
    }
    None
}

struct SymbolMatch {
    start: usize,
    end: usize,
}

/// Find all symbol-like patterns in a line of code.
fn symbol_matches(line: &str) -> Vec<SymbolMatch> {
    let mut results = Vec::new();
    let chars: Vec<char> = line.chars().collect();
    let byte_to_char_idx: Vec<usize> = line
        .char_indices()
        .map(|(bi, _)| bi)
        .chain(std::iter::once(line.len()))
        .collect();

    let mut i = 0;
    while i < chars.len() {
        let c = chars[i];

        // Identifier: alphanumeric + underscore + dollar
        if c.is_alphanumeric() || c == '_' || c == '$' {
            let start = i;
            while i < chars.len()
                && (chars[i].is_alphanumeric() || chars[i] == '_' || chars[i] == '$')
            {
                i += 1;
            }
            results.push(SymbolMatch {
                start: byte_to_char_idx[start],
                end: byte_to_char_idx[i],
            });
            continue;
        }

        // Rust lifetime: 'a, 'static
        if c == '\'' && i + 1 < chars.len() && (chars[i + 1].is_alphabetic() || chars[i + 1] == '_')
        {
            let start = i;
            i += 1; // skip the quote
            while i < chars.len() && (chars[i].is_alphanumeric() || chars[i] == '_') {
                i += 1;
            }
            results.push(SymbolMatch {
                start: byte_to_char_idx[start],
                end: byte_to_char_idx[i],
            });
            continue;
        }

        // Rust macro: name! (the '!' after an identifier is handled separately
        // — we just match '!' as a standalone operator)
        // Operators: +, -, *, /, %, &, |, ^, ~, <, >, =
        if matches!(
            c,
            '+' | '-' | '*' | '/' | '%' | '&' | '|' | '^' | '~' | '<' | '>' | '=' | '!'
        ) {
            let start = i;
            while i < chars.len()
                && matches!(
                    chars[i],
                    '+' | '-' | '*' | '/' | '%' | '&' | '|' | '^' | '~' | '<' | '>' | '=' | '!'
                )
            {
                i += 1;
            }
            results.push(SymbolMatch {
                start: byte_to_char_idx[start],
                end: byte_to_char_idx[i],
            });
            continue;
        }

        i += 1;
    }
    results
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn extracts_simple_identifier() {
        let sym = get_symbol_at_position("fn hello() {}", 0, 3);
        assert_eq!(sym.as_deref(), Some("hello"));
    }

    #[test]
    fn returns_none_for_out_of_range_line() {
        let sym = get_symbol_at_position("fn hello() {}", 5, 0);
        assert!(sym.is_none());
    }

    #[test]
    fn returns_none_for_out_of_range_character() {
        let sym = get_symbol_at_position("fn hello() {}", 0, 100);
        assert!(sym.is_none());
    }

    #[test]
    fn symbol_matches_finds_identifiers() {
        let matches = symbol_matches("hello_world");
        assert_eq!(matches.len(), 1);
        assert_eq!(matches[0].start, 0);
        assert_eq!(matches[0].end, 11);
    }

    #[test]
    fn symbol_matches_finds_operators() {
        let matches = symbol_matches("a + b");
        assert!(matches.len() >= 3); // 'a', '+', 'b'
    }
}
