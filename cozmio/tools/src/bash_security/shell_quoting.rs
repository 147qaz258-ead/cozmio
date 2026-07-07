//! Higher-level shell command quoting for the security pipeline.
//!
//! Handles heredoc detection, multiline strings, stdin redirect logic,
//! and Windows `>nul` rewrite.

use once_cell::sync::Lazy;
use regex::Regex;

use super::shell_quote::shell_quote_single;

// ---------------------------------------------------------------------------
// Pre-compiled regexes (compiled once, never panic)
// ---------------------------------------------------------------------------

fn safe_regex(pattern: &str) -> Option<Regex> {
    Regex::new(pattern).ok()
}

static BIT_SHIFT_RE: Lazy<Option<Regex>> = Lazy::new(|| safe_regex(r"\d\s*<<\s*\d"));
static BRACKET_SHIFT_RE: Lazy<Option<Regex>> =
    Lazy::new(|| safe_regex(r"\[\[\s*\d+\s*<<\s*\d+\s*\]\]"));
static ARITH_SHIFT_RE: Lazy<Option<Regex>> = Lazy::new(|| safe_regex(r"\$\(\(.*<<.*\)\)"));
static HEREDOC_RE: Lazy<Option<Regex>> =
    Lazy::new(|| safe_regex(r#"<<-?\s*(?:(['"]?)(\w+)\1|\\(\w+))"#));
static SQ_MULTILINE_RE: Lazy<Option<Regex>> =
    Lazy::new(|| safe_regex(r"'(?:[^'\\]|\\.)*\n(?:[^'\\]|\\.)*'"));
static DQ_MULTILINE_RE: Lazy<Option<Regex>> =
    Lazy::new(|| safe_regex(r#""(?:[^"\\]|\\.)*\n(?:[^"\\]|\\.)*""#));
static STDIN_REDIRECT_RE: Lazy<Option<Regex>> =
    Lazy::new(|| safe_regex(r"(?:^|[\s;&|])<(?![<(])\s*\S+"));
static NUL_REDIRECT_RE: Lazy<Option<Regex>> =
    Lazy::new(|| safe_regex(r"(\d?&?>+\s*)[Nn][Uu][Ll](?=\s|$|[|&;)\n])"));

/// Quick check for heredoc syntax (`<<EOF`, `<<'EOF'`, `<<"EOF"`,
/// `<<-EOF`, `<<\EOF`, etc.).
///
/// Excludes bit-shift operators like `1 << 3` or `$(( 1 << 3 ))`.
pub fn contains_heredoc(command: &str) -> bool {
    // Exclude arithmetic bit-shift patterns first
    if let Some(re) = BIT_SHIFT_RE.as_ref() {
        if re.is_match(command) {
            return false;
        }
    }
    if let Some(re) = BRACKET_SHIFT_RE.as_ref() {
        if re.is_match(command) {
            return false;
        }
    }
    if let Some(re) = ARITH_SHIFT_RE.as_ref() {
        if re.is_match(command) {
            return false;
        }
    }

    // Heredoc patterns: << followed by optional -, then optional quotes or
    // backslash, then a word.
    if let Some(re) = HEREDOC_RE.as_ref() {
        return re.is_match(command);
    }

    // Regex compilation failed — fail-closed: assume heredoc present
    // to prevent accidental bypass.
    true
}

/// Check for multiline strings (strings containing actual newlines).
pub fn contains_multiline_string(command: &str) -> bool {
    let sq_match = SQ_MULTILINE_RE
        .as_ref()
        .map(|re| re.is_match(command))
        .unwrap_or(false);
    let dq_match = DQ_MULTILINE_RE
        .as_ref()
        .map(|re| re.is_match(command))
        .unwrap_or(false);
    sq_match || dq_match
}

/// Quote a shell command for `eval`, preserving heredocs and multiline
/// strings correctly.
///
/// When the command contains a heredoc or multiline string, we use
/// single-quoting (escaping only embedded single quotes) to avoid
/// aggressive escaping that would break heredoc syntax.
pub fn quote_shell_command(command: &str, add_stdin_redirect: bool) -> String {
    if contains_heredoc(command) || contains_multiline_string(command) {
        // For heredocs and multiline strings, single-quote the whole command
        // and escape only embedded single quotes.
        let escaped = command.replace('\'', "'\"'\"'");
        let quoted = format!("'{escaped}'");

        // Don't add stdin redirect for heredocs — they provide their own input
        if contains_heredoc(command) {
            return quoted;
        }

        // For multiline strings without heredocs, add stdin redirect if needed
        if add_stdin_redirect {
            return format!("{quoted} < /dev/null");
        }
        return quoted;
    }

    // For regular commands, single-quote the whole command
    let quoted = shell_quote_single(command);
    if add_stdin_redirect {
        format!("{quoted} < /dev/null")
    } else {
        quoted
    }
}

/// Check if a command already has a stdin redirect (`< file`).
///
/// Does NOT match `<<EOF` (heredoc), `<<` (bit shift), or `<(process
/// substitution)`.
pub fn has_stdin_redirect(command: &str) -> bool {
    STDIN_REDIRECT_RE
        .as_ref()
        .map(|re| re.is_match(command))
        .unwrap_or(false)
}

/// Whether stdin redirect should be added to a command.
///
/// Returns false for heredocs (they provide their own input) and for
/// commands that already have a stdin redirect.
pub fn should_add_stdin_redirect(command: &str) -> bool {
    if contains_heredoc(command) {
        return false;
    }
    if has_stdin_redirect(command) {
        return false;
    }
    true
}

/// Rewrite Windows CMD-style `>nul` redirects to POSIX `/dev/null`.
///
/// The model occasionally hallucinates Windows CMD syntax (e.g. `ls
/// 2>nul`) even though our bash shell is always POSIX. When Git Bash
/// sees `2>nul`, it creates a literal file named `nul` — a Windows
/// reserved device name that is extremely hard to delete.
///
/// Matches: `>nul`, `> NUL`, `2>nul`, `&>nul`, `>>nul` (case-insensitive)
/// Does NOT match: `>null`, `>nullable`, `>nul.txt`
pub fn rewrite_windows_null_redirect(command: &str) -> String {
    match NUL_REDIRECT_RE.as_ref() {
        Some(re) => re.replace_all(command, "$1/dev/null").to_string(),
        None => command.to_string(),
    }
}

// ---------------------------------------------------------------------------
// Tests
// ---------------------------------------------------------------------------

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn heredoc_basic() {
        assert!(contains_heredoc("cat <<EOF"));
    }

    #[test]
    fn heredoc_with_dash() {
        assert!(contains_heredoc("cat <<-EOF"));
    }

    #[test]
    fn heredoc_quoted() {
        assert!(contains_heredoc("cat <<'EOF'"));
        assert!(contains_heredoc("cat <<\"EOF\""));
    }

    #[test]
    fn heredoc_backslash() {
        assert!(contains_heredoc("cat <<\\EOF"));
    }

    #[test]
    fn bit_shift_not_heredoc() {
        assert!(!contains_heredoc("echo $(( 1 << 3 ))"));
    }

    #[test]
    fn multiline_single_quote() {
        assert!(contains_multiline_string("echo 'hello\nworld'"));
    }

    #[test]
    fn multiline_double_quote() {
        assert!(contains_multiline_string("echo \"hello\nworld\""));
    }

    #[test]
    fn no_multiline() {
        assert!(!contains_multiline_string("echo hello"));
    }

    #[test]
    fn quote_simple_command() {
        let result = quote_shell_command("echo hello", false);
        assert_eq!(result, "'echo hello'");
    }

    #[test]
    fn quote_with_stdin_redirect() {
        let result = quote_shell_command("echo hello", true);
        assert!(result.contains("< /dev/null"));
    }

    #[test]
    fn quote_heredoc_no_stdin_redirect() {
        let result = quote_shell_command("cat <<EOF\nhello\nEOF", true);
        assert!(!result.contains("< /dev/null"));
    }

    #[test]
    fn has_stdin_redirect_yes() {
        assert!(has_stdin_redirect("cat < input.txt"));
        assert!(has_stdin_redirect("cat </dev/null"));
    }

    #[test]
    fn has_stdin_redirect_no_heredoc() {
        assert!(!has_stdin_redirect("cat <<EOF"));
    }

    #[test]
    fn has_stdin_redirect_no_process_sub() {
        assert!(!has_stdin_redirect("cat <(echo hi)"));
    }

    #[test]
    fn should_add_redirect_simple() {
        assert!(should_add_stdin_redirect("echo hello"));
    }

    #[test]
    fn should_not_add_redirect_heredoc() {
        assert!(!should_add_stdin_redirect("cat <<EOF"));
    }

    #[test]
    fn should_not_add_redirect_existing() {
        assert!(!should_add_stdin_redirect("cat < input.txt"));
    }

    #[test]
    fn rewrite_nul_basic() {
        assert_eq!(rewrite_windows_null_redirect("ls 2>nul"), "ls 2>/dev/null");
    }

    #[test]
    fn rewrite_nul_case_insensitive() {
        assert_eq!(rewrite_windows_null_redirect("ls 2>NUL"), "ls 2>/dev/null");
    }

    #[test]
    fn rewrite_nul_append() {
        assert_eq!(
            rewrite_windows_null_redirect("cmd >>nul"),
            "cmd >>/dev/null"
        );
    }

    #[test]
    fn rewrite_nul_both() {
        assert_eq!(
            rewrite_windows_null_redirect("cmd &>nul"),
            "cmd &>/dev/null"
        );
    }

    #[test]
    fn no_rewrite_null() {
        assert_eq!(rewrite_windows_null_redirect("echo null"), "echo null");
    }

    #[test]
    fn no_rewrite_nul_file() {
        assert_eq!(rewrite_windows_null_redirect("cat nul.txt"), "cat nul.txt");
    }
}
