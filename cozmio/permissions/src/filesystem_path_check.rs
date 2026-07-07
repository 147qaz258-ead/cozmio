//! Path checking logic for filesystem permissions.

use once_cell::sync::Lazy;
use regex::Regex;

use crate::permission_types::{
    PermissionAllowDecision, PermissionDecisionReason, PermissionResult,
};

use super::{contains_vulnerable_unc_path, expand_path, path_in_working_path, PathSafetyResult};

// ---------------------------------------------------------------------------
// Dangerous files and directories
// ---------------------------------------------------------------------------

pub static DANGEROUS_DIRECTORIES: Lazy<Vec<&'static str>> = Lazy::new(|| {
    vec![
        ".git",
        ".vscode",
        ".idea",
        cozmio_core::paths::cozmio_dir_name(),
    ]
});

pub static DANGEROUS_FILES: Lazy<Vec<&'static str>> = Lazy::new(|| {
    vec![
        ".gitconfig",
        ".gitmodules",
        ".bashrc",
        ".bash_profile",
        ".zshrc",
        ".zprofile",
        ".profile",
        ".ripgreprc",
        ".mcp.json",
        cozmio_core::paths::cozmio_config_file(),
    ]
});

pub fn dangerous_files() -> Vec<&'static str> {
    DANGEROUS_FILES.clone()
}

pub fn dangerous_directories() -> Vec<&'static str> {
    DANGEROUS_DIRECTORIES.clone()
}

pub fn normalize_case_for_comparison(path: &str) -> String {
    path.to_lowercase()
}

// ---------------------------------------------------------------------------
// Skill scope detection
// ---------------------------------------------------------------------------

pub fn get_claude_skill_scope(file_path: &str) -> Option<(String, String)> {
    let abs = expand_path(file_path);
    let abs_lower = normalize_case_for_comparison(&abs);
    let home = dirs::home_dir()?;
    let cwd = std::env::current_dir().ok()?;
    let sep = std::path::MAIN_SEPARATOR;
    let dir_name = cozmio_core::paths::cozmio_dir_name();
    let bases: Vec<(String, String)> = vec![
        (
            expand_path(&format!(
                "{}{}{}{}skills",
                cwd.to_string_lossy(),
                sep,
                dir_name,
                sep
            )),
            format!("/{}/skills/", dir_name),
        ),
        (
            expand_path(&format!(
                "{}{}{}{}skills",
                home.to_string_lossy(),
                sep,
                dir_name,
                sep
            )),
            format!("~/{}/skills/", dir_name),
        ),
    ];
    for (dir, prefix) in &bases {
        let dir_lower = normalize_case_for_comparison(dir);
        for s in [sep, '/'] {
            let pfx = format!("{}{}", dir_lower, s.to_lowercase());
            if abs_lower.starts_with(&pfx) {
                let rest = &abs[dir.len() + 1..];
                let slash = rest.find('/');
                let bslash = if sep == '\\' { rest.find('\\') } else { None };
                let cut = match (slash, bslash) {
                    (Some(a), Some(b)) => a.min(b),
                    (Some(a), None) => a,
                    (None, Some(b)) => b,
                    _ => 0,
                };
                if cut == 0 {
                    return None;
                }
                let name = &rest[..cut];
                if name.is_empty() || name == "." || name.contains("..") {
                    return None;
                }
                static GLOB_RE: Lazy<Regex> = Lazy::new(|| Regex::new(r"[*?\[\]]").unwrap());
                if GLOB_RE.is_match(name) {
                    return None;
                }
                return Some((name.to_string(), format!("{}{}/**", prefix, name)));
            }
        }
    }
    None
}

// ---------------------------------------------------------------------------
// Claude settings / config path checks
// ---------------------------------------------------------------------------

pub fn is_claude_settings_path(file_path: &str) -> bool {
    let expanded = expand_path(file_path);
    let norm = normalize_case_for_comparison(&expanded);
    let sep = std::path::MAIN_SEPARATOR;
    let dir_name = cozmio_core::paths::cozmio_dir_name();
    if norm.ends_with(&format!("{}{}{}{}settings.json", sep, dir_name, sep, sep))
        || norm.ends_with(&format!(
            "{}{}{}{}settings.local.json",
            sep, dir_name, sep, sep
        ))
    {
        return true;
    }
    super::filesystem_sandbox::get_settings_paths()
        .iter()
        .any(|sp| normalize_case_for_comparison(sp) == norm)
}

pub fn is_claude_config_file_path(file_path: &str) -> bool {
    if is_claude_settings_path(file_path) {
        return true;
    }
    let cwd = match std::env::current_dir() {
        Ok(c) => c.to_string_lossy().to_string(),
        Err(_) => return false,
    };
    let sep = std::path::MAIN_SEPARATOR;
    let dir_name = cozmio_core::paths::cozmio_dir_name();
    path_in_working_path(
        file_path,
        &format!("{}{}{}{}commands", cwd, sep, dir_name, sep),
    ) || path_in_working_path(
        file_path,
        &format!("{}{}{}{}agents", cwd, sep, dir_name, sep),
    ) || path_in_working_path(
        file_path,
        &format!("{}{}{}{}skills", cwd, sep, dir_name, sep),
    )
}

pub fn is_session_plan_file(abs: &str) -> bool {
    let norm = std::path::Path::new(abs)
        .canonicalize()
        .map(|c| c.to_string_lossy().to_string())
        .unwrap_or_else(|_| abs.to_string());
    normalize_case_for_comparison(&norm).contains("plans") && norm.ends_with(".md")
}

pub fn is_session_memory_path(abs: &str) -> bool {
    let dir = super::filesystem_sandbox::get_session_memory_dir();
    let norm = std::path::Path::new(abs)
        .canonicalize()
        .map(|c| c.to_string_lossy().to_string())
        .unwrap_or_else(|_| abs.to_string());
    norm.starts_with(&dir)
}

pub fn is_project_dir_path(abs: &str) -> bool {
    let cwd = match std::env::current_dir() {
        Ok(c) => c.to_string_lossy().to_string(),
        Err(_) => return false,
    };
    let pd = super::filesystem_sandbox::get_project_dir(&cwd);
    let sep = std::path::MAIN_SEPARATOR;
    let norm = std::path::Path::new(abs)
        .canonicalize()
        .map(|c| c.to_string_lossy().to_string())
        .unwrap_or_else(|_| abs.to_string());
    norm == pd || norm.starts_with(&format!("{}{}", pd, sep))
}

pub fn is_scratchpad_path(abs: &str) -> bool {
    if !super::filesystem_sandbox::is_scratchpad_enabled() {
        return false;
    }
    let sd = super::filesystem_sandbox::get_scratchpad_dir();
    let sep = std::path::MAIN_SEPARATOR;
    let norm = std::path::Path::new(abs)
        .canonicalize()
        .map(|c| c.to_string_lossy().to_string())
        .unwrap_or_else(|_| abs.to_string());
    norm == sd || norm.starts_with(&format!("{}{}", sd, sep))
}

// ---------------------------------------------------------------------------
// Dangerous file path detection
// ---------------------------------------------------------------------------

pub fn is_dangerous_file_path_to_auto_edit(path: &str) -> bool {
    let abs = expand_path(path);
    let sep = std::path::MAIN_SEPARATOR;
    let segs: Vec<&str> = abs.split(sep).collect();
    let dangerous_dirs = dangerous_directories();
    let dir_name = cozmio_core::paths::cozmio_dir_name();
    if path.starts_with("\\\\") || path.starts_with("//") {
        return true;
    }
    for (i, seg) in segs.iter().enumerate() {
        let nseg = normalize_case_for_comparison(seg);
        for dir in dangerous_dirs.iter() {
            if nseg != normalize_case_for_comparison(dir) {
                continue;
            }
            if *dir == dir_name {
                if let Some(next) = segs.get(i + 1) {
                    if normalize_case_for_comparison(next) == "worktrees" {
                        break;
                    }
                }
            }
            return true;
        }
    }
    if let Some(name) = segs.last() {
        let nn = normalize_case_for_comparison(name);
        if dangerous_files()
            .iter()
            .any(|df| normalize_case_for_comparison(df) == nn)
        {
            return true;
        }
    }
    false
}

// ---------------------------------------------------------------------------
// Suspicious Windows path pattern detection
// ---------------------------------------------------------------------------

pub fn has_suspicious_windows_path_pattern(path: &str) -> bool {
    // NTFS ADS (colon after position 2)
    if path.len() > 2 && path[2..].contains(':') {
        return true;
    }
    // 8.3 short names
    static SHORT_RE: Lazy<Regex> = Lazy::new(|| Regex::new(r"~\d").unwrap());
    if SHORT_RE.is_match(path) {
        return true;
    }
    // Long path prefixes
    if path.starts_with("\\\\?\\")
        || path.starts_with("\\\\.\\")
        || path.starts_with("//?/")
        || path.starts_with("//./")
    {
        return true;
    }
    // Trailing dots/spaces
    static TRAIL_RE: Lazy<Regex> = Lazy::new(|| Regex::new(r"[.\s]+$").unwrap());
    if TRAIL_RE.is_match(path) {
        return true;
    }
    // DOS device names
    static DOS_RE: Lazy<Regex> =
        Lazy::new(|| Regex::new(r"\.(CON|PRN|AUX|NUL|COM[1-9]|LPT[1-9])$").unwrap());
    if DOS_RE.is_match(path) {
        return true;
    }
    // Triple dots as path component
    static TRIPLE_RE: Lazy<Regex> = Lazy::new(|| Regex::new(r"(^|/|\\)\.{3,}(/|\\|$)").unwrap());
    if TRIPLE_RE.is_match(path) {
        return true;
    }
    // UNC paths
    if contains_vulnerable_unc_path(path) {
        return true;
    }
    false
}

// ---------------------------------------------------------------------------
// Path safety check
// ---------------------------------------------------------------------------

pub fn check_path_safety_for_auto_edit(path: &str, pre: &[String]) -> PathSafetyResult {
    let paths = if pre.is_empty() {
        super::get_paths_for_permission_check(path)
    } else {
        pre.to_vec()
    };
    for p in &paths {
        if has_suspicious_windows_path_pattern(p) {
            return PathSafetyResult::Unsafe { message: format!("Claude requested permissions to write to {}, which contains a suspicious Windows path pattern.", path), classifier_approvable: false };
        }
    }
    for p in &paths {
        if is_claude_config_file_path(p) {
            return PathSafetyResult::Unsafe {
                message: format!(
                    "Claude requested permissions to write to {}, but you haven't granted it yet.",
                    path
                ),
                classifier_approvable: true,
            };
        }
    }
    for p in &paths {
        if is_dangerous_file_path_to_auto_edit(p) {
            return PathSafetyResult::Unsafe {
                message: format!(
                    "Claude requested permissions to edit {} which is a sensitive file.",
                    path
                ),
                classifier_approvable: true,
            };
        }
    }
    PathSafetyResult::Safe
}

// ---------------------------------------------------------------------------
// Internal path checks
// ---------------------------------------------------------------------------

fn make_allow(input: &serde_json::Value, reason: &str) -> PermissionResult {
    PermissionResult::Allow(PermissionAllowDecision {
        updated_input: Some(input.clone()),
        user_modified: None,
        decision_reason: Some(PermissionDecisionReason::Other {
            reason: reason.to_string(),
        }),
        tool_use_id: None,
        accept_feedback: None,
        content_blocks: None,
    })
}

fn passthrough() -> PermissionResult {
    PermissionResult::Passthrough {
        message: String::new(),
        decision_reason: None,
        suggestions: None,
        blocked_path: None,
        pending_classifier_check: None,
    }
}

pub fn check_editable_internal_path(abs: &str, input: &serde_json::Value) -> PermissionResult {
    let norm = std::path::Path::new(abs)
        .canonicalize()
        .map(|c| c.to_string_lossy().to_string())
        .unwrap_or_else(|_| abs.to_string());
    if is_session_plan_file(&norm) {
        return make_allow(
            input,
            "Plan files for current session are allowed for writing",
        );
    }
    if is_scratchpad_path(&norm) {
        return make_allow(
            input,
            "Scratchpad files for current session are allowed for writing",
        );
    }
    if is_agent_memory_path(&norm) {
        return make_allow(input, "Agent memory files are allowed for writing");
    }
    if is_auto_mem_no_override(&norm) {
        return make_allow(input, "auto memory files are allowed for writing");
    }
    // {dir_name}/launch.json
    if let Ok(cwd) = std::env::current_dir() {
        let dir_name = cozmio_core::paths::cozmio_dir_name();
        let lj = format!(
            "{}{}{}{}launch.json",
            cwd.to_string_lossy(),
            std::path::MAIN_SEPARATOR,
            dir_name,
            std::path::MAIN_SEPARATOR
        );
        if normalize_case_for_comparison(&norm) == normalize_case_for_comparison(&lj) {
            return make_allow(input, "Preview launch config is allowed for writing");
        }
    }
    passthrough()
}

pub fn check_readable_internal_path(abs: &str, input: &serde_json::Value) -> PermissionResult {
    let norm = std::path::Path::new(abs)
        .canonicalize()
        .map(|c| c.to_string_lossy().to_string())
        .unwrap_or_else(|_| abs.to_string());
    let sep = std::path::MAIN_SEPARATOR;
    if is_session_memory_path(&norm) {
        return make_allow(input, "Session memory files are allowed for reading");
    }
    if is_project_dir_path(&norm) {
        return make_allow(input, "Project directory files are allowed for reading");
    }
    if is_session_plan_file(&norm) {
        return make_allow(
            input,
            "Plan files for current session are allowed for reading",
        );
    }
    // Tool results dir
    let trd = super::filesystem_sandbox::get_tool_results_dir();
    let trd_s = if trd.ends_with(sep) {
        trd.clone()
    } else {
        format!("{}{}", trd, sep)
    };
    if norm == trd || norm.starts_with(&trd_s) {
        return make_allow(input, "Tool result files are allowed for reading");
    }
    if is_scratchpad_path(&norm) {
        return make_allow(input, "Scratchpad files are allowed for reading");
    }
    if norm.starts_with(&*super::filesystem_sandbox::get_project_temp_dir()) {
        return make_allow(
            input,
            "Project temp directory files are allowed for reading",
        );
    }
    if is_agent_memory_path(&norm) {
        return make_allow(input, "Agent memory files are allowed for reading");
    }
    if is_auto_mem_any(&norm) {
        return make_allow(input, "auto memory files are allowed for reading");
    }
    if norm.starts_with(super::filesystem_sandbox::get_bundled_skills_root()) {
        return make_allow(
            input,
            "Bundled skill reference files are allowed for reading",
        );
    }
    passthrough()
}

fn is_agent_memory_path(_: &str) -> bool {
    false
}
fn is_auto_mem_no_override(_: &str) -> bool {
    false
}
fn is_auto_mem_any(_: &str) -> bool {
    false
}
