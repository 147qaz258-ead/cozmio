//! Post-argv semantic checks for the bash security module.
//!
//! Runs after `parse_for_security` returns `Simple` to catch commands that
//! tokenize fine but are dangerous by name or argument content. Translated
//! from the TypeScript `checkSemantics` in ast.ts.

use once_cell::sync::Lazy;
use regex::Regex;
use std::collections::{HashMap, HashSet};

use crate::bash_security::types::{SimpleCommand, CMDSUB_PLACEHOLDER, VAR_PLACEHOLDER};

pub use crate::bash_security::types::SemanticCheckResult;

const ZSH_DANGEROUS_BUILTINS: &[&str] = &[
    "zmodload", "emulate", "sysopen", "sysread", "syswrite", "sysseek", "zpty", "ztcp", "zsocket",
    "zf_rm", "zf_mv", "zf_ln", "zf_chmod", "zf_chown", "zf_mkdir", "zf_rmdir", "zf_chgrp",
];
const EVAL_LIKE_BUILTINS: &[&str] = &[
    "eval",
    "source",
    ".",
    "exec",
    "command",
    "builtin",
    "fc",
    "coproc",
    "noglob",
    "nocorrect",
    "trap",
    "enable",
    "mapfile",
    "readarray",
    "hash",
    "bind",
    "complete",
    "compgen",
    "alias",
    "let",
];
const SHELL_KEYWORDS: &[&str] = &[
    "if", "then", "elif", "else", "fi", "while", "until", "for", "in", "do", "done", "case",
    "esac", "function", "select",
];
const BARE_SUBSCRIPT_NAME_BUILTINS: &[&str] = &["read", "unset"];
const READ_DATA_FLAGS: &[&str] = &["-p", "-d", "-n", "-N", "-t", "-u", "-i"];
const TEST_ARITH_CMP_OPS: &[&str] = &["-eq", "-ne", "-lt", "-le", "-gt", "-ge"];

static STDBUF_SHORT_SEP_RE: Lazy<Regex> = Lazy::new(|| Regex::new(r"^-[ioe]$").unwrap());
static STDBUF_SHORT_FUSED_RE: Lazy<Regex> = Lazy::new(|| Regex::new(r"^-[ioe].").unwrap());
static STDBUF_LONG_RE: Lazy<Regex> = Lazy::new(|| Regex::new(r"^--(input|output|error)=").unwrap());
static NEWLINE_HASH_RE: Lazy<Regex> = Lazy::new(|| Regex::new(r"\n[ \t]*#").unwrap());
static PROC_ENVIRON_RE: Lazy<Regex> = Lazy::new(|| Regex::new(r"/proc/.*/environ").unwrap());
static TIMEOUT_LONG_FUSED_RE: Lazy<Regex> =
    Lazy::new(|| Regex::new(r"^--(?:kill-after|signal)=[A-Za-z0-9_.+-]+$").unwrap());
static TIMEOUT_SEP_VALUE_RE: Lazy<Regex> = Lazy::new(|| Regex::new(r"^[A-Za-z0-9_.+-]+$").unwrap());
static TIMEOUT_SHORT_FUSED_RE: Lazy<Regex> =
    Lazy::new(|| Regex::new(r"^-[ks][A-Za-z0-9_.+-]+$").unwrap());
static DURATION_RE: Lazy<Regex> = Lazy::new(|| Regex::new(r"^\d+(?:\.\d+)?[smhd]?$").unwrap());
static NICE_N_RE: Lazy<Regex> = Lazy::new(|| Regex::new(r"^-\d+$").unwrap());
static JQ_SYSTEM_RE: Lazy<Regex> = Lazy::new(|| Regex::new(r"\bsystem\s*\(").unwrap());
static JQ_DANGEROUS_FLAG_RE: Lazy<Regex> = Lazy::new(|| {
    Regex::new(r"^(?:-[fL](?:$|[^A-Za-z])|--(?:from-file|rawfile|slurpfile|library-path)(?:$|=))")
        .unwrap()
});
static EXPANSION_IN_ARG_RE: Lazy<Regex> = Lazy::new(|| Regex::new(r"[$(`]").unwrap());
static FC_ES_RE: Lazy<Regex> = Lazy::new(|| Regex::new(r"^-[^-]*[es]").unwrap());
static COMPGEN_CFW_RE: Lazy<Regex> = Lazy::new(|| Regex::new(r"^-[^-]*[CFW]").unwrap());

static SUBSCRIPT_EVAL_FLAGS: Lazy<HashMap<&'static str, HashSet<&'static str>>> = Lazy::new(|| {
    let mut m = HashMap::new();
    m.insert("test", HashSet::from(["-v", "-R"]));
    m.insert("[", HashSet::from(["-v", "-R"]));
    m.insert("[[", HashSet::from(["-v", "-R", "-a", "-p"]));
    m.insert("printf", HashSet::from(["-v"]));
    m.insert("read", HashSet::from(["-a", "-v"]));
    m.insert("unset", HashSet::from(["-v", "-n", "-f"]));
    m.insert("wait", HashSet::from(["-p"]));
    m
});

static READ_DATA_SET: Lazy<HashSet<&'static str>> =
    Lazy::new(|| READ_DATA_FLAGS.iter().copied().collect());

macro_rules! not_ok {
    ($($arg:tt)*) => { return SemanticCheckResult::NotOk { reason: format!($($arg)*) } };
}

// ---------------------------------------------------------------------------
// Wrapper stripping — peel safe wrappers to reach the real command.
// ---------------------------------------------------------------------------

fn strip_wrappers<'a>(argv: &'a [String]) -> Result<&'a [String], SemanticCheckResult> {
    let mut a = argv;
    loop {
        let first = match a.first() {
            Some(f) => f.as_str(),
            None => break,
        };
        match first {
            "time" | "nohup" => a = &a[1..],
            "timeout" => a = strip_timeout(a)?,
            "nice" => a = strip_nice(a)?,
            "env" => a = strip_env(a)?,
            "stdbuf" => a = strip_stdbuf(a)?,
            _ => break,
        }
    }
    Ok(a)
}

fn strip_timeout<'a>(a: &'a [String]) -> Result<&'a [String], SemanticCheckResult> {
    let mut i = 1;
    while i < a.len() {
        let arg = &a[i];
        if arg == "--foreground" || arg == "--preserve-status" || arg == "--verbose" {
            i += 1;
        } else if TIMEOUT_LONG_FUSED_RE.is_match(arg) {
            i += 1;
        } else if (arg == "--kill-after" || arg == "--signal")
            && a.get(i + 1)
                .map_or(false, |v| TIMEOUT_SEP_VALUE_RE.is_match(v))
        {
            i += 2;
        } else if arg.starts_with("--") {
            return Err(SemanticCheckResult::NotOk {
                reason: format!("timeout with {arg} flag cannot be statically analyzed"),
            });
        } else if arg == "-v" {
            i += 1;
        } else if (arg == "-k" || arg == "-s")
            && a.get(i + 1)
                .map_or(false, |v| TIMEOUT_SEP_VALUE_RE.is_match(v))
        {
            i += 2;
        } else if TIMEOUT_SHORT_FUSED_RE.is_match(arg) {
            i += 1;
        } else if arg.starts_with('-') {
            return Err(SemanticCheckResult::NotOk {
                reason: format!("timeout with {arg} flag cannot be statically analyzed"),
            });
        } else {
            break;
        }
    }
    if a.get(i).map_or(false, |v| DURATION_RE.is_match(v)) {
        Ok(&a[i + 1..])
    } else if a.get(i).is_some() {
        return Err(SemanticCheckResult::NotOk {
            reason: format!("timeout duration '{}' cannot be statically analyzed", a[i]),
        });
    } else {
        Ok(a)
    }
}

fn strip_nice<'a>(a: &'a [String]) -> Result<&'a [String], SemanticCheckResult> {
    if a.get(1).map_or(false, |v| v == "-n")
        && a.get(2).map_or(false, |v| {
            v.starts_with('-') && v[1..].chars().all(|c| c.is_ascii_digit())
        })
    {
        Ok(&a[3..])
    } else if a.get(1).map_or(false, |v| NICE_N_RE.is_match(v)) {
        Ok(&a[2..])
    } else if a.get(1).map_or(false, |v| EXPANSION_IN_ARG_RE.is_match(v)) {
        return Err(SemanticCheckResult::NotOk {
            reason: format!("nice argument '{}' contains expansion — cannot statically determine wrapped command", a[1]),
        });
    } else {
        Ok(&a[1..])
    }
}

fn strip_env<'a>(a: &'a [String]) -> Result<&'a [String], SemanticCheckResult> {
    let mut i = 1;
    while i < a.len() {
        let arg = &a[i];
        if arg.contains('=') && !arg.starts_with('-') {
            i += 1;
        } else if arg == "-i" || arg == "-0" || arg == "-v" {
            i += 1;
        } else if arg == "-u" && a.get(i + 1).is_some() {
            i += 2;
        } else if arg.starts_with('-') {
            return Err(SemanticCheckResult::NotOk {
                reason: format!("env with {arg} flag cannot be statically analyzed"),
            });
        } else {
            break;
        }
    }
    Ok(if i < a.len() { &a[i..] } else { a })
}

fn strip_stdbuf<'a>(a: &'a [String]) -> Result<&'a [String], SemanticCheckResult> {
    let mut i = 1;
    while i < a.len() {
        let arg = &a[i];
        if STDBUF_SHORT_SEP_RE.is_match(arg) && a.get(i + 1).is_some() {
            i += 2;
        } else if STDBUF_SHORT_FUSED_RE.is_match(arg) || STDBUF_LONG_RE.is_match(arg) {
            i += 1;
        } else if arg.starts_with('-') {
            return Err(SemanticCheckResult::NotOk {
                reason: format!("stdbuf with {arg} flag cannot be statically analyzed"),
            });
        } else {
            break;
        }
    }
    Ok(if i > 1 && i < a.len() { &a[i..] } else { a })
}

// ---------------------------------------------------------------------------
// Helpers
// ---------------------------------------------------------------------------

fn any_newline_hash(items: impl IntoIterator<Item = impl AsRef<str>>) -> bool {
    items.into_iter().any(|s| {
        let s = s.as_ref();
        s.contains('\n') && NEWLINE_HASH_RE.is_match(s)
    })
}

fn any_proc_environ(items: impl IntoIterator<Item = impl AsRef<str>>) -> bool {
    items.into_iter().any(|s| {
        let s = s.as_ref();
        s.contains("/proc/") && PROC_ENVIRON_RE.is_match(s)
    })
}

// ---------------------------------------------------------------------------
// Public entry point
// ---------------------------------------------------------------------------

/// Run post-argv semantic checks. Fail-closed: ambiguous constructs are rejected.
pub fn check_semantics(commands: &[SimpleCommand]) -> SemanticCheckResult {
    for cmd in commands {
        let a = match strip_wrappers(&cmd.argv) {
            Ok(v) => v,
            Err(e) => return e,
        };
        let name = match a.first() {
            Some(n) => n.as_str(),
            None => continue,
        };

        if name.is_empty() {
            not_ok!("Empty command name — argv[0] may not reflect what bash runs");
        }
        if name.contains(CMDSUB_PLACEHOLDER) || name.contains(VAR_PLACEHOLDER) {
            not_ok!("Command name is runtime-determined (placeholder argv[0])");
        }
        if name.starts_with('-') || name.starts_with('|') || name.starts_with('&') {
            not_ok!("Command appears to be an incomplete fragment");
        }

        if let Some(df) = SUBSCRIPT_EVAL_FLAGS.get(name) {
            if let Some(r) = check_subscript_flags(name, a, df) {
                return r;
            }
        }

        if name == "[[" {
            for i in 2..a.len() {
                if TEST_ARITH_CMP_OPS.contains(&a[i].as_str())
                    && (a.get(i.wrapping_sub(1)).map_or(false, |v| v.contains('['))
                        || a.get(i + 1).map_or(false, |v| v.contains('[')))
                {
                    not_ok!(
                        "'[[ ... {} ... ]]' operand contains array subscript — bash arithmetically evaluates $(cmd) in subscripts",
                        a[i]
                    );
                }
            }
        }

        if BARE_SUBSCRIPT_NAME_BUILTINS.contains(&name) {
            if let Some(r) = check_bare_subscript(name, a) {
                return r;
            }
        }

        if SHELL_KEYWORDS.contains(&name) {
            not_ok!("Shell keyword '{name}' as command name — tree-sitter mis-parse");
        }

        if any_newline_hash(&cmd.argv)
            || any_newline_hash(cmd.env_vars.iter().map(|ev| &ev.value))
            || any_newline_hash(cmd.redirects.iter().map(|r| &r.target))
        {
            not_ok!("Newline followed by # can hide arguments from path validation");
        }

        if name == "jq" {
            if a.iter().any(|arg| JQ_SYSTEM_RE.is_match(arg)) {
                not_ok!("jq command contains system() function which executes arbitrary commands");
            }
            if a.iter().any(|arg| JQ_DANGEROUS_FLAG_RE.is_match(arg)) {
                not_ok!("jq command contains dangerous flags that could execute code or read arbitrary files");
            }
        }

        if ZSH_DANGEROUS_BUILTINS.contains(&name) {
            not_ok!("Zsh builtin '{name}' can bypass security checks");
        }

        if EVAL_LIKE_BUILTINS.contains(&name) {
            let safe = match name {
                "command" => a.get(1).map_or(false, |v| v == "-v" || v == "-V"),
                "fc" => !a[1..].iter().any(|arg| FC_ES_RE.is_match(arg)),
                "compgen" => !a[1..].iter().any(|arg| COMPGEN_CFW_RE.is_match(arg)),
                _ => false,
            };
            if !safe {
                not_ok!("'{name}' evaluates arguments as shell code");
            }
        }

        if any_proc_environ(&cmd.argv) || any_proc_environ(cmd.redirects.iter().map(|r| &r.target))
        {
            not_ok!("Accesses /proc/*/environ which may expose secrets");
        }
    }
    SemanticCheckResult::Ok
}

// ---------------------------------------------------------------------------
// Subscript helpers
// ---------------------------------------------------------------------------

fn check_subscript_flags(
    name: &str,
    a: &[String],
    df: &HashSet<&str>,
) -> Option<SemanticCheckResult> {
    let reason = |msg: String| SemanticCheckResult::NotOk { reason: msg };
    for i in 1..a.len() {
        let arg = &a[i];
        if df.contains(arg.as_str()) && a.get(i + 1).map_or(false, |v| v.contains('[')) {
            return Some(reason(format!(
                "'{name} {arg}' operand contains array subscript — bash evaluates $(cmd) in subscripts"
            )));
        }
        if arg.len() > 2 && arg.starts_with('-') && !arg.starts_with("--") && !arg.contains('[') {
            for flag in df.iter() {
                if flag.len() == 2
                    && arg.contains(&flag[1..])
                    && a.get(i + 1).map_or(false, |v| v.contains('['))
                {
                    return Some(reason(format!(
                        "'{name} {flag}' (combined in '{arg}') operand contains array subscript — bash evaluates $(cmd) in subscripts"
                    )));
                }
            }
        }
        for flag in df.iter() {
            if flag.len() == 2 && arg.starts_with(flag) && arg.len() > 2 && arg.contains('[') {
                return Some(reason(format!(
                    "'{name} {flag}' (fused) operand contains array subscript — bash evaluates $(cmd) in subscripts"
                )));
            }
        }
    }
    None
}

fn check_bare_subscript(name: &str, a: &[String]) -> Option<SemanticCheckResult> {
    let mut skip_next = false;
    for i in 1..a.len() {
        let arg = &a[i];
        if skip_next {
            skip_next = false;
            continue;
        }
        if arg.starts_with('-') {
            if name == "read" {
                if READ_DATA_SET.contains(arg.as_str()) {
                    skip_next = true;
                } else if arg.len() > 2 && !arg.starts_with("--") {
                    let chars: Vec<char> = arg[1..].chars().collect();
                    for j in 0..chars.len() {
                        let flag = format!("-{}", chars[j]);
                        if READ_DATA_SET.contains(flag.as_str()) {
                            if j == chars.len() - 1 {
                                skip_next = true;
                            }
                            break;
                        }
                    }
                }
            }
            continue;
        }
        if arg.contains('[') {
            return Some(SemanticCheckResult::NotOk {
                reason: format!(
                    "'{name}' positional NAME '{arg}' contains array subscript — bash evaluates $(cmd) in subscripts"
                ),
            });
        }
    }
    None
}

// ---------------------------------------------------------------------------
// Tests
// ---------------------------------------------------------------------------

#[cfg(test)]
mod tests {
    use super::*;

    fn cmd(argv: &[&str]) -> SimpleCommand {
        SimpleCommand {
            argv: argv.iter().map(|s| s.to_string()).collect(),
            env_vars: Vec::new(),
            redirects: Vec::new(),
            text: argv.join(" "),
        }
    }

    #[test]
    fn safe_command_passes() {
        assert!(matches!(
            check_semantics(&[cmd(&["echo", "hello"])]),
            SemanticCheckResult::Ok
        ));
    }
    #[test]
    fn empty_name_rejected() {
        assert!(matches!(
            check_semantics(&[cmd(&[""])]),
            SemanticCheckResult::NotOk { .. }
        ));
    }
    #[test]
    fn placeholder_name_rejected() {
        let r = check_semantics(&[cmd(&[CMDSUB_PLACEHOLDER])]);
        assert!(
            matches!(r, SemanticCheckResult::NotOk { ref reason } if reason.contains("placeholder"))
        );
    }
    #[test]
    fn fragment_dash_rejected() {
        let r = check_semantics(&[cmd(&["-la"])]);
        assert!(
            matches!(r, SemanticCheckResult::NotOk { ref reason } if reason.contains("fragment"))
        );
    }
    #[test]
    fn shell_keyword_rejected() {
        let r = check_semantics(&[cmd(&["for"])]);
        assert!(
            matches!(r, SemanticCheckResult::NotOk { ref reason } if reason.contains("keyword"))
        );
    }
    #[test]
    fn eval_rejected() {
        let r = check_semantics(&[cmd(&["eval", "id"])]);
        assert!(
            matches!(r, SemanticCheckResult::NotOk { ref reason } if reason.contains("evaluates"))
        );
    }
    #[test]
    fn command_v_safe() {
        assert!(matches!(
            check_semantics(&[cmd(&["command", "-v", "ls"])]),
            SemanticCheckResult::Ok
        ));
    }
    #[test]
    fn command_bare_rejected() {
        assert!(matches!(
            check_semantics(&[cmd(&["command", "ls"])]),
            SemanticCheckResult::NotOk { .. }
        ));
    }
    #[test]
    fn fc_list_safe() {
        assert!(matches!(
            check_semantics(&[cmd(&["fc", "-l"])]),
            SemanticCheckResult::Ok
        ));
    }
    #[test]
    fn fc_edit_rejected() {
        assert!(matches!(
            check_semantics(&[cmd(&["fc", "-e", "vi"])]),
            SemanticCheckResult::NotOk { .. }
        ));
    }
    #[test]
    fn compgen_c_safe() {
        assert!(matches!(
            check_semantics(&[cmd(&["compgen", "-c"])]),
            SemanticCheckResult::Ok
        ));
    }
    #[test]
    fn compgen_capital_c_rejected() {
        assert!(matches!(
            check_semantics(&[cmd(&["compgen", "-C", "cmd"])]),
            SemanticCheckResult::NotOk { .. }
        ));
    }
    #[test]
    fn jq_system_rejected() {
        let r = check_semantics(&[cmd(&["jq", "system(env.HOME)"])]);
        assert!(
            matches!(r, SemanticCheckResult::NotOk { ref reason } if reason.contains("system()"))
        );
    }
    #[test]
    fn jq_from_file_rejected() {
        let r = check_semantics(&[cmd(&["jq", "-f", "script.jq"])]);
        assert!(
            matches!(r, SemanticCheckResult::NotOk { ref reason } if reason.contains("dangerous flags"))
        );
    }
    #[test]
    fn zsh_builtin_rejected() {
        let r = check_semantics(&[cmd(&["zmodload", "zsh/system"])]);
        assert!(matches!(r, SemanticCheckResult::NotOk { ref reason } if reason.contains("Zsh")));
    }
    #[test]
    fn proc_environ_rejected() {
        let r = check_semantics(&[cmd(&["cat", "/proc/self/environ"])]);
        assert!(matches!(r, SemanticCheckResult::NotOk { ref reason } if reason.contains("/proc")));
    }
    #[test]
    fn nohup_eval_rejected() {
        let r = check_semantics(&[cmd(&["nohup", "eval", "id"])]);
        assert!(
            matches!(r, SemanticCheckResult::NotOk { ref reason } if reason.contains("evaluates"))
        );
    }
    #[test]
    fn timeout_eval_rejected() {
        let r = check_semantics(&[cmd(&["timeout", "5", "eval", "id"])]);
        assert!(
            matches!(r, SemanticCheckResult::NotOk { ref reason } if reason.contains("evaluates"))
        );
    }
    #[test]
    fn timeout_unknown_flag_rejected() {
        let r = check_semantics(&[cmd(&["timeout", "--unknown", "5", "echo", "hi"])]);
        assert!(
            matches!(r, SemanticCheckResult::NotOk { ref reason } if reason.contains("timeout"))
        );
    }
    #[test]
    fn nice_eval_rejected() {
        let r = check_semantics(&[cmd(&["nice", "eval", "id"])]);
        assert!(
            matches!(r, SemanticCheckResult::NotOk { ref reason } if reason.contains("evaluates"))
        );
    }
    #[test]
    fn env_eval_rejected() {
        let r = check_semantics(&[cmd(&["env", "FOO=bar", "eval", "id"])]);
        assert!(
            matches!(r, SemanticCheckResult::NotOk { ref reason } if reason.contains("evaluates"))
        );
    }
    #[test]
    fn env_dash_s_rejected() {
        let r = check_semantics(&[cmd(&["env", "-S", "echo", "hi"])]);
        assert!(matches!(r, SemanticCheckResult::NotOk { ref reason } if reason.contains("env")));
    }
    #[test]
    fn stdbuf_eval_rejected() {
        let r = check_semantics(&[cmd(&["stdbuf", "-o0", "eval", "id"])]);
        assert!(
            matches!(r, SemanticCheckResult::NotOk { ref reason } if reason.contains("evaluates"))
        );
    }
    #[test]
    fn subscript_printf_v_rejected() {
        let r = check_semantics(&[cmd(&["printf", "-v", "arr[0]", "%s", "x"])]);
        assert!(
            matches!(r, SemanticCheckResult::NotOk { ref reason } if reason.contains("subscript"))
        );
    }
    #[test]
    fn subscript_read_positional_rejected() {
        let r = check_semantics(&[cmd(&["read", "arr[$(id)]"])]);
        assert!(
            matches!(r, SemanticCheckResult::NotOk { ref reason } if reason.contains("subscript"))
        );
    }
    #[test]
    fn read_with_prompt_safe() {
        assert!(matches!(
            check_semantics(&[cmd(&["read", "-p", "[foo] ", "var"])]),
            SemanticCheckResult::Ok
        ));
    }
    #[test]
    fn test_arith_cmp_subscript_rejected() {
        let r = check_semantics(&[cmd(&["[[", "arr[$(id)]", "-eq", "0", "]]"])]);
        assert!(
            matches!(r, SemanticCheckResult::NotOk { ref reason } if reason.contains("subscript"))
        );
    }
    #[test]
    fn newline_hash_in_argv_rejected() {
        let r = check_semantics(&[cmd(&["echo", "foo\n#bar"])]);
        assert!(
            matches!(r, SemanticCheckResult::NotOk { ref reason } if reason.contains("Newline"))
        );
    }
    #[test]
    fn nice_expansion_rejected() {
        let r = check_semantics(&[cmd(&["nice", "$((0-5))", "jq", "."])]);
        assert!(
            matches!(r, SemanticCheckResult::NotOk { ref reason } if reason.contains("expansion"))
        );
    }
}
