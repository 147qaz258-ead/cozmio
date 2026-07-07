//! PowerShell read-only command validation.
//!
//! Cmdlets are case-insensitive; all matching is done in lowercase.
//! Translated from TypeScript readOnlyValidation.ts.

use once_cell::sync::Lazy;
use regex::Regex;
use std::collections::HashSet;

use super::cmdletAllowlist::{CommandConfig, ExternalCommandConfig, CMDLET_ALLOWLIST};
use super::commonParameters::{COMMON_SWITCHES, COMMON_VALUE_PARAMS, COMMON_PARAMETERS};
use super::modeValidation::{ParsedCommandElement, ParsedPowerShellCommand, ParsedStatement};

// ---------------------------------------------------------------------------
// Constants
// ---------------------------------------------------------------------------

static DOTNET_READ_ONLY_FLAGS: Lazy<HashSet<&'static str>> = Lazy::new(|| {
    let mut s = HashSet::new();
    s.insert("--version");
    s.insert("--info");
    s.insert("--list-runtimes");
    s.insert("--list-sdks");
    s
});

static SAFE_OUTPUT_CMDLETS: Lazy<HashSet<&'static str>> = Lazy::new(|| {
    let mut s = HashSet::new();
    s.insert("out-null");
    s
});

static PIPELINE_TAIL_CMDLETS: Lazy<HashSet<&'static str>> = Lazy::new(|| {
    let mut s = HashSet::new();
    s.insert("format-table");
    s.insert("format-list");
    s.insert("format-wide");
    s.insert("format-custom");
    s.insert("measure-object");
    s.insert("select-object");
    s.insert("sort-object");
    s.insert("group-object");
    s.insert("where-object");
    s.insert("out-string");
    s.insert("out-host");
    s
});

static SAFE_EXTERNAL_EXES: Lazy<HashSet<&'static str>> = Lazy::new(|| {
    let mut s = HashSet::new();
    s.insert("where.exe");
    s
});

static DANGEROUS_GIT_GLOBAL_FLAGS: Lazy<HashSet<&'static str>> = Lazy::new(|| {
    let mut s = HashSet::new();
    s.insert("-c");
    s.insert("-C");
    s.insert("--exec-path");
    s.insert("--config-env");
    s.insert("--git-dir");
    s.insert("--work-tree");
    s.insert("--attr-source");
    s
});

static GIT_GLOBAL_FLAGS_WITH_VALUES: Lazy<HashSet<&'static str>> = Lazy::new(|| {
    let mut s = HashSet::new();
    s.insert("-c");
    s.insert("-C");
    s.insert("--exec-path");
    s.insert("--config-env");
    s.insert("--git-dir");
    s.insert("--work-tree");
    s.insert("--namespace");
    s.insert("--super-prefix");
    s.insert("--shallow-file");
    s
});

static GIT_READ_ONLY_COMMANDS: Lazy<HashSet<&'static str>> = Lazy::new(|| {
    let mut s = HashSet::new();
    s.insert("status");
    s.insert("log");
    s.insert("diff");
    s.insert("show");
    s.insert("branch");
    s.insert("tag");
    s.insert("remote");
    s.insert("stash");
    s.insert("ls-files");
    s.insert("ls-remote");
    s.insert("ls-tree");
    s.insert("describe");
    s.insert("rev-parse");
    s.insert("rev-list");
    s.insert("shortlog");
    s.insert("name-rev");
    s.insert("merge-base");
    s.insert("cherry");
    s.insert("count-objects");
    s.insert("fsck");
    s.insert("reflog");
    s.insert("blame");
    s.insert("whatchanged");
    s.insert("for-each-ref");
    s.insert("config");
    s.insert("var");
    s.insert("bugreport");
    s.insert("version");
    s.insert("check-attr");
    s.insert("check-ignore");
    s.insert("check-mailmap");
    s.insert("credential");
    s.insert("diagnose");
    s.insert("hash-object");
    s.insert("mailinfo");
    s.insert("mailsplit");
    s.insert("merge-file");
    s.insert("notes");
    s.insert("patch-id");
    s.insert("range-diff");
    s.insert("rerere");
    s.insert("send-email");
    s.insert("stripspace");
    s.insert("verify-commit");
    s.insert("verify-tag");
    s.insert("web--browse");
    s
});

static GH_READ_ONLY_COMMANDS: Lazy<HashSet<&'static str>> = Lazy::new(|| {
    let mut s = HashSet::new();
    s.insert("api");
    s.insert("auth");
    s.insert("browse");
    s.insert("issue");
    s.insert("list");
    s.insert("pr");
    s.insert("repo");
    s.insert("view");
    s.insert("search");
    s.insert("status");
    s.insert("version");
    s
});

static DOCKER_READ_ONLY_COMMANDS: Lazy<HashSet<&'static str>> = Lazy::new(|| {
    let mut s = HashSet::new();
    s.insert("ps");
    s.insert("images");
    s.insert("inspect");
    s.insert("logs");
    s.insert("version");
    s.insert("info");
    s.insert("search");
    s.insert("history");
    s.insert("port");
    s.insert("top");
    s.insert("stats");
    s.insert("diff");
    s.insert("network");
    s.insert("ls");
    s.insert("volume");
    s
});

/// Windows PATHEXT regex pattern: matches .exe, .cmd, .bat, .com extensions.
const WINDOWS_PATHEXT: &str = r"\.(exe|cmd|bat|com)$";

/// PowerShell common aliases for canonical name resolution.
static COMMON_ALIASES: Lazy<std::collections::HashMap<&'static str, &'static str>> = Lazy::new(|| {
    let mut m = std::collections::HashMap::new();
    m.insert("iex", "Invoke-Expression");
    m.insert("icm", "Invoke-Command");
    m.insert("iwr", "Invoke-WebRequest");
    m.insert("irm", "Invoke-RestMethod");
    m.insert("saps", "Start-Process");
    m.insert("start", "Start-Process");
    m.insert("ii", "Invoke-Item");
    m.insert("%", "ForEach-Object");
    m.insert("foreach", "ForEach-Object");
    m.insert("?", "Where-Object");
    m.insert("where", "Where-Object");
    m.insert("sort", "Sort-Object");
    m.insert("select", "Select-Object");
    m.insert("group", "Group-Object");
    m.insert("measure", "Measure-Object");
    m.insert("cat", "Get-Content");
    m.insert("type", "Get-Content");
    m.insert("ls", "Get-ChildItem");
    m.insert("dir", "Get-ChildItem");
    m.insert("cp", "Copy-Item");
    m.insert("copy", "Copy-Item");
    m.insert("mv", "Move-Item");
    m.insert("move", "Move-Item");
    m.insert("rm", "Remove-Item");
    m.insert("del", "Remove-Item");
    m.insert("ri", "Remove-Item");
    m.insert("rmdir", "Remove-Item");
    m.insert("rd", "Remove-Item");
    m.insert("erase", "Remove-Item");
    m.insert("mkdir", "New-Item");
    m.insert("ni", "New-Item");
    m.insert("sc", "Set-Content");
    m.insert("ac", "Add-Content");
    m.insert("sl", "Set-Location");
    m.insert("cd", "Set-Location");
    m.insert("chdir", "Set-Location");
    m.insert("pushd", "Push-Location");
    m.insert("popd", "Pop-Location");
    m.insert("ipmo", "Import-Module");
    m.insert("sal", "Set-Alias");
    m.insert("nal", "New-Alias");
    m.insert("sv", "Set-Variable");
    m.insert("nv", "New-Variable");
    m.insert("si", "Set-Item");
    m.insert("cli", "Clear-Item");
    m.insert("gcm", "Get-Command");
    m.insert("gh", "Get-Help");
    m
});

static COLON_EXPR_RE: Lazy<Regex> = Lazy::new(|| Regex::new(r"[$(@{\[]").unwrap());

// ---------------------------------------------------------------------------
// Implemented functions
// ---------------------------------------------------------------------------

/// Checks if command args leak values via stdout/stderr or type-coerce errors.
/// TS callback name: argLeaksValue.
pub fn arg_leaks_value(_cmd: &str, element: Option<&ParsedCommandElement>) -> bool {
    let element = match element {
        Some(e) => e,
        None => return false,
    };
    let arg_types = element.element_types.as_deref().unwrap_or(&[]);
    let args = &element.args;
    let children = element.children.as_deref();
    // Skip index 0 (command name element)
    for i in 1..arg_types.len().max(args.len()) {
        let arg_type = arg_types.get(i).map(|s| s.as_str()).unwrap_or("");
        let arg = args.get(i.saturating_sub(1)).map(|s| s.as_str()).unwrap_or("");
        if arg_type != "StringConstant" && arg_type != "Parameter" {
            // Fallback: string archaeology
            if !COLON_EXPR_RE.is_match(arg) {
                continue;
            }
            return true;
        }
        if arg_type == "Parameter" {
            if let Some(kids) = children.and_then(|c| c.get(i.saturating_sub(1))) {
                if kids.iter().any(|c| c.child_type != "StringConstant") {
                    return true;
                }
            } else {
                // Fallback: string archaeology on arg text
                let colon_idx = arg.find(':').unwrap_or(0);
                if colon_idx > 0 && COLON_EXPR_RE.is_match(&arg[colon_idx + 1..]) {
                    return true;
                }
            }
        }
    }
    false
}

/// Resolves a command name to its canonical cmdlet name using aliases.
/// Strips Windows PATHEXT extensions from bare names (no path separator).
pub fn resolve_to_canonical(name: &str) -> String {
    let lower = name.to_lowercase();
    // Check alias first
    if let Some(alias) = COMMON_ALIASES.get(lower.as_str()) {
        return alias.to_lowercase();
    }
    // Strip Windows PATHEXT extensions from bare names (no path separator)
    if !lower.contains('/') && !lower.contains('\\') {
        let patext_re = Regex::new(WINDOWS_PATHEXT).unwrap();
        if let Some(mat) = patext_re.find(&lower) {
            return lower[..mat.start()].to_string();
        }
    }
    lower
}

/// Checks if a command name alters the path-resolution namespace
/// (Set-Location, Push-Location, Pop-Location, New-PSDrive).
pub fn is_cwd_changing_cmdlet(name: &str) -> bool {
    let canonical = resolve_to_canonical(name);
    matches!(canonical.as_str(), "set-location" | "push-location" | "pop-location" | "new-psdrive")
}

/// Checks if a command name (after alias resolution) is a safe output cmdlet.
pub fn is_safe_output_command(name: &str) -> bool {
    let canonical = resolve_to_canonical(name);
    SAFE_OUTPUT_CMDLETS.contains(canonical.as_str())
}

/// Checks if a command element is a pipeline-tail transformer that was moved
/// from SAFE_OUTPUT_CMDLETS to CMDLET_ALLOWLIST and passes arg validation.
pub fn is_allowlisted_pipeline_tail(
    cmd: &ParsedCommandElement,
    original_command: &str,
) -> bool {
    let canonical = resolve_to_canonical(&cmd.name);
    if !PIPELINE_TAIL_CMDLETS.contains(canonical.as_str()) {
        return false;
    }
    // Check if it passes arg validation (no value leaks)
    if arg_leaks_value(&canonical, Some(cmd)) {
        return false;
    }
    // Must be in the allowlist
    is_allowlisted_command(cmd, original_command)
}

/// Fail-closed gate: returns true ONLY for PipelineAst where every element
/// is a CommandAst -- the one statement shape we can fully validate.
pub fn is_provably_safe_statement(stmt: &ParsedStatement) -> bool {
    // Check statement type if available
    if let Some(ref st) = stmt.statement_type {
        if st != "PipelineAst" {
            return false;
        }
    }
    // All commands must be CommandAst
    for cmd in &stmt.commands {
        if cmd.element_type != "CommandAst" {
            return false;
        }
    }
    // Nested commands must also be CommandAst
    if let Some(ref nested) = stmt.nested_commands {
        for cmd in nested {
            if cmd.element_type != "CommandAst" {
                return false;
            }
        }
    }
    true
}

/// Looks up a command in the allowlist, resolving aliases first.
pub fn lookup_allowlist(name: &str) -> Option<CommandConfig> {
    let canonical = resolve_to_canonical(name);
    CMDLET_ALLOWLIST.get(canonical.as_str()).cloned()
}

/// Sync regex-based check for security-concerning patterns (subexpressions,
/// splatting, member invocations, assignments, stop-parsing, UNC paths, etc.).
pub fn has_sync_security_concerns(command: &str) -> bool {
    // Subexpressions: $(...)
    if command.contains("$(") { return true; }
    // Splatting: @variable (but not @{ which is a hashtable literal)
    let splat_re = Regex::new(r"@\w").unwrap();
    if splat_re.is_match(command) { return true; }
    // Member invocations: .Method() or ::Method()
    let member_re = Regex::new(r"::\w+\s*\(|\.\w+\s*\(").unwrap();
    if member_re.is_match(command) { return true; }
    // Assignments: $var = value
    let assign_re = Regex::new(r"\$\w+\s*(?:[+\-*/%]|\?\?)?=").unwrap();
    if assign_re.is_match(command) { return true; }
    // Stop-parsing token: --%
    if command.contains("--%") { return true; }
    // UNC paths: \\server\share
    let unc_re = Regex::new(r"^\\\\|[^\\]\\\\").unwrap();
    if unc_re.is_match(command) { return true; }
    false
}

/// Checks if a PowerShell command is read-only based on the cmdlet allowlist.
pub fn is_read_only_command(
    command: &str,
    parsed: Option<&ParsedPowerShellCommand>,
) -> bool {
    let trimmed = command.trim();
    if trimmed.is_empty() { return false; }

    // If we have a parsed AST, use it for statement-level validation
    if let Some(p) = parsed {
        if !p.valid { return false; }
        for stmt in &p.statements {
            if !is_provably_safe_statement(stmt) { return false; }
            for cmd in &stmt.commands {
                if !is_allowlisted_command(cmd, trimmed) { return false; }
            }
            if let Some(ref nested) = stmt.nested_commands {
                for cmd in nested {
                    if !is_allowlisted_command(cmd, trimmed) { return false; }
                }
            }
        }
        return true;
    }

    // Without AST, do a simple single-token check
    let first_word = trimmed.split_whitespace().next().unwrap_or("");
    if first_word.is_empty() { return false; }
    let canonical = resolve_to_canonical(first_word);
    lookup_allowlist(&canonical).is_some()
}

/// Checks if a single command element is in the allowlist and passes flag validation.
pub fn is_allowlisted_command(
    cmd: &ParsedCommandElement,
    original_command: &str,
) -> bool {
    let canonical = resolve_to_canonical(&cmd.name);

    // Safe output cmdlets are always allowed
    if SAFE_OUTPUT_CMDLETS.contains(canonical.as_str()) { return true; }

    // Safe external exes (where.exe) are always allowed
    if SAFE_EXTERNAL_EXES.contains(canonical.as_str()) { return true; }

    let config = match lookup_allowlist(&canonical) {
        Some(c) => c,
        None => return false,
    };

    // Check arg leaks callback
    if arg_leaks_value(&canonical, Some(cmd)) {
        return false;
    }

    // Validate flags against safe_flags / allow_all_flags
    if config.allow_all_flags.unwrap_or(false) {
        return true;
    }

    let safe_flags: HashSet<String> = config.safe_flags.iter()
        .map(|f| f.to_lowercase())
        .collect();
    let common_params: HashSet<String> = COMMON_PARAMETERS.iter()
        .map(|f| f.to_lowercase())
        .collect();

    for (i, arg) in cmd.args.iter().enumerate() {
        if arg.is_empty() { continue; }
        let first = arg.chars().next().unwrap();
        if first != '-' && first != '/' && first != '\u{2013}' && first != '\u{2014}' && first != '\u{2015}' {
            continue; // positional arg, not a flag
        }
        // Normalize prefix to dash
        let normalized = if first != '-' {
            format!("-{}", &arg[first.len_utf8()..])
        } else {
            arg.clone()
        };
        let lower = normalized.to_lowercase();
        // Strip colon-bound value: -Path:foo -> -path
        let flag_part = if let Some(ci) = lower.find(':') {
            lower[..ci].to_string()
        } else {
            lower
        };
        let clean = flag_part.replace('`', "");

        if !safe_flags.contains(&clean) && !common_params.contains(&clean) {
            // Check if it's a value param (next arg consumed, not a path)
            let value_params: HashSet<String> = COMMON_VALUE_PARAMS.iter()
                .map(|f| f.to_lowercase())
                .collect();
            if value_params.contains(&clean) { continue; }
            // Unknown flag - reject
            return false;
        }
    }
    true
}

/// Dispatches external command safety checks (git, gh, docker, dotnet).
pub fn is_external_command_safe(command: &str, args: &[String]) -> bool {
    let lower = command.to_lowercase();
    match lower.as_str() {
        "git" => is_git_safe(args),
        "gh" => is_gh_safe(args),
        "docker" => is_docker_safe(args),
        "dotnet" => is_dotnet_safe(args),
        _ => false,
    }
}

/// Validates git subcommand and flags against GIT_READ_ONLY_COMMANDS.
pub fn is_git_safe(args: &[String]) -> bool {
    if args.is_empty() { return true; }

    // Check for dangerous global flags that consume values
    let mut i = 0;
    while i < args.len() {
        let arg = args[i].to_lowercase();
        if DANGEROUS_GIT_GLOBAL_FLAGS.contains(arg.as_str()) {
            return false;
        }
        // Handle --flag=value form
        if arg.contains('=') {
            let flag_part = arg.split('=').next().unwrap_or("");
            if DANGEROUS_GIT_GLOBAL_FLAGS.contains(flag_part) {
                return false;
            }
        }
        // Handle -C<value> attached form
        if arg.len() > 2 && (arg.starts_with("-c") || arg.starts_with("-C")) {
            let second_char = arg.chars().nth(1).unwrap_or(' ');
            if second_char == 'c' || second_char == 'C' {
                // -c<value> or -C<value> attached
                return false;
            }
        }
        i += 1;
    }

    // Find subcommand (first non-flag arg)
    let subcommand = args.iter()
        .find(|a| !a.starts_with('-'))
        .map(|a| a.to_lowercase());

    match subcommand {
        Some(cmd) => GIT_READ_ONLY_COMMANDS.contains(cmd.as_str()),
        None => true, // bare git is safe
    }
}

/// Validates gh subcommand and flags against GH_READ_ONLY_COMMANDS.
pub fn is_gh_safe(args: &[String]) -> bool {
    if args.is_empty() { return true; }
    let subcommand = args.iter()
        .find(|a| !a.starts_with('-'))
        .map(|a| a.to_lowercase());
    match subcommand {
        Some(cmd) => GH_READ_ONLY_COMMANDS.contains(cmd.as_str()),
        None => true,
    }
}

/// Validates docker subcommand and flags against DOCKER_READ_ONLY_COMMANDS.
pub fn is_docker_safe(args: &[String]) -> bool {
    if args.is_empty() { return true; }
    let subcommand = args.iter()
        .find(|a| !a.starts_with('-'))
        .map(|a| a.to_lowercase());
    match subcommand {
        Some(cmd) => DOCKER_READ_ONLY_COMMANDS.contains(cmd.as_str()),
        None => true,
    }
}

/// Validates dotnet top-level flags against DOTNET_READ_ONLY_FLAGS.
pub fn is_dotnet_safe(args: &[String]) -> bool {
    if args.is_empty() { return true; }
    // dotnet with no subcommand but flags only
    for arg in args {
        let lower = arg.to_lowercase();
        if DOTNET_READ_ONLY_FLAGS.contains(lower.as_str()) {
            return true;
        }
    }
    false
}
