//! PowerShell permission mode validation.
//!
//! Checks if commands should be auto-allowed based on the current permission mode.
//! In acceptEdits mode, filesystem-modifying PowerShell cmdlets are auto-allowed.
//! Follows the same patterns as BashTool/modeValidation.ts.

use once_cell::sync::Lazy;
use regex::Regex;
use std::collections::HashSet;

use super::readOnlyValidation::{
    arg_leaks_value, is_allowlisted_command, is_allowlisted_pipeline_tail,
    is_cwd_changing_cmdlet, is_safe_output_command, resolve_to_canonical,
};

static ACCEPT_EDITS_ALLOWED_CMDLETS: Lazy<HashSet<&'static str>> = Lazy::new(|| {
    HashSet::from(["set-content", "add-content", "remove-item", "clear-content"])
});

/// New-Item -ItemType values that create filesystem links.
static LINK_ITEM_TYPES: Lazy<HashSet<&'static str>> =
    Lazy::new(|| HashSet::from(["symboliclink", "junction", "hardlink"]));

static COLON_EXPR_RE: Lazy<Regex> = Lazy::new(|| Regex::new(r"[$(@{\[]").unwrap());

fn is_accept_edits_allowed_cmdlet(name: &str) -> bool {
    let canonical = resolve_to_canonical(name);
    ACCEPT_EDITS_ALLOWED_CMDLETS.contains(canonical.as_str())
}

fn is_item_type_param_abbrev(p: &str) -> bool {
    p.len() >= 3 && ("-itemtype".starts_with(p) || "-type".starts_with(p))
}

/// Detects New-Item creating a filesystem link (-ItemType SymbolicLink / Junction / HardLink).
pub fn is_symlink_creating_command(cmd: &ParsedCommandElement) -> bool {
    let canonical = resolve_to_canonical(&cmd.name);
    if canonical != "new-item" { return false; }
    for (i, raw) in cmd.args.iter().enumerate() {
        if raw.is_empty() { continue; }
        let first = raw.chars().next().unwrap();
        let normalized = if first == '\u{2013}' || first == '\u{2014}' || first == '\u{2015}' || first == '/' {
            format!("-{}", &raw[1..])
        } else { raw.clone() };
        let lower = normalized.to_lowercase();
        let colon_idx = lower[1..].find(':').map(|c| c + 1);
        let param = (if let Some(ci) = colon_idx { &lower[..ci] } else { &lower })
            .replace('`', "");
        if !is_item_type_param_abbrev(&param) { continue; }
        let raw_val = if let Some(ci) = colon_idx {
            lower[ci + 1..].to_string()
        } else if i + 1 < cmd.args.len() {
            cmd.args[i + 1].to_lowercase()
        } else { String::new() };
        let val = raw_val.replace('`', "").trim_matches(|c| c == '\'' || c == '"');
        if LINK_ITEM_TYPES.contains(val) { return true; }
    }
    false
}

// ── Types ──────────────────────────────────────────────────────────────

#[derive(Debug, Clone, PartialEq, Eq)]
pub enum ModePermissionResult { Allow, Passthrough { message: String } }

/// Parsed command element from PowerShell AST.
#[derive(Debug, Clone)]
pub struct ParsedCommandElement {
    pub name: String, pub name_type: String, pub element_type: String,
    pub args: Vec<String>, pub element_types: Option<Vec<String>>,
    pub text: String, pub children: Option<Vec<CommandChild>>,
}

#[derive(Debug, Clone)]
pub struct CommandChild { pub child_type: String, pub text: String }

#[derive(Debug, Clone)]
pub struct PipelineSegment {
    pub commands: Vec<ParsedCommandElement>,
    pub nested_commands: Option<Vec<ParsedCommandElement>>,
    pub redirections: Option<Vec<Redirection>>,
}

#[derive(Debug, Clone)]
pub struct Redirection { pub target: Option<String>, pub is_merging: bool }

#[derive(Debug, Clone)]
pub struct ToolPermissionContext { pub mode: String }

#[derive(Debug, Clone)]
pub struct ParsedPowerShellCommand {
    pub valid: bool,
    pub statements: Vec<ParsedStatement>,
    /// .NET type literals found in the AST (e.g., "[System.Diagnostics.Process]").
    /// Used by powershellSecurity::check_type_literals for CLM validation.
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub type_literals: Option<Vec<String>>,
}

#[derive(Debug, Clone)]
pub struct ParsedStatement {
    pub commands: Vec<ParsedCommandElement>,
    pub nested_commands: Option<Vec<ParsedCommandElement>>,
    pub redirections: Option<Vec<Redirection>>,
    pub statement_type: Option<String>,
}

#[derive(Debug, Clone, Default)]
pub struct SecurityFlags {
    pub has_sub_expressions: bool, pub has_script_blocks: bool,
    pub has_member_invocations: bool, pub has_splatting: bool,
    pub has_assignments: bool, pub has_stop_parsing: bool,
    pub has_expandable_strings: bool,
}

pub fn derive_security_flags(parsed: &ParsedPowerShellCommand) -> SecurityFlags {
    let mut flags = SecurityFlags::default();
    for stmt in &parsed.statements {
        for cmd in &stmt.commands {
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
            // Check for assignments in the raw text
            let assign_re = Regex::new(r"\$\w+\s*(?:[+\-*/%]|\?\?)?=").ok();
            if let Some(re) = &assign_re {
                if re.is_match(&cmd.text) {
                    flags.has_assignments = true;
                }
            }
        }
        if let Some(ref nested) = stmt.nested_commands {
            for cmd in nested {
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
            }
        }
    }
    flags
}

pub fn get_pipeline_segments(parsed: &ParsedPowerShellCommand) -> Vec<PipelineSegment> {
    // Each statement maps to a pipeline segment
    parsed.statements.iter().map(|stmt| PipelineSegment {
        commands: stmt.commands.clone(),
        nested_commands: stmt.nested_commands.clone(),
        redirections: stmt.redirections.clone(),
    }).collect()
}

// ── Main validation ────────────────────────────────────────────────────

fn passthrough(msg: impl Into<String>) -> ModePermissionResult {
    ModePermissionResult::Passthrough { message: msg.into() }
}

/// Checks if commands should be handled differently based on the current permission mode.
pub fn check_permission_mode(
    input: &str, parsed: &ParsedPowerShellCommand, ctx: &ToolPermissionContext,
) -> ModePermissionResult {
    if ctx.mode == "bypassPermissions" || ctx.mode == "dontAsk" {
        return passthrough("Mode is handled in main permission flow");
    }
    if ctx.mode != "acceptEdits" { return passthrough("No mode-specific validation required"); }
    if !parsed.valid { return passthrough("Cannot validate mode for unparsed command"); }

    let sf = derive_security_flags(parsed);
    if sf.has_sub_expressions || sf.has_script_blocks || sf.has_member_invocations
        || sf.has_splatting || sf.has_assignments || sf.has_stop_parsing || sf.has_expandable_strings
    {
        return passthrough("Command contains subexpressions/script blocks/member invocations requiring approval");
    }

    let segments = get_pipeline_segments(parsed);
    if segments.is_empty() { return passthrough("No commands found to validate for acceptEdits mode"); }

    // Compound cwd desync guard
    let total: usize = segments.iter().map(|s| s.commands.len()).sum();
    if total > 1 {
        let (mut cd, mut sym, mut wr) = (false, false, false);
        for seg in &segments {
            for cmd in &seg.commands {
                if cmd.element_type != "CommandAst" { continue; }
                if is_cwd_changing_cmdlet(&cmd.name) { cd = true; }
                if is_symlink_creating_command(cmd) { sym = true; }
                if is_accept_edits_allowed_cmdlet(&cmd.name) { wr = true; }
            }
        }
        if cd && wr {
            return passthrough("Compound command contains cd with write -- path validation uses stale cwd");
        }
        if sym {
            return passthrough("Compound command creates filesystem link -- path validation cannot follow just-created links");
        }
    }

    for segment in &segments {
        for cmd in &segment.commands {
            if cmd.element_type != "CommandAst" {
                return passthrough(format!("Pipeline expression source ({}) cannot be statically validated", cmd.element_type));
            }
            if cmd.name_type == "application" {
                return passthrough(format!("Command '{}' resolved from path-like name, requires approval", cmd.name));
            }
            if let Some(ref ets) = cmd.element_types {
                for (i, t) in ets.iter().skip(1).enumerate() {
                    if t != "StringConstant" && t != "Parameter" {
                        return passthrough(format!("Arg has unvalidatable type ({})", t));
                    }
                    if t == "Parameter" {
                        let arg = cmd.args.get(i).map(|s| s.as_str()).unwrap_or("");
                        if let Some(ci) = arg.find(':') {
                            if ci > 0 && COLON_EXPR_RE.is_match(&arg[ci + 1..]) {
                                return passthrough("Colon-bound parameter contains unvalidatable expression");
                            }
                        }
                    }
                }
            }
            if is_safe_output_command(&cmd.name) || is_allowlisted_pipeline_tail(cmd, input) { continue; }
            if !is_accept_edits_allowed_cmdlet(&cmd.name) {
                return passthrough(format!("No mode-specific handling for '{}' in acceptEdits", cmd.name));
            }
            if arg_leaks_value(&cmd.name, Some(cmd)) {
                return passthrough(format!("Args in '{}' cannot be statically validated in acceptEdits", cmd.name));
            }
        }
        if let Some(ref nested) = segment.nested_commands {
            for cmd in nested {
                if cmd.element_type != "CommandAst" {
                    return passthrough(format!("Nested expression ({}) cannot be validated", cmd.element_type));
                }
                if cmd.name_type == "application" {
                    return passthrough(format!("Nested cmd '{}' from path-like name, requires approval", cmd.name));
                }
                if is_safe_output_command(&cmd.name) || is_allowlisted_pipeline_tail(cmd, input) { continue; }
                if !is_accept_edits_allowed_cmdlet(&cmd.name) {
                    return passthrough(format!("No mode-specific handling for '{}' in acceptEdits", cmd.name));
                }
                if arg_leaks_value(&cmd.name, Some(cmd)) {
                    return passthrough(format!("Nested args in '{}' cannot be validated in acceptEdits", cmd.name));
                }
            }
        }
    }
    ModePermissionResult::Allow
}
