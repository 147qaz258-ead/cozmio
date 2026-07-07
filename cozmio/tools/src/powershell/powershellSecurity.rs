//! PowerShell-specific security analysis for command validation.
//!
//! Detects dangerous patterns: code injection, download cradles, privilege
//! escalation, dynamic command names, COM objects, etc.
//!
//! All checks are AST-based. If parsing failed (valid=false), none of the
//! individual checks match and `powershell_command_is_safe` returns `Ask`.

use once_cell::sync::Lazy;
use regex::Regex;
use serde::{Deserialize, Serialize};
use std::collections::HashSet;

use super::clmTypes::is_clm_allowed_type;
use super::modeValidation::{ParsedCommandElement, ParsedPowerShellCommand};

/// Result of a PowerShell security check.
#[derive(Debug, Clone, Serialize, Deserialize, PartialEq, Eq)]
#[serde(tag = "behavior")]
pub enum PowerShellSecurityResult {
    #[serde(rename = "passthrough")]
    Passthrough,
    #[serde(rename = "ask")]
    Ask { message: String },
    #[serde(rename = "allow")]
    Allow,
}

// -- Static data structures --------------------------------------------------

static POWERSHELL_EXECUTABLES: Lazy<HashSet<&'static str>> = Lazy::new(|| {
    HashSet::from(["pwsh", "pwsh.exe", "powershell", "powershell.exe"])
});

/// Alternative parameter-prefix chars that PowerShell accepts as equivalent
/// to ASCII hyphen-minus (U+002D): `/` (PS 5.1), en-dash, em-dash, horizontal bar.
static PS_ALT_PARAM_PREFIXES: Lazy<HashSet<char>> = Lazy::new(|| {
    HashSet::from(['/', '\u{2013}', '\u{2014}', '\u{2015}'])
});

static DOWNLOADER_NAMES: Lazy<HashSet<&'static str>> = Lazy::new(|| {
    HashSet::from(["invoke-webrequest", "iwr", "invoke-restmethod", "irm", "new-object", "start-bitstransfer"])
});

/// Cmdlets where script blocks are safe (filtering/output cmdlets).
static SAFE_SCRIPT_BLOCK_CMDLETS: Lazy<HashSet<&'static str>> = Lazy::new(|| {
    HashSet::from(["where-object", "sort-object", "select-object", "group-object", "format-table", "format-list", "format-wide", "format-custom"])
});

/// Cmdlets that accept -FilePath and execute script files.
static FILEPATH_EXECUTION_CMDLETS: Lazy<HashSet<&'static str>> = Lazy::new(|| {
    HashSet::from(["invoke-command", "start-job", "start-threadjob", "register-scheduledjob"])
});

/// Module-loading cmdlets that execute .psm1 code or download from repos.
static MODULE_LOADING_CMDLETS: Lazy<HashSet<&'static str>> = Lazy::new(|| {
    HashSet::from([
        "import-module", "ipmo", "install-module", "save-module",
        "invoke-expression", "iex",
    ])
});

/// Cmdlets that accept -FilePath and execute script files (dangerous script block cmdlets).
static DANGEROUS_SCRIPT_BLOCK_CMDLETS: Lazy<HashSet<&'static str>> = Lazy::new(|| {
    HashSet::from([
        "invoke-command", "icm", "start-job", "start-threadjob",
        "register-scheduledjob", "register-wmievent", "register-cimindicationevent",
        "invoke-expression", "iex",
    ])
});

static SCHEDULED_TASK_CMDLETS: Lazy<HashSet<&'static str>> = Lazy::new(|| {
    HashSet::from(["register-scheduledtask", "new-scheduledtask", "new-scheduledtaskaction", "set-scheduledtask"])
});

static ENV_WRITE_CMDLETS: Lazy<HashSet<&'static str>> = Lazy::new(|| {
    HashSet::from(["set-item", "si", "new-item", "ni", "remove-item", "ri", "del", "rm", "rd", "rmdir", "erase", "clear-item", "cli", "set-content", "add-content", "ac"])
});

static RUNTIME_STATE_CMDLETS: Lazy<HashSet<&'static str>> = Lazy::new(|| {
    HashSet::from(["set-alias", "sal", "new-alias", "nal", "set-variable", "sv", "new-variable", "nv"])
});

static WMI_SPAWN_CMDLETS: Lazy<HashSet<&'static str>> = Lazy::new(|| {
    HashSet::from(["invoke-wmimethod", "iwmi", "invoke-cimmethod"])
});

/// PowerShell common aliases for command name resolution.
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
    m.insert("gtz", "Get-TimeZone");
    m.insert("gcm", "Get-Command");
    m
});

// -- Helper functions ---------------------------------------------------------

/// Extracts the base executable name, handling full paths like /usr/bin/pwsh,
/// C:\Windows\...\powershell.exe, or .\pwsh.
pub fn is_powershell_executable(name: &str) -> bool {
    let lower = name.to_lowercase();
    if POWERSHELL_EXECUTABLES.contains(lower.as_str()) {
        return true;
    }
    if let Some(idx) = lower.rfind(|c| c == '/' || c == '\\') {
        return POWERSHELL_EXECUTABLES.contains(&lower[idx + 1..]);
    }
    false
}

/// Resolve a command name through COMMON_ALIASES (lowercase).
fn resolve_alias(name: &str) -> String {
    let lower = name.to_lowercase();
    if let Some(alias) = COMMON_ALIASES.get(lower.as_str()) {
        return alias.to_lowercase();
    }
    lower
}

/// Strip module qualifier: `Microsoft.PowerShell.Utility\Set-Alias` -> `set-alias`
fn strip_module_prefix(name: &str) -> String {
    let lower = name.to_lowercase();
    if let Some(idx) = lower.rfind('\\') {
        lower[idx + 1..].to_string()
    } else {
        lower
    }
}

/// Get all commands from all statements in a parsed command.
fn get_all_commands(parsed: &ParsedPowerShellCommand) -> Vec<&ParsedCommandElement> {
    let mut cmds = Vec::new();
    for stmt in &parsed.statements {
        for cmd in &stmt.commands {
            cmds.push(cmd);
        }
        if let Some(ref nested) = stmt.nested_commands {
            for cmd in nested {
                cmds.push(cmd);
            }
        }
    }
    cmds
}

/// Check if any command in the parsed result has the given canonical name.
fn has_command_named(parsed: &ParsedPowerShellCommand, target: &str) -> bool {
    let target_lower = target.to_lowercase();
    for cmd in get_all_commands(parsed) {
        let lower = cmd.name.to_lowercase();
        if lower == target_lower {
            return true;
        }
        if let Some(alias) = COMMON_ALIASES.get(lower.as_str()) {
            if alias.to_lowercase() == target_lower {
                return true;
            }
        }
    }
    false
}

/// Check if a command element has a parameter abbreviation matching the given
/// full parameter name and minimum prefix. Handles colon-bound values.
fn command_has_arg_abbreviation(cmd: &ParsedCommandElement, full_param: &str, min_prefix: &str) -> bool {
    let full_lower = full_param.to_lowercase();
    let min_lower = min_prefix.to_lowercase();
    for arg in &cmd.args {
        if arg.is_empty() { continue; }
        let first = arg.chars().next().unwrap();
        if first != '-' && first != '/' && first != '\u{2013}' && first != '\u{2014}' && first != '\u{2015}' {
            continue;
        }
        // Normalize prefix to ASCII dash
        let normalized = if first != '-' {
            format!("-{}", &arg[first.len_utf8()..])
        } else {
            arg.clone()
        };
        let lower = normalized.to_lowercase();
        // Strip colon-bound value: -comobject:Value -> -comobject
        let param_part = if let Some(ci) = lower.find(':') {
            lower[..ci].to_string()
        } else {
            lower
        };
        // Strip backtick escapes
        let clean = param_part.replace('`', "");
        if clean == full_lower || (clean.len() >= min_lower.len() && full_lower.starts_with(&clean)) {
            return true;
        }
    }
    false
}

/// Wrapper around `command_has_arg_abbreviation` that also matches alternative
/// parameter prefixes (`/`, en-dash, em-dash, horizontal-bar).
pub fn ps_exe_has_param_abbreviation(cmd: &ParsedCommandElement, full_param: &str, min_prefix: &str) -> bool {
    if command_has_arg_abbreviation(cmd, full_param, min_prefix) {
        return true;
    }
    // Normalize alternative prefixes to `-` and re-check
    let normalized_cmd = ParsedCommandElement {
        name: cmd.name.clone(),
        name_type: cmd.name_type.clone(),
        element_type: cmd.element_type.clone(),
        args: cmd.args.iter().map(|a| {
            if !a.is_empty() && PS_ALT_PARAM_PREFIXES.contains(&a.chars().next().unwrap()) {
                format!("-{}", &a[1..])
            } else {
                a.clone()
            }
        }).collect(),
        element_types: cmd.element_types.clone(),
        text: cmd.text.clone(),
        children: cmd.children.clone(),
    };
    command_has_arg_abbreviation(&normalized_cmd, full_param, min_prefix)
}

/// Derive security flags from the parsed command AST.
fn derive_security_flags(parsed: &ParsedPowerShellCommand) -> SecurityFlags {
    let mut flags = SecurityFlags::default();
    for cmd in get_all_commands(parsed) {
        // Check element types for sub-expressions, script blocks, etc.
        if let Some(ref ets) = cmd.element_types {
            for t in ets {
                match t.as_str() {
                    "SubExpression" => flags.has_sub_expressions = true,
                    "ScriptBlock" => flags.has_script_blocks = true,
                    "MemberInvocation" | "InvokeMemberExpression" => flags.has_member_invocations = true,
                    "Splatting" => flags.has_splatting = true,
                    "ExpandableString" => flags.has_expandable_strings = true,
                    _ => {}
                }
            }
        }
        // Check args for splatting, stop-parsing, assignments
        for arg in &cmd.args {
            if arg.starts_with('@') && !arg.starts_with("@{") {
                flags.has_splatting = true;
            }
            if arg == "--%" {
                flags.has_stop_parsing = true;
            }
        }
    }
    // Check for assignments in the raw text
    let assign_re = Regex::new(r"\$\w+\s*(?:[+\-*/%]|\?\?)?=").ok();
    if let Some(re) = &assign_re {
        for stmt in &parsed.statements {
            for cmd in &stmt.commands {
                if re.is_match(&cmd.text) {
                    flags.has_assignments = true;
                }
            }
        }
    }
    flags
}

/// Security flags derived from the parsed AST.
#[derive(Debug, Clone, Default)]
struct SecurityFlags {
    has_sub_expressions: bool,
    has_script_blocks: bool,
    has_member_invocations: bool,
    has_splatting: bool,
    has_assignments: bool,
    has_stop_parsing: bool,
    has_expandable_strings: bool,
}

/// Get variables by scope from the parsed command (simplified: scan args for $env:).
fn get_env_variables(parsed: &ParsedPowerShellCommand) -> Vec<String> {
    let mut vars = Vec::new();
    for cmd in get_all_commands(parsed) {
        for arg in &cmd.args {
            let lower = arg.to_lowercase();
            if lower.contains("$env:") {
                vars.push(arg.clone());
            }
        }
    }
    vars
}

// -- Individual security checks -----------------------------------------------

/// Checks if a PowerShell command uses Invoke-Expression or its alias (iex).
pub fn check_invoke_expression(parsed: &ParsedPowerShellCommand) -> PowerShellSecurityResult {
    if has_command_named(parsed, "Invoke-Expression") {
        return PowerShellSecurityResult::Ask {
            message: "Command uses Invoke-Expression which can execute arbitrary code".to_string(),
        };
    }
    PowerShellSecurityResult::Passthrough
}

/// Checks for dynamic command invocation where the command name itself is an
/// expression that cannot be statically resolved.
pub fn check_dynamic_command_name(parsed: &ParsedPowerShellCommand) -> PowerShellSecurityResult {
    for cmd in get_all_commands(parsed) {
        if cmd.element_type != "CommandAst" { continue; }
        if let Some(ref ets) = cmd.element_types {
            if let Some(name_type) = ets.first() {
                if name_type != "StringConstant" {
                    return PowerShellSecurityResult::Ask {
                        message: "Command name is a dynamic expression which cannot be statically validated".to_string(),
                    };
                }
            }
        }
    }
    PowerShellSecurityResult::Passthrough
}

/// Checks for encoded command parameters which obscure intent.
pub fn check_encoded_command(parsed: &ParsedPowerShellCommand) -> PowerShellSecurityResult {
    for cmd in get_all_commands(parsed) {
        if is_powershell_executable(&cmd.name) {
            if ps_exe_has_param_abbreviation(cmd, "-encodedcommand", "-e") {
                return PowerShellSecurityResult::Ask {
                    message: "Command uses encoded parameters which obscure intent".to_string(),
                };
            }
        }
    }
    PowerShellSecurityResult::Passthrough
}

/// Checks for PowerShell re-invocation (nested pwsh/powershell process).
pub fn check_pwsh_command_or_file(parsed: &ParsedPowerShellCommand) -> PowerShellSecurityResult {
    for cmd in get_all_commands(parsed) {
        if is_powershell_executable(&cmd.name) {
            return PowerShellSecurityResult::Ask {
                message: "Command spawns a nested PowerShell process which cannot be validated".to_string(),
            };
        }
    }
    PowerShellSecurityResult::Passthrough
}

/// Checks for download cradle patterns - common malware techniques
/// that download and execute remote code.
pub fn check_download_cradles(parsed: &ParsedPowerShellCommand) -> PowerShellSecurityResult {
    // Per-statement: piped cradle (IWR ... | IEX)
    for stmt in &parsed.statements {
        if stmt.commands.len() < 2 { continue; }
        let has_downloader = stmt.commands.iter().any(|c| DOWNLOADER_NAMES.contains(&c.name.to_lowercase().as_str()));
        let has_iex = stmt.commands.iter().any(|c| {
            let lower = c.name.to_lowercase();
            lower == "invoke-expression" || lower == "iex"
        });
        if has_downloader && has_iex {
            return PowerShellSecurityResult::Ask {
                message: "Command downloads and executes remote code".to_string(),
            };
        }
    }
    // Cross-statement: split cradle
    let all = get_all_commands(parsed);
    let has_downloader = all.iter().any(|c| DOWNLOADER_NAMES.contains(&c.name.to_lowercase().as_str()));
    let has_iex = all.iter().any(|c| {
        let lower = c.name.to_lowercase();
        lower == "invoke-expression" || lower == "iex"
    });
    if has_downloader && has_iex {
        return PowerShellSecurityResult::Ask {
            message: "Command downloads and executes remote code".to_string(),
        };
    }
    PowerShellSecurityResult::Passthrough
}

/// Checks for standalone download utilities - LOLBAS tools commonly used to fetch payloads.
pub fn check_download_utilities(parsed: &ParsedPowerShellCommand) -> PowerShellSecurityResult {
    for cmd in get_all_commands(parsed) {
        let lower = cmd.name.to_lowercase();
        if lower == "start-bitstransfer" {
            return PowerShellSecurityResult::Ask {
                message: "Command downloads files via BITS transfer".to_string(),
            };
        }
        if lower == "certutil" || lower == "certutil.exe" {
            let has_urlcache = cmd.args.iter().any(|a| {
                let la = a.to_lowercase();
                la == "-urlcache" || la == "/urlcache"
            });
            if has_urlcache {
                return PowerShellSecurityResult::Ask {
                    message: "Command uses certutil to download from a URL".to_string(),
                };
            }
        }
        if lower == "bitsadmin" || lower == "bitsadmin.exe" {
            if cmd.args.iter().any(|a| a.to_lowercase() == "/transfer") {
                return PowerShellSecurityResult::Ask {
                    message: "Command downloads files via BITS transfer".to_string(),
                };
            }
        }
    }
    PowerShellSecurityResult::Passthrough
}

/// Checks for Add-Type usage which compiles and loads .NET code at runtime.
pub fn check_add_type(parsed: &ParsedPowerShellCommand) -> PowerShellSecurityResult {
    if has_command_named(parsed, "Add-Type") {
        return PowerShellSecurityResult::Ask {
            message: "Command compiles and loads .NET code".to_string(),
        };
    }
    PowerShellSecurityResult::Passthrough
}

/// Checks for New-Object -ComObject. COM objects have their own execution/download capabilities.
pub fn check_com_object(parsed: &ParsedPowerShellCommand) -> PowerShellSecurityResult {
    for cmd in get_all_commands(parsed) {
        if cmd.name.to_lowercase() != "new-object" { continue; }
        if ps_exe_has_param_abbreviation(cmd, "-comobject", "-com") {
            return PowerShellSecurityResult::Ask {
                message: "Command instantiates a COM object which may have execution capabilities".to_string(),
            };
        }
        // Check -TypeName for CLM violations
        let mut type_name: Option<String> = None;
        for (i, arg) in cmd.args.iter().enumerate() {
            let lower = arg.to_lowercase();
            // Colon-bound: -TypeName:Foo.Bar
            if lower.starts_with('-') && lower.contains(':') {
                if let Some(ci) = arg.find(':') {
                    let param_part = lower[..ci].to_string();
                    if "-typename".starts_with(&param_part) {
                        type_name = Some(arg[ci + 1..].to_string());
                        break;
                    }
                }
            }
            // Space-separated: -TypeName Foo.Bar
            if lower.starts_with('-') && "-typename".starts_with(&lower) {
                if let Some(val) = cmd.args.get(i + 1) {
                    type_name = Some(val.clone());
                    break;
                }
            }
        }
        // Positional-0 binds to -TypeName
        if type_name.is_none() {
            let value_params: HashSet<&str> = ["-argumentlist", "-comobject", "-property"].into_iter().collect();
            let switch_params: HashSet<&str> = ["-strict"].into_iter().collect();
            let mut i = 0;
            while i < cmd.args.len() {
                let a = &cmd.args[i];
                if a.starts_with('-') {
                    let lower = a.to_lowercase();
                    if lower.starts_with('-') && "-typename".starts_with(&lower) {
                        i += 1; // skip value
                        i += 1;
                        continue;
                    }
                    if lower.contains(':') { i += 1; continue; }
                    if switch_params.contains(lower.as_str()) { i += 1; continue; }
                    if value_params.contains(lower.as_str()) { i += 2; continue; }
                    i += 1;
                    continue;
                }
                type_name = Some(a.clone());
                break;
            }
        }
        if let Some(ref tn) = type_name {
            if !is_clm_allowed_type(tn) {
                return PowerShellSecurityResult::Ask {
                    message: format!("New-Object instantiates .NET type '{}' outside the ConstrainedLanguage allowlist", tn),
                };
            }
        }
    }
    PowerShellSecurityResult::Passthrough
}

/// Checks for DANGEROUS_SCRIPT_BLOCK_CMDLETS invoked with -FilePath.
pub fn check_dangerous_file_path_execution(parsed: &ParsedPowerShellCommand) -> PowerShellSecurityResult {
    for cmd in get_all_commands(parsed) {
        let lower = cmd.name.to_lowercase();
        let resolved = resolve_alias(&lower);
        if !FILEPATH_EXECUTION_CMDLETS.contains(resolved.as_str()) { continue; }
        if ps_exe_has_param_abbreviation(cmd, "-filepath", "-f")
            || ps_exe_has_param_abbreviation(cmd, "-literalpath", "-l")
        {
            return PowerShellSecurityResult::Ask {
                message: format!("{} -FilePath executes an arbitrary script file", cmd.name),
            };
        }
        // Positional binding: any non-dash StringConstant is a potential -FilePath
        for (i, arg) in cmd.args.iter().enumerate() {
            let arg_type = cmd.element_types.as_ref().and_then(|ets| ets.get(i + 1));
            if arg_type == Some(&"StringConstant".to_string()) && !arg.starts_with('-') {
                return PowerShellSecurityResult::Ask {
                    message: format!("{} with positional string argument binds to -FilePath and executes a script file", cmd.name),
                };
            }
        }
    }
    PowerShellSecurityResult::Passthrough
}

/// Checks for ForEach-Object -MemberName. Invokes a method by string name on
/// every piped object - semantically equivalent to `| % { $_.Method() }`.
pub fn check_for_each_member_name(parsed: &ParsedPowerShellCommand) -> PowerShellSecurityResult {
    for cmd in get_all_commands(parsed) {
        let lower = cmd.name.to_lowercase();
        let resolved = resolve_alias(&lower);
        if resolved != "foreach-object" { continue; }
        if ps_exe_has_param_abbreviation(cmd, "-membername", "-m") {
            return PowerShellSecurityResult::Ask {
                message: "ForEach-Object -MemberName invokes methods by string name which cannot be validated".to_string(),
            };
        }
        // Positional string arg binds to -MemberName
        for (i, arg) in cmd.args.iter().enumerate() {
            let arg_type = cmd.element_types.as_ref().and_then(|ets| ets.get(i + 1));
            if arg_type == Some(&"StringConstant".to_string()) && !arg.starts_with('-') {
                return PowerShellSecurityResult::Ask {
                    message: "ForEach-Object with positional string argument binds to -MemberName and invokes methods by name".to_string(),
                };
            }
        }
    }
    PowerShellSecurityResult::Passthrough
}

/// Checks for dangerous Start-Process patterns.
pub fn check_start_process(parsed: &ParsedPowerShellCommand) -> PowerShellSecurityResult {
    for cmd in get_all_commands(parsed) {
        let lower = cmd.name.to_lowercase();
        if lower != "start-process" && lower != "saps" && lower != "start" { continue; }
        // Vector 1: -Verb RunAs
        if ps_exe_has_param_abbreviation(cmd, "-verb", "-v") {
            if cmd.args.iter().any(|a| a.to_lowercase() == "runas") {
                return PowerShellSecurityResult::Ask {
                    message: "Command requests elevated privileges".to_string(),
                };
            }
        }
        // Colon syntax: -Verb:RunAs
        if let Some(ref children) = cmd.children {
            for (i, arg) in cmd.args.iter().enumerate() {
                let clean = arg.replace('`', "");
                let verb_colon_re = Regex::new(r"(?i)^[-\u{2013}\u{2014}\u{2015}/]v[a-z]*:").ok();
                if let Some(re) = &verb_colon_re {
                    if re.is_match(&clean) {
                        if let Some(kids) = children.get(i) {
                            for child in kids {
                                let normalized = child.text.replace(|c: char| "'\"` \t".contains(c), "").to_lowercase();
                                if normalized == "runas" {
                                    return PowerShellSecurityResult::Ask {
                                        message: "Command requests elevated privileges".to_string(),
                                    };
                                }
                            }
                        }
                    }
                }
            }
        }
        // Regex fallback for -Verb:RunAs
        let verb_runas_re = Regex::new(r"(?i)^[-\u{2013}\u{2014}\u{2015}/]v[a-z]*:['\"` ]*runas['\"` ]*$").ok();
        if let Some(re) = &verb_runas_re {
            if cmd.args.iter().any(|a| re.is_match(&a.replace('`', ""))) {
                return PowerShellSecurityResult::Ask {
                    message: "Command requests elevated privileges".to_string(),
                };
            }
        }
        // Vector 2: Start-Process targeting a PowerShell executable
        for arg in &cmd.args {
            let stripped = arg.trim_matches(|c| c == '\'' || c == '"');
            if is_powershell_executable(stripped) {
                return PowerShellSecurityResult::Ask {
                    message: "Start-Process launches a nested PowerShell process which cannot be validated".to_string(),
                };
            }
        }
    }
    PowerShellSecurityResult::Passthrough
}

/// Checks for script block injection patterns where script blocks appear in
/// suspicious contexts that could execute arbitrary code.
pub fn check_script_block_injection(parsed: &ParsedPowerShellCommand) -> PowerShellSecurityResult {
    let security = derive_security_flags(parsed);
    if !security.has_script_blocks { return PowerShellSecurityResult::Passthrough; }
    for cmd in get_all_commands(parsed) {
        let lower = cmd.name.to_lowercase();
        if DANGEROUS_SCRIPT_BLOCK_CMDLETS.contains(lower.as_str()) {
            return PowerShellSecurityResult::Ask {
                message: "Command contains script block with dangerous cmdlet that may execute arbitrary code".to_string(),
            };
        }
        let resolved = resolve_alias(&lower);
        if DANGEROUS_SCRIPT_BLOCK_CMDLETS.contains(resolved.as_str()) {
            return PowerShellSecurityResult::Ask {
                message: "Command contains script block with dangerous cmdlet that may execute arbitrary code".to_string(),
            };
        }
    }
    // Check if all commands are safe script block consumers
    let all_safe = get_all_commands(parsed).iter().all(|cmd| {
        let lower = cmd.name.to_lowercase();
        if SAFE_SCRIPT_BLOCK_CMDLETS.contains(lower.as_str()) { return true; }
        let resolved = resolve_alias(&lower);
        SAFE_SCRIPT_BLOCK_CMDLETS.contains(resolved.as_str())
    });
    if all_safe { return PowerShellSecurityResult::Passthrough; }
    PowerShellSecurityResult::Ask {
        message: "Command contains script block that may execute arbitrary code".to_string(),
    }
}

/// AST-only check: Detects subexpressions $() which can hide command execution.
pub fn check_sub_expressions(parsed: &ParsedPowerShellCommand) -> PowerShellSecurityResult {
    if derive_security_flags(parsed).has_sub_expressions {
        return PowerShellSecurityResult::Ask {
            message: "Command contains subexpressions $()".to_string(),
        };
    }
    PowerShellSecurityResult::Passthrough
}

/// AST-only check: Detects expandable strings with embedded expressions.
pub fn check_expandable_strings(parsed: &ParsedPowerShellCommand) -> PowerShellSecurityResult {
    if derive_security_flags(parsed).has_expandable_strings {
        return PowerShellSecurityResult::Ask {
            message: "Command contains expandable strings with embedded expressions".to_string(),
        };
    }
    PowerShellSecurityResult::Passthrough
}

/// AST-only check: Detects splatting (@variable) which can obscure arguments.
pub fn check_splatting(parsed: &ParsedPowerShellCommand) -> PowerShellSecurityResult {
    if derive_security_flags(parsed).has_splatting {
        return PowerShellSecurityResult::Ask {
            message: "Command uses splatting (@variable)".to_string(),
        };
    }
    PowerShellSecurityResult::Passthrough
}

/// AST-only check: Detects stop-parsing token (--%) which prevents further parsing.
pub fn check_stop_parsing(parsed: &ParsedPowerShellCommand) -> PowerShellSecurityResult {
    if derive_security_flags(parsed).has_stop_parsing {
        return PowerShellSecurityResult::Ask {
            message: "Command uses stop-parsing token (--%)".to_string(),
        };
    }
    PowerShellSecurityResult::Passthrough
}

/// AST-only check: Detects .NET method invocations which can access system APIs.
pub fn check_member_invocations(parsed: &ParsedPowerShellCommand) -> PowerShellSecurityResult {
    if derive_security_flags(parsed).has_member_invocations {
        return PowerShellSecurityResult::Ask {
            message: "Command invokes .NET methods".to_string(),
        };
    }
    PowerShellSecurityResult::Passthrough
}

/// AST-only check: type literals outside Microsoft's ConstrainedLanguage allowlist.
pub fn check_type_literals(parsed: &ParsedPowerShellCommand) -> PowerShellSecurityResult {
    // Check type_literals field if present
    if let Some(ref type_literals) = parsed.type_literals {
        for t in type_literals {
            if !is_clm_allowed_type(t) {
                return PowerShellSecurityResult::Ask {
                    message: format!("Command uses .NET type [{}] outside the ConstrainedLanguage allowlist", t),
                };
            }
        }
    }
    PowerShellSecurityResult::Passthrough
}

/// Invoke-Item (alias ii) opens a file with its default handler (ShellExecute).
pub fn check_invoke_item(parsed: &ParsedPowerShellCommand) -> PowerShellSecurityResult {
    for cmd in get_all_commands(parsed) {
        let lower = cmd.name.to_lowercase();
        if lower == "invoke-item" || lower == "ii" {
            return PowerShellSecurityResult::Ask {
                message: "Invoke-Item opens files with the default handler (ShellExecute). On executable files this runs arbitrary code.".to_string(),
            };
        }
    }
    PowerShellSecurityResult::Passthrough
}

/// Scheduled-task persistence primitives.
pub fn check_scheduled_task(parsed: &ParsedPowerShellCommand) -> PowerShellSecurityResult {
    for cmd in get_all_commands(parsed) {
        let lower = cmd.name.to_lowercase();
        if SCHEDULED_TASK_CMDLETS.contains(lower.as_str()) {
            return PowerShellSecurityResult::Ask {
                message: format!("{} creates or modifies a scheduled task (persistence primitive)", cmd.name),
            };
        }
        if lower == "schtasks" || lower == "schtasks.exe" {
            if cmd.args.iter().any(|a| {
                let la = a.to_lowercase();
                la == "/create" || la == "/change" || la == "-create" || la == "-change"
            }) {
                return PowerShellSecurityResult::Ask {
                    message: "schtasks with create/change modifies scheduled tasks (persistence primitive)".to_string(),
                };
            }
        }
    }
    PowerShellSecurityResult::Passthrough
}

/// AST-only check: Detects environment variable manipulation.
pub fn check_env_var_manipulation(parsed: &ParsedPowerShellCommand) -> PowerShellSecurityResult {
    let env_vars = get_env_variables(parsed);
    if env_vars.is_empty() { return PowerShellSecurityResult::Passthrough; }
    for cmd in get_all_commands(parsed) {
        if ENV_WRITE_CMDLETS.contains(&cmd.name.to_lowercase().as_str()) {
            return PowerShellSecurityResult::Ask {
                message: "Command modifies environment variables".to_string(),
            };
        }
    }
    if derive_security_flags(parsed).has_assignments && !env_vars.is_empty() {
        return PowerShellSecurityResult::Ask {
            message: "Command modifies environment variables".to_string(),
        };
    }
    PowerShellSecurityResult::Passthrough
}

/// Module-loading cmdlets execute .psm1 code or download from repos.
pub fn check_module_loading(parsed: &ParsedPowerShellCommand) -> PowerShellSecurityResult {
    for cmd in get_all_commands(parsed) {
        let lower = strip_module_prefix(&cmd.name);
        if MODULE_LOADING_CMDLETS.contains(lower.as_str()) {
            return PowerShellSecurityResult::Ask {
                message: "Command loads, installs, or downloads a PowerShell module or script, which can execute arbitrary code".to_string(),
            };
        }
    }
    PowerShellSecurityResult::Passthrough
}

/// Set-Alias/New-Alias can hijack future command resolution.
pub fn check_runtime_state_manipulation(parsed: &ParsedPowerShellCommand) -> PowerShellSecurityResult {
    for cmd in get_all_commands(parsed) {
        let lower = strip_module_prefix(&cmd.name);
        if RUNTIME_STATE_CMDLETS.contains(lower.as_str()) {
            return PowerShellSecurityResult::Ask {
                message: "Command creates or modifies an alias or variable that can affect future command resolution".to_string(),
            };
        }
    }
    PowerShellSecurityResult::Passthrough
}

/// WMI/CIM method invocation can spawn processes.
pub fn check_wmi_process_spawn(parsed: &ParsedPowerShellCommand) -> PowerShellSecurityResult {
    for cmd in get_all_commands(parsed) {
        let lower = cmd.name.to_lowercase();
        if WMI_SPAWN_CMDLETS.contains(lower.as_str()) {
            return PowerShellSecurityResult::Ask {
                message: "Command invokes a WMI/CIM method which can spawn processes or access remote systems".to_string(),
            };
        }
    }
    PowerShellSecurityResult::Passthrough
}

// -- Main entry point --------------------------------------------------------

/// Main entry point for PowerShell security validation.
/// If the AST parse failed (parsed.valid == false), returns `Ask` as a safe default.
pub fn powershell_command_is_safe(
    _command: &str,
    parsed: &ParsedPowerShellCommand,
) -> PowerShellSecurityResult {
    if !parsed.valid {
        return PowerShellSecurityResult::Ask {
            message: "Could not parse command for security analysis".to_string(),
        };
    }

    let validators: Vec<fn(&ParsedPowerShellCommand) -> PowerShellSecurityResult> = vec![
        check_invoke_expression,
        check_dynamic_command_name,
        check_encoded_command,
        check_pwsh_command_or_file,
        check_download_cradles,
        check_download_utilities,
        check_add_type,
        check_com_object,
        check_dangerous_file_path_execution,
        check_invoke_item,
        check_scheduled_task,
        check_for_each_member_name,
        check_start_process,
        check_script_block_injection,
        check_sub_expressions,
        check_expandable_strings,
        check_splatting,
        check_stop_parsing,
        check_member_invocations,
        check_type_literals,
        check_env_var_manipulation,
        check_module_loading,
        check_runtime_state_manipulation,
        check_wmi_process_spawn,
    ];

    for validator in validators {
        let result = validator(parsed);
        if matches!(result, PowerShellSecurityResult::Ask { .. }) {
            return result;
        }
    }

    PowerShellSecurityResult::Passthrough
}
