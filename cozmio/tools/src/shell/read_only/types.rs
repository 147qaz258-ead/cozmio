//! Read-only command validation types.
//!
//! Core types used across all read-only command validation modules.

/// Type of argument a flag expects.
#[derive(Debug, Clone, Copy, PartialEq, Eq, Hash, serde::Serialize, serde::Deserialize)]
#[serde(rename_all = "lowercase")]
pub enum FlagArgType {
    /// No argument (--color, -n).
    None,
    /// Integer argument (--context=3).
    Number,
    /// Any string argument (--relative=path).
    String,
    /// Single character (delimiter).
    Char,
    /// Literal "{}" only.
    CurlyBraces,
    /// Literal "EOF" only.
    Eof,
}

impl FlagArgType {
    pub fn as_str(&self) -> &'static str {
        match self {
            FlagArgType::None => "none",
            FlagArgType::Number => "number",
            FlagArgType::String => "string",
            FlagArgType::Char => "char",
            FlagArgType::CurlyBraces => "{}",
            FlagArgType::Eof => "EOF",
        }
    }
}

/// Configuration for an external command's safe flags and validation callbacks.
#[derive(Debug, Clone)]
pub struct ExternalCommandConfig {
    /// Map of flag name to its argument type.
    pub safe_flags: Vec<(String, FlagArgType)>,
    /// Optional callback that returns true if the command is dangerous.
    /// `args` is the list of tokens AFTER the command name.
    pub additional_command_is_dangerous: Option<fn(&str, &[&str]) -> bool>,
    /// Whether the tool respects POSIX `--` end-of-options.
    /// Default: true (most tools respect `--`).
    pub respects_double_dash: bool,
}

impl Default for ExternalCommandConfig {
    fn default() -> Self {
        Self {
            safe_flags: Vec::new(),
            additional_command_is_dangerous: None,
            respects_double_dash: true,
        }
    }
}

/// Helper to build a safe_flags map from a slice of (flag, arg_type) pairs.
pub fn build_safe_flags(pairs: &[((&str, FlagArgType))]) -> Vec<(String, FlagArgType)> {
    pairs.iter().map(|(k, v)| (k.to_string(), *v)).collect()
}

/// Macro to build safe_flags more ergonomically.
#[macro_export]
macro_rules! safe_flags {
    ($($flag:expr => $arg_type:expr),* $(,)?) => {
        vec![$(($flag.to_string(), $arg_type)),*]
    };
}
