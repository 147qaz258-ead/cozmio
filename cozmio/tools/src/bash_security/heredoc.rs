//! Heredoc extraction and restoration utilities.
//!
//! The shell-quote parser treats `<<` as two `<` redirects, breaking command
//! splitting. This module extracts heredocs before parsing and restores after.
//!
//! Supported: `<<WORD`, `<<'WORD'`, `<<"WORD"`, `<<-WORD`, `<<-'WORD'`.
//!
//! When extraction fails the command passes through unchanged.

use rand::Rng;
use regex::Regex;
use std::collections::HashMap;

const PREFIX: &str = "__HEREDOC_";
const SUFFIX: &str = "__";
const HEREDOC_RE: &str = r#"(?<!<)<<(?!<)(-)?[ \t]*(?:(['"])(\\?\w+)\2|\\?(\w+))"#;

#[derive(Debug, Clone)]
pub struct HeredocInfo {
    pub full_text: String,
    pub delimiter: String,
    pub operator_start_index: usize,
    pub operator_end_index: usize,
    pub content_start_index: usize,
    pub content_end_index: usize,
}

#[derive(Debug, Clone)]
pub struct HeredocExtractionResult {
    pub processed_command: String,
    pub heredocs: HashMap<String, HeredocInfo>,
}

fn generate_salt() -> String {
    let mut rng = rand::thread_rng();
    (0..8).map(|_| format!("{:02x}", rng.gen::<u8>())).collect()
}

/// Quick check: does the command contain heredoc syntax?
pub fn contains_heredoc(command: &str) -> bool {
    command.contains("<<")
        && Regex::new(HEREDOC_RE)
            .expect("heredoc regex")
            .is_match(command)
}

/// Incremental quote/comment scanner -- advances from `pos` to `target`.
fn advance_scan(
    cmd: &[u8],
    pos: &mut usize,
    in_sq: &mut bool,
    in_dq: &mut bool,
    in_comment: &mut bool,
    dq_esc: &mut bool,
    pending_bs: &mut usize,
    target: usize,
) {
    while *pos < target {
        let ch = cmd[*pos];
        if ch == b'\n' {
            *in_comment = false;
        }
        if *in_sq {
            if ch == b'\'' {
                *in_sq = false;
            }
            *pos += 1;
            continue;
        }
        if *in_dq {
            if *dq_esc {
                *dq_esc = false;
                *pos += 1;
                continue;
            }
            if ch == b'\\' {
                *dq_esc = true;
                *pos += 1;
                continue;
            }
            if ch == b'"' {
                *in_dq = false;
            }
            *pos += 1;
            continue;
        }
        if ch == b'\\' {
            *pending_bs += 1;
            *pos += 1;
            continue;
        }
        let escaped = *pending_bs % 2 == 1;
        *pending_bs = 0;
        if escaped {
            *pos += 1;
            continue;
        }
        match ch {
            b'\'' => *in_sq = true,
            b'"' => *in_dq = true,
            b'#' if !*in_comment => *in_comment = true,
            _ => {}
        }
        *pos += 1;
    }
}

/// Find the first unquoted newline starting from `from`, returning offset from `from`.
fn find_unquoted_newline(cmd: &[u8], from: usize) -> Option<usize> {
    let (mut in_sq, mut in_dq, mut k) = (false, false, from);
    while k < cmd.len() {
        let ch = cmd[k];
        if in_sq {
            if ch == b'\'' {
                in_sq = false;
            }
            k += 1;
            continue;
        }
        if in_dq {
            if ch == b'\\' {
                k += 2;
                continue;
            }
            if ch == b'"' {
                in_dq = false;
            }
            k += 1;
            continue;
        }
        if ch == b'\n' {
            return Some(k - from);
        }
        let mut bs = 0usize;
        let mut j = k;
        while j > from && cmd[j - 1] == b'\\' {
            bs += 1;
            j -= 1;
        }
        if bs % 2 == 1 {
            k += 1;
            continue;
        }
        if ch == b'\'' {
            in_sq = true;
        } else if ch == b'"' {
            in_dq = true;
        }
        k += 1;
    }
    None
}

/// Extract heredocs from a command, replacing them with random-salted placeholders.
///
/// When `quoted_only` is true, unquoted heredocs are skipped but their content
/// ranges are tracked so nested quoted heredocs inside them are rejected.
pub fn extract_heredocs(command: &str, quoted_only: bool) -> HeredocExtractionResult {
    let empty = || HeredocExtractionResult {
        processed_command: command.to_owned(),
        heredocs: HashMap::new(),
    };
    if !command.contains("<<") {
        return empty();
    }

    // Security: bail on ANSI-C / locale quoting.
    if Regex::new(r#"\$['"]"#).unwrap().is_match(command) {
        return empty();
    }

    // Security: bail on backticks before the first `<<`.
    let first_pos = command.find("<<").unwrap_or(0);
    if first_pos > 0 && command[..first_pos].contains('`') {
        return empty();
    }

    // Security: bail on unbalanced `((` before `<<` (arithmetic context).
    if first_pos > 0 {
        let before = &command[..first_pos];
        if before.matches("((").count() > before.matches("))").count() {
            return empty();
        }
    }

    let re = Regex::new(HEREDOC_RE).expect("heredoc regex");
    let cmd_bytes = command.as_bytes();
    let mut matches: Vec<HeredocInfo> = Vec::new();
    let mut skipped_ranges: Vec<(usize, usize)> = Vec::new();

    let (mut s_pos, mut s_sq, mut s_dq, mut s_comment, mut s_dq_esc, mut s_bs) =
        (0usize, false, false, false, false, 0usize);

    for cap in re.captures_iter(command) {
        let m = cap.get(0).expect("capture 0");
        let si = m.start();
        advance_scan(
            cmd_bytes,
            &mut s_pos,
            &mut s_sq,
            &mut s_dq,
            &mut s_comment,
            &mut s_dq_esc,
            &mut s_bs,
            si,
        );
        if s_sq || s_dq || s_comment {
            continue;
        }
        if s_bs % 2 == 1 {
            continue;
        }
        if skipped_ranges.iter().any(|(s, e)| si > *s && si < *e) {
            continue;
        }

        let full_match = m.as_str();
        let is_dash = cap.get(1).is_some();
        let delimiter = cap
            .get(3)
            .or_else(|| cap.get(4))
            .expect("delimiter group")
            .as_str()
            .to_owned();
        let op_end = si + full_match.len();

        // Verify closing quote was matched for quoted delimiters.
        if let Some(qc) = cap.get(2) {
            let q = qc.as_str().as_bytes()[0];
            if cmd_bytes.get(op_end - 1) != Some(&q) {
                continue;
            }
        }
        let is_quoted_or_escaped = cap.get(2).is_some() || full_match.contains('\\');

        // Next char must be a bash metacharacter or end-of-string.
        if let Some(&next) = cmd_bytes.get(op_end) {
            if !b" \t\n|&;()<>".contains(&next) {
                continue;
            }
        }

        let nl_offset = match find_unquoted_newline(cmd_bytes, op_end) {
            Some(v) => v,
            None => continue,
        };
        // Check for line continuation at end of same-line content.
        let same_line = &command[op_end..op_end + nl_offset];
        if same_line.bytes().rev().take_while(|&b| b == b'\\').count() % 2 == 1 {
            continue;
        }

        let content_start = op_end + nl_offset;
        let lines: Vec<&str> = command[content_start + 1..].split('\n').collect();

        // Find closing delimiter.
        let mut closing_idx: Option<usize> = None;
        let mut bail = false;
        for (i, line) in lines.iter().enumerate() {
            let check = if is_dash {
                line.trim_start_matches('\t')
            } else {
                line
            };
            if check == delimiter {
                closing_idx = Some(i);
                break;
            }
            if check.len() > delimiter.len() && check.starts_with(&delimiter as &str) {
                if b")}`|&;(<>".contains(&check.as_bytes()[delimiter.len()]) {
                    bail = true;
                    break;
                }
            }
        }

        // Track unquoted heredoc ranges for nesting checks in quoted_only mode.
        if quoted_only && !is_quoted_or_escaped {
            let skip_end = if bail || closing_idx.is_none() {
                command.len()
            } else {
                let ci = closing_idx.expect("checked");
                content_start + 1 + lines[..=ci].iter().map(|l| l.len() + 1).sum::<usize>() - 1
            };
            skipped_ranges.push((content_start, skip_end));
            continue;
        }
        if bail || closing_idx.is_none() {
            continue;
        }

        let ci = closing_idx.expect("checked");
        let content_end =
            content_start + 1 + lines[..=ci].iter().map(|l| l.len() + 1).sum::<usize>() - 1;

        // Bail if content range overlaps with any skipped heredoc range.
        if skipped_ranges
            .iter()
            .any(|(s, e)| content_start < *e && *s < content_end)
        {
            continue;
        }

        matches.push(HeredocInfo {
            full_text: format!(
                "{}{}",
                &command[si..op_end],
                &command[content_start..content_end]
            ),
            delimiter,
            operator_start_index: si,
            operator_end_index: op_end,
            content_start_index: content_start,
            content_end_index: content_end,
        });
    }
    if matches.is_empty() {
        return empty();
    }

    // Filter nested heredocs.
    let nested: Vec<bool> = matches
        .iter()
        .map(|c| {
            matches.iter().any(|o| {
                c.operator_start_index > o.content_start_index
                    && c.operator_start_index < o.content_end_index
            })
        })
        .collect();
    let top: Vec<HeredocInfo> = matches
        .into_iter()
        .enumerate()
        .filter(|(i, _)| !nested[*i])
        .map(|(_, m)| m)
        .collect();
    if top.is_empty() {
        return empty();
    }

    // Bail if multiple heredocs share the same content start position.
    let mut seen = std::collections::HashSet::new();
    for h in &top {
        if !seen.insert(h.content_start_index) {
            return empty();
        }
    }

    // Sort by content end descending so replacement goes end-to-start.
    let mut sorted = top;
    sorted.sort_by(|a, b| b.content_end_index.cmp(&a.content_end_index));

    let salt = generate_salt();
    let mut processed = command.to_owned();
    let mut heredocs = HashMap::new();

    for (rev_idx, info) in sorted.iter().enumerate() {
        let idx = sorted.len() - 1 - rev_idx;
        let placeholder = format!("{}{}_{}{}", PREFIX, idx, salt, SUFFIX);
        heredocs.insert(placeholder.clone(), info.clone());
        let mut r = String::with_capacity(processed.len());
        r.push_str(&processed[..info.operator_start_index]);
        r.push_str(&placeholder);
        r.push_str(&processed[info.operator_end_index..info.content_start_index]);
        r.push_str(&processed[info.content_end_index..]);
        processed = r;
    }
    HeredocExtractionResult {
        processed_command: processed,
        heredocs,
    }
}

/// Restore heredoc placeholders in an array of strings.
pub fn restore_heredocs(parts: &[String], heredocs: &HashMap<String, HeredocInfo>) -> Vec<String> {
    if heredocs.is_empty() {
        return parts.to_vec();
    }
    parts
        .iter()
        .map(|p| {
            let mut r = p.to_owned();
            for (ph, info) in heredocs {
                r = r.replace(ph, &info.full_text);
            }
            r
        })
        .collect()
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn no_heredoc_returns_original() {
        let r = extract_heredocs("echo hello", false);
        assert_eq!(r.processed_command, "echo hello");
        assert!(r.heredocs.is_empty());
    }

    #[test]
    fn contains_heredoc_positive() {
        assert!(contains_heredoc("cat <<EOF\nhello\nEOF"));
    }
    #[test]
    fn contains_heredoc_negative() {
        assert!(!contains_heredoc("echo hello"));
    }

    #[test]
    fn basic_heredoc_extraction() {
        let r = extract_heredocs("cat <<EOF\nhello world\nEOF", false);
        assert!(!r.heredocs.is_empty());
        assert!(r.processed_command.contains(PREFIX));
        assert!(!r.processed_command.contains("hello world"));
    }

    #[test]
    fn restore_roundtrip() {
        let cmd = "cat <<EOF\nhello world\nEOF";
        let r = extract_heredocs(cmd, false);
        let restored = restore_heredocs(&vec![r.processed_command.clone()], &r.heredocs);
        assert_eq!(restored[0], cmd);
    }

    #[test]
    fn quoted_delimiter() {
        assert!(!extract_heredocs("cat <<'EOF'\nno $exp\nEOF", false)
            .heredocs
            .is_empty());
    }

    #[test]
    fn bails_on_ansi_c() {
        let cmd = "echo $'hello' <<EOF\ncontent\nEOF";
        let r = extract_heredocs(cmd, false);
        assert!(r.heredocs.is_empty());
        assert_eq!(r.processed_command, cmd);
    }

    #[test]
    fn bails_on_backticks() {
        assert!(extract_heredocs("`echo hi` <<EOF\ncontent\nEOF", false)
            .heredocs
            .is_empty());
    }

    #[test]
    fn bails_on_arithmetic() {
        assert!(extract_heredocs("(( x = 1 << 2 ))", false)
            .heredocs
            .is_empty());
    }

    #[test]
    fn quoted_only_skips_unquoted() {
        let cmd = "cat <<EOF\n$expand\nEOF";
        let r = extract_heredocs(cmd, true);
        assert!(r.heredocs.is_empty());
        assert_eq!(r.processed_command, cmd);
    }

    #[test]
    fn quoted_only_extracts_quoted() {
        assert!(!extract_heredocs("cat <<'EOF'\nsafe\nEOF", true)
            .heredocs
            .is_empty());
    }

    #[test]
    fn dash_heredoc_tabs() {
        assert!(!extract_heredocs("cat <<-EOF\n\thello\nEOF", false)
            .heredocs
            .is_empty());
    }

    #[test]
    fn in_single_quote_skipped() {
        assert!(extract_heredocs("echo '<<EOF'\nhello\nEOF", false)
            .heredocs
            .is_empty());
    }

    #[test]
    fn in_comment_skipped() {
        assert!(extract_heredocs("# <<EOF\nhello\nEOF", false)
            .heredocs
            .is_empty());
    }

    #[test]
    fn same_line_content_preserved() {
        let r = extract_heredocs("cat <<EOF && echo done\nhello\nEOF", false);
        assert!(!r.heredocs.is_empty());
        assert!(r.processed_command.contains("&& echo done"));
    }

    #[test]
    fn line_continuation_bails() {
        assert!(
            extract_heredocs("cat <<EOF && \\\necho extra\nhello\nEOF", false)
                .heredocs
                .is_empty()
        );
    }

    #[test]
    fn escaped_heredoc_skipped() {
        assert!(extract_heredocs("cat \\<<EOF\nhello\nEOF", false)
            .heredocs
            .is_empty());
    }
}
