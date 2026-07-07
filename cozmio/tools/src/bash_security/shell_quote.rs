//! Shell quoting utilities — hand-rolled Rust replacement for the
//! `shell-quote` npm package.
//!
//! Provides single/double quoting, argument-array quoting, a simplified
//! shell tokenizer, and security checks for malformed tokens and the
//! shell-quote backslash-in-single-quotes bug.

// ---------------------------------------------------------------------------
// Types
// ---------------------------------------------------------------------------

/// A single token produced by the simplified shell parser.
#[derive(Debug, Clone, PartialEq, Eq)]
pub enum ParseEntry {
    String(String),
    Operator { op: String },
    Glob { pattern: String },
    Comment { text: String },
}

/// Result of parsing a shell command string.
#[derive(Debug, Clone)]
pub enum ShellParseResult {
    Success(Vec<ParseEntry>),
    Failure(String),
}

// ---------------------------------------------------------------------------
// Quoting
// ---------------------------------------------------------------------------

/// Single-quote a string, escaping embedded `'` via `'"'"'`.
pub fn shell_quote_single(s: &str) -> String {
    let mut out = String::with_capacity(s.len() + 2);
    out.push('\'');
    for ch in s.chars() {
        if ch == '\'' {
            out.push_str("'\"'\"'");
        } else {
            out.push(ch);
        }
    }
    out.push('\'');
    out
}

/// Double-quote a string, escaping `$`, `` ` ``, `\`, `"`.
pub fn shell_quote_double(s: &str) -> String {
    let mut out = String::with_capacity(s.len() + 4);
    out.push('"');
    for ch in s.chars() {
        if matches!(ch, '$' | '`' | '\\' | '"') {
            out.push('\\');
        }
        out.push(ch);
    }
    out.push('"');
    out
}

/// Quote an array of arguments for shell, joining with spaces.
pub fn shell_quote(args: &[&str]) -> String {
    args.iter()
        .map(|s| shell_quote_single(s))
        .collect::<Vec<_>>()
        .join(" ")
}

// ---------------------------------------------------------------------------
// Tokenizer
// ---------------------------------------------------------------------------

const TWO_CHAR_OPS: &[&str] = &["&&", "||", ";;", ">>", "<<", ">&", "<&", "<<<"];
const ONE_CHAR_OPS: &[&str] = &["|", ";", ">", "<"];

/// Tokenize a shell command into [`ParseEntry`] tokens.
pub fn try_parse_shell_command(cmd: &str) -> ShellParseResult {
    let chars: Vec<char> = cmd.chars().collect();
    let len = chars.len();
    let mut p = 0usize; // cursor
    let mut tokens: Vec<ParseEntry> = Vec::new();

    while p < len {
        if chars[p].is_whitespace() {
            p += 1;
            continue;
        }

        // Comment
        if chars[p] == '#' {
            let s = p;
            while p < len && chars[p] != '\n' {
                p += 1;
            }
            tokens.push(ParseEntry::Comment {
                text: chars[s..p].iter().collect(),
            });
            continue;
        }
        // Two-char operator
        if p + 1 < len {
            let two: String = chars[p..p + 2].iter().collect();
            if TWO_CHAR_OPS.contains(&two.as_str()) {
                tokens.push(ParseEntry::Operator { op: two });
                p += 2;
                continue;
            }
        }
        // One-char operator
        if ONE_CHAR_OPS.contains(&chars[p].to_string().as_str()) {
            tokens.push(ParseEntry::Operator {
                op: chars[p].to_string(),
            });
            p += 1;
            continue;
        }
        // Single-quoted string
        if chars[p] == '\'' {
            p += 1;
            let mut buf = String::new();
            while p < len && chars[p] != '\'' {
                buf.push(chars[p]);
                p += 1;
            }
            if p >= len {
                return ShellParseResult::Failure("unterminated single quote".into());
            }
            p += 1;
            tokens.push(ParseEntry::String(buf));
            continue;
        }
        // Double-quoted string
        if chars[p] == '"' {
            p += 1;
            let mut buf = String::new();
            while p < len && chars[p] != '"' {
                if chars[p] == '\\' && p + 1 < len && matches!(chars[p + 1], '$' | '`' | '"' | '\\')
                {
                    buf.push(chars[p + 1]);
                    p += 2;
                    continue;
                }
                if chars[p] == '\\' && p + 1 < len {
                    buf.push('\\');
                    p += 1;
                    continue;
                }
                buf.push(chars[p]);
                p += 1;
            }
            if p >= len {
                return ShellParseResult::Failure("unterminated double quote".into());
            }
            p += 1;
            tokens.push(ParseEntry::String(buf));
            continue;
        }
        // Unquoted word
        let start = p;
        let mut has_glob = false;
        while p < len && !chars[p].is_whitespace() {
            let c = chars[p];
            if ONE_CHAR_OPS.contains(&c.to_string().as_str()) {
                break;
            }
            if p + 1 < len
                && TWO_CHAR_OPS.contains(&chars[p..p + 2].iter().collect::<String>().as_str())
            {
                break;
            }
            if c == '#' || c == '\'' || c == '"' {
                break;
            }
            if c == '\\' && p + 1 < len {
                p += 1;
            }
            // skip backslash, next char is literal
            else if c == '*' || c == '?' {
                has_glob = true;
            }
            p += 1;
        }
        if p == start {
            p += 1;
            continue;
        } // safety: avoid infinite loop
        let word: String = chars[start..p].iter().collect();
        let resolved = resolve_escapes(&word);
        tokens.push(if has_glob {
            ParseEntry::Glob { pattern: resolved }
        } else {
            ParseEntry::String(resolved)
        });
    }
    ShellParseResult::Success(tokens)
}

/// Resolve backslash escapes in an unquoted word.
fn resolve_escapes(s: &str) -> String {
    let chars: Vec<char> = s.chars().collect();
    let mut out = String::with_capacity(chars.len());
    let mut i = 0;
    while i < chars.len() {
        if chars[i] == '\\' && i + 1 < chars.len() {
            out.push(chars[i + 1]);
            i += 2;
        } else {
            out.push(chars[i]);
            i += 1;
        }
    }
    out
}

// ---------------------------------------------------------------------------
// Security checks
// ---------------------------------------------------------------------------

/// Check for unbalanced braces/parens/brackets/quotes in parsed tokens.
/// Also checks the original command for unterminated quotes.
pub fn has_malformed_tokens(command: &str, tokens: &[ParseEntry]) -> bool {
    if unterminated_quotes(command) {
        return true;
    }
    for entry in tokens {
        if let ParseEntry::String(s) = entry {
            if cnt(s, '{') != cnt(s, '}')
                || cnt(s, '(') != cnt(s, ')')
                || cnt(s, '[') != cnt(s, ']')
                || cnt_unesc(s, '"') % 2 != 0
                || cnt_unesc(s, '\'') % 2 != 0
            {
                return true;
            }
        }
    }
    false
}

/// Detect the shell-quote backslash-in-single-quotes bug.
///
/// In bash, single quotes preserve ALL characters literally. The
/// `shell-quote` npm package incorrectly treats `\` as escape inside
/// single quotes, causing `'\'` to NOT close the string.
pub fn has_shell_quote_single_quote_bug(command: &str) -> bool {
    let chars: Vec<char> = command.chars().collect();
    let len = chars.len();
    let mut in_sq = false;
    let mut in_dq = false;
    let mut i = 0;
    while i < len {
        let ch = chars[i];
        if ch == '\\' && !in_sq && i + 1 < len {
            i += 2;
            continue;
        }
        if ch == '"' && !in_sq {
            in_dq = !in_dq;
            i += 1;
            continue;
        }
        if ch == '\'' && !in_dq {
            in_sq = !in_sq;
            if !in_sq {
                let bs = trailing_bs(&chars, i);
                if bs > 0 && bs % 2 == 1 {
                    return true;
                }
                if bs > 0 && bs % 2 == 0 && chars[i + 1..].iter().any(|&c| c == '\'') {
                    return true;
                }
            }
            i += 1;
            continue;
        }
        i += 1;
    }
    false
}

// ---------------------------------------------------------------------------
// Helpers
// ---------------------------------------------------------------------------

fn unterminated_quotes(cmd: &str) -> bool {
    let chars: Vec<char> = cmd.chars().collect();
    let (mut dq, mut sq) = (0u32, 0u32);
    let (mut in_d, mut in_s) = (false, false);
    let mut i = 0;
    while i < chars.len() {
        let c = chars[i];
        if c == '\\' && !in_s && i + 1 < chars.len() {
            i += 2;
            continue;
        }
        if c == '"' && !in_s {
            dq += 1;
            in_d = !in_d;
        } else if c == '\'' && !in_d {
            sq += 1;
            in_s = !in_s;
        }
        i += 1;
    }
    dq % 2 != 0 || sq % 2 != 0
}

fn trailing_bs(chars: &[char], pos: usize) -> u32 {
    let mut c = 0u32;
    let mut j = pos as i64 - 1;
    while j >= 0 && chars[j as usize] == '\\' {
        c += 1;
        j -= 1;
    }
    c
}

fn cnt(s: &str, n: char) -> u32 {
    s.chars().filter(|&c| c == n).count() as u32
}

fn cnt_unesc(s: &str, n: char) -> u32 {
    let ch: Vec<char> = s.chars().collect();
    let (mut c, mut i) = (0u32, 0usize);
    while i < ch.len() {
        if ch[i] == '\\' && i + 1 < ch.len() {
            i += 2;
            continue;
        }
        if ch[i] == n {
            c += 1;
        }
        i += 1;
    }
    c
}

// ---------------------------------------------------------------------------
// Tests
// ---------------------------------------------------------------------------

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn sq_simple() {
        assert_eq!(shell_quote_single("hello"), "'hello'");
    }
    #[test]
    fn sq_embedded() {
        assert_eq!(shell_quote_single("it's"), "'it'\"'\"'s'");
    }
    #[test]
    fn dq_simple() {
        assert_eq!(shell_quote_double("hello"), "\"hello\"");
    }
    #[test]
    fn dq_escapes() {
        assert_eq!(shell_quote_double("$HOME"), "\"\\$HOME\"");
        assert_eq!(shell_quote_double("a\"b"), "\"a\\\"b\"");
    }
    #[test]
    fn quote_arr() {
        assert_eq!(
            shell_quote(&["echo", "hello world"]),
            "'echo' 'hello world'"
        );
    }

    fn ok(cmd: &str) -> Vec<ParseEntry> {
        match try_parse_shell_command(cmd) {
            ShellParseResult::Success(t) => t,
            ShellParseResult::Failure(e) => panic!("{e}"),
        }
    }
    #[test]
    fn parse_simple() {
        let t = ok("echo hello");
        assert_eq!(t[0], ParseEntry::String("echo".into()));
    }
    #[test]
    fn parse_sq() {
        assert_eq!(
            ok("echo 'hello world'")[1],
            ParseEntry::String("hello world".into())
        );
    }
    #[test]
    fn parse_dq_esc() {
        assert_eq!(
            ok("echo \"hello \\$world\"")[1],
            ParseEntry::String("hello $world".into())
        );
    }
    #[test]
    fn parse_ops() {
        let t = ok("a && b || c ; d");
        assert_eq!(t[1], ParseEntry::Operator { op: "&&".into() });
        assert_eq!(t[3], ParseEntry::Operator { op: "||".into() });
    }
    #[test]
    fn parse_redir() {
        let t = ok("cat < in > out 2>> e");
        assert!(t
            .iter()
            .any(|x| matches!(x, ParseEntry::Operator{op} if op=="<")));
        assert!(t
            .iter()
            .any(|x| matches!(x, ParseEntry::Operator{op} if op==">>")));
    }
    #[test]
    fn parse_glob() {
        assert_eq!(
            ok("ls *.txt")[1],
            ParseEntry::Glob {
                pattern: "*.txt".into()
            }
        );
    }
    #[test]
    fn parse_comment() {
        assert!(
            matches!(&ok("echo hi # c")[2], ParseEntry::Comment{text} if text.starts_with('#'))
        );
    }
    #[test]
    fn parse_unterm_sq() {
        assert!(matches!(
            try_parse_shell_command("echo 'h"),
            ShellParseResult::Failure(_)
        ));
    }
    #[test]
    fn parse_unterm_dq() {
        assert!(matches!(
            try_parse_shell_command("echo \"h"),
            ShellParseResult::Failure(_)
        ));
    }
    #[test]
    fn malformed_brace() {
        assert!(has_malformed_tokens("echo {hi", &[]));
    }
    #[test]
    fn malformed_ok() {
        assert!(!has_malformed_tokens("echo {hi}", &ok("echo {hi}")));
    }
    #[test]
    fn malformed_raw() {
        assert!(has_malformed_tokens("echo \"hi;evil", &[]));
    }
    #[test]
    fn bug_odd_bs() {
        assert!(has_shell_quote_single_quote_bug("echo '\\'"));
    }
    #[test]
    fn bug_even_bs() {
        assert!(has_shell_quote_single_quote_bug("echo '\\\\' 'next'"));
    }
    #[test]
    fn bug_clean() {
        assert!(!has_shell_quote_single_quote_bug("echo 'hello'"));
    }
    #[test]
    fn bs_unquoted() {
        assert_eq!(
            ok("echo hello\\ world")[1],
            ParseEntry::String("hello world".into())
        );
    }
    #[test]
    fn heredoc_op() {
        assert!(ok("cat <<< hi")
            .iter()
            .any(|x| matches!(x, ParseEntry::Operator{op} if op=="<<<")));
    }
}
