//! Core types for the bash security module.
//!
//! Translated from the TypeScript reference implementation in
//! ast.ts, ParsedCommand.ts, registry.rs, and treeSitterAnalysis.ts.
//! These types support AST-based bash command analysis with a fail-closed
//! design: any construct not explicitly allowlisted causes the command to be
//! classified as too-complex, routing it through the permission prompt flow.

use std::collections::HashSet;

use serde::{Deserialize, Serialize};

// ---------------------------------------------------------------------------
// Constants
// ---------------------------------------------------------------------------

/// Placeholder inserted in outer argv when a `$()` command substitution is
/// recursively extracted. The actual `$()` output is runtime-determined;
/// inner commands are checked against permission rules separately.
pub const CMDSUB_PLACEHOLDER: &str = "__CMDSUB_OUTPUT__";

/// Placeholder for `$VAR` references to variables assigned earlier in the
/// same command via `VAR=val`. Since the assignment was tracked, the value
/// is either a static literal or `CMDSUB_PLACEHOLDER`.
pub const VAR_PLACEHOLDER: &str = "__TRACKED_VAR__";

/// Maximum command length accepted by the security parser.
/// Commands exceeding this are classified as too-complex without parsing.
pub const MAX_COMMAND_LENGTH: usize = 10000;

/// Operators that separate independent commands in a list (&&, ||, ;, ;;, |).
pub const COMMAND_LIST_SEPARATORS: &[&str] = &["&&", "||", ";", ";;", "|"];

/// All control operators supported by the security parser. Extends
/// `COMMAND_LIST_SEPARATORS` with redirection operators.
pub const ALL_SUPPORTED_CONTROL_OPERATORS: &[&str] = &["&&", "||", ";", ";;", "|", ">&", ">", ">>"];

// ---------------------------------------------------------------------------
// Redirect
// ---------------------------------------------------------------------------

/// Redirect operation kind.
#[derive(Debug, Clone, PartialEq, Eq, Hash, Serialize, Deserialize)]
pub enum RedirectOp {
    /// `>`  write (truncate)
    Write,
    /// `>>` append
    Append,
    /// `<`  read
    Read,
    /// `<<` heredoc
    Heredoc,
    /// `>&` duplicate output fd
    DupOut,
    /// `>|` force overwrite noclobber
    ForceWrite,
    /// `<&` duplicate input fd
    DupIn,
    /// `&>` redirect both stdout+stderr
    BothWrite,
    /// `&>>` append both stdout+stderr
    BothAppend,
    /// `<<<` here-string
    HereString,
}

/// A single redirect attached to a command.
#[derive(Debug, Clone, Serialize, Deserialize)]
pub struct Redirect {
    pub op: RedirectOp,
    pub target: String,
    pub fd: Option<u32>,
}

// ---------------------------------------------------------------------------
// SimpleCommand
// ---------------------------------------------------------------------------

/// A leading `VAR=val` assignment preceding a command.
#[derive(Debug, Clone, Serialize, Deserialize)]
pub struct EnvVar {
    pub name: String,
    pub value: String,
}

/// A single simple command extracted from a bash command string.
/// `argv[0]` is the command name; remaining entries are arguments with
/// quotes already resolved.
#[derive(Debug, Clone, Serialize, Deserialize)]
pub struct SimpleCommand {
    pub argv: Vec<String>,
    pub env_vars: Vec<EnvVar>,
    pub redirects: Vec<Redirect>,
    /// Original source span for UI display.
    pub text: String,
}

// ---------------------------------------------------------------------------
// ParseForSecurityResult
// ---------------------------------------------------------------------------

/// Result of parsing a command string for security analysis.
/// Fail-closed: `TooComplex` means the parser could not produce trustworthy
/// argv, so the caller must ask the user for confirmation.
#[derive(Debug, Clone)]
pub enum ParseForSecurityResult {
    /// All simple commands extracted successfully.
    Simple { commands: Vec<SimpleCommand> },
    /// Command is too complex to extract trustworthy argv.
    TooComplex {
        reason: String,
        node_type: Option<String>,
    },
    /// The tree-sitter parser is not available.
    ParseUnavailable,
}

// ---------------------------------------------------------------------------
// SemanticCheckResult
// ---------------------------------------------------------------------------

/// Outcome of post-argv semantic checks. Run after `ParseForSecurityResult`
/// returns `Simple` to catch commands that tokenize fine but are dangerous
/// by name or argument content.
#[derive(Debug, Clone)]
pub enum SemanticCheckResult {
    Ok,
    NotOk { reason: String },
}

// ---------------------------------------------------------------------------
// OutputRedirection
// ---------------------------------------------------------------------------

/// An output redirection extracted from a pipe segment.
#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize)]
pub struct OutputRedirection {
    pub target: String,
    pub operator: OutputRedirectionOp,
}

/// Operator for output redirections (subset of `RedirectOp` used by
/// pipe-command handling).
#[derive(Debug, Clone, PartialEq, Eq, Hash, Serialize, Deserialize)]
pub enum OutputRedirectionOp {
    /// `>` write (truncate)
    Write,
    /// `>>` append
    Append,
}

// ---------------------------------------------------------------------------
// CommandSpec / Argument / Option  (registry types)
// ---------------------------------------------------------------------------

/// Specification for a command, loaded from the autocomplete spec registry.
#[derive(Debug, Clone, Serialize, Deserialize)]
pub struct CommandSpec {
    pub name: String,
    pub description: Option<String>,
    pub subcommands: Option<Vec<CommandSpec>>,
    pub args: Option<Vec<Argument>>,
    pub options: Option<Vec<CommandOption>>,
}

/// A positional argument specification within a `CommandSpec`.
#[derive(Debug, Clone, Serialize, Deserialize)]
pub struct Argument {
    pub name: Option<String>,
    pub description: Option<String>,
    /// If true, this argument is flagged as dangerous (e.g. eval argument).
    pub is_dangerous: Option<bool>,
    /// If true, this argument repeats infinitely (e.g. `echo hello world`).
    pub is_variadic: Option<bool>,
    pub is_optional: Option<bool>,
    /// If true, this argument is itself a command (e.g. `timeout 5 cmd`).
    pub is_command: Option<bool>,
    /// Module arg like `python -m <module>`. `Some(true)` means it is a
    /// module arg with no specific module name; `Some(name)` means the
    /// module name is known.
    pub is_module: Option<ModuleArg>,
    /// If true, this argument is a script file (e.g. `node script.js`).
    pub is_script: Option<bool>,
}

/// The `is_module` field can be a boolean or a string in the TS spec.
/// In Rust we model it as an enum.
#[derive(Debug, Clone, Serialize, Deserialize)]
pub enum ModuleArg {
    /// Boolean `true` — it is a module arg, no specific name.
    Flag,
    /// String value — the specific module name.
    Name(String),
}

/// A named option (flag) specification within a `CommandSpec`.
#[derive(Debug, Clone, Serialize, Deserialize)]
pub struct CommandOption {
    /// One or more names for this option (e.g. `["-h", "--help"]`).
    pub name: Vec<String>,
    pub description: Option<String>,
    pub args: Option<Vec<Argument>>,
    pub is_required: Option<bool>,
}

// ---------------------------------------------------------------------------
// QuoteContext
// ---------------------------------------------------------------------------

/// Quote-related views of the command text, used for security analysis.
#[derive(Debug, Clone, Serialize, Deserialize)]
pub struct QuoteContext {
    /// Command text with single-quoted content removed; double-quoted
    /// content preserved (only the `"` delimiters are stripped).
    pub with_double_quotes: String,
    /// Command text with all quoted content removed.
    pub fully_unquoted: String,
    /// Like `fully_unquoted` but preserves quote delimiter characters
    /// (`'` and `"`).
    pub unquoted_keep_quote_chars: String,
}

// ---------------------------------------------------------------------------
// CompoundStructure
// ---------------------------------------------------------------------------

/// Structural information about compound commands (&&, ||, pipelines,
/// subshells, command groups).
#[derive(Debug, Clone, Serialize, Deserialize)]
pub struct CompoundStructure {
    pub has_compound_operators: bool,
    pub has_pipeline: bool,
    pub has_subshell: bool,
    pub has_command_group: bool,
    /// Top-level compound operator types found (e.g. `["&&", "||"]`).
    pub operators: Vec<String>,
    /// Individual command segments split by compound operators.
    pub segments: Vec<String>,
}

// ---------------------------------------------------------------------------
// DangerousPatterns
// ---------------------------------------------------------------------------

/// Security-relevant patterns detected in the AST.
#[derive(Debug, Clone, Serialize, Deserialize)]
pub struct DangerousPatterns {
    /// Has `$()` or backtick command substitution (outside quotes).
    pub has_command_substitution: bool,
    /// Has `<()` or `>()` process substitution.
    pub has_process_substitution: bool,
    /// Has `${...}` parameter expansion.
    pub has_parameter_expansion: bool,
    /// Has `$((...))` arithmetic expansion.
    pub has_arithmetic_expansion: bool,
    /// Has heredoc (`<<` / `<<-`).
    pub has_heredoc: bool,
    /// Has unquoted `$VAR` (subject to word-splitting and glob expansion).
    pub has_unquoted_variable: bool,
}

// ---------------------------------------------------------------------------
// TreeSitterAnalysis
// ---------------------------------------------------------------------------

/// Complete tree-sitter analysis of a command, bundling all
/// security-relevant data extracted from the AST.
#[derive(Debug, Clone, Serialize, Deserialize)]
pub struct TreeSitterAnalysis {
    pub quote_context: QuoteContext,
    pub compound_structure: CompoundStructure,
    /// Whether actual operator nodes (`;`, `&&`, `||`) exist in the AST.
    /// If false, `\;` is just a word argument (key for `find -exec \;`
    /// false-positive elimination).
    pub has_actual_operator_nodes: bool,
    pub dangerous_patterns: DangerousPatterns,
}

// ---------------------------------------------------------------------------
// ShellCompletionType
// ---------------------------------------------------------------------------

/// The kind of entity being completed in shell tab-completion.
#[derive(Debug, Clone, PartialEq, Eq, Hash, Serialize, Deserialize)]
pub enum ShellCompletionType {
    Command,
    Variable,
    File,
}

// ---------------------------------------------------------------------------
// Helper: build the operator sets at runtime
// ---------------------------------------------------------------------------

/// Returns the set of command-list separator operators.
pub fn command_list_separators() -> HashSet<&'static str> {
    COMMAND_LIST_SEPARATORS.iter().copied().collect()
}

/// Returns the set of all supported control operators.
pub fn all_supported_control_operators() -> HashSet<&'static str> {
    ALL_SUPPORTED_CONTROL_OPERATORS.iter().copied().collect()
}
