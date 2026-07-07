//! Shell security pipeline for bash command validation.
//!
//! This module provides [`validate_bash_command`] that checks a command string
//! against dangerous-pattern and permission-rule registries, plus a full
//! AST-based security analysis pipeline for fail-closed bash command parsing.
//!
//! # Architecture
//!
//! 1. `types` — core data types (SimpleCommand, ParseForSecurityResult, etc.)
//! 2. `ast` — pre-checks and entry point for AST-based security parsing
//! 3. `ast_walk` — recursive AST walker producing SimpleCommand structs
//! 4. `semantic` — post-argv semantic checks (eval-like builtins, etc.)
//! 5. `heredoc` — heredoc extraction/restoration for parsing
//! 6. `commands` — legacy command splitting (shell-quote fallback)
//! 7. `shell_quote` — shell argument quoting utilities
//! 8. `shell_quoting` — higher-level command quoting for eval
//! 9. `shell_prefix` — shell prefix formatting
//! 10. `shell_completion` — tab-completion types (stub)
//! 11. `registry` — command specification registry
//! 12. `parsed_command` — parsed command abstraction
//! 13. `pipe_command` — pipe command rearrangement
//! 14. `tree_sitter_analysis` — AST analysis data extraction
//! 15. `prefix` — command prefix extraction
//! 16. `specs` — individual command specifications

pub mod ast;
pub mod ast_walk;
pub mod commands;
pub mod heredoc;
pub mod parsed_command;
pub mod pipe_command;
pub mod prefix;
pub mod registry;
pub mod semantic;
pub mod shell_completion;
pub mod shell_prefix;
pub mod shell_quote;
pub mod shell_quoting;
pub mod specs;
pub mod tree_sitter_analysis;
pub mod types;

use crate::permission::{DangerousPatternRegistry, PermissionAction, PermissionRules};
use semantic::check_semantics;
use types::ParseForSecurityResult;

/// Result of validating a bash command through the security pipeline.
#[derive(Debug, Clone, PartialEq, Eq)]
pub enum SecurityVerdict {
    /// Command passed all security checks.
    Allowed,
    /// Command is considered dangerous but may proceed with user confirmation.
    NeedsConfirmation(String),
    /// Command is denied outright.
    Denied(String),
}

/// Validate a bash command against the full security pipeline.
///
/// Checks (in order):
/// 1. Dangerous-pattern registry (hard deny)
/// 2. Permission rules (deny / ask / allow)
/// 3. AST-based security analysis (fail-closed parsing)
/// 4. Post-argv semantic checks (eval-like builtins, etc.)
///
/// Returns a [`SecurityVerdict`] indicating the outcome.
pub fn validate_bash_command(command: &str) -> SecurityVerdict {
    // Phase 1: Quick pattern deny
    let dangerous = DangerousPatternRegistry::default();
    if dangerous.is_dangerous(command) {
        return SecurityVerdict::Denied(format!("Dangerous command denied: {}", command));
    }

    let rules = PermissionRules::default();
    match rules.check_command(command) {
        PermissionAction::Deny => {
            return SecurityVerdict::Denied(format!(
                "Command denied by permission rule: {}",
                command
            ))
        }
        PermissionAction::Ask => {
            return SecurityVerdict::NeedsConfirmation(format!(
                "Command requires confirmation: {}",
                command
            ))
        }
        PermissionAction::Allow => {}
    }

    // Phase 2: AST-based security analysis
    let parse_result = ast::parse_for_security(command);
    match parse_result {
        ParseForSecurityResult::Simple { commands } => {
            // Phase 3: Post-argv semantic checks
            match check_semantics(&commands) {
                semantic::SemanticCheckResult::Ok => SecurityVerdict::Allowed,
                semantic::SemanticCheckResult::NotOk { reason } => {
                    SecurityVerdict::NeedsConfirmation(reason)
                }
            }
        }
        ParseForSecurityResult::TooComplex { reason, .. } => {
            SecurityVerdict::NeedsConfirmation(reason)
        }
        ParseForSecurityResult::ParseUnavailable => {
            // Fallback: can't parse, ask user
            SecurityVerdict::NeedsConfirmation(
                "Command could not be parsed for security analysis".to_string(),
            )
        }
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn allows_safe_command() {
        assert_eq!(
            validate_bash_command("echo hello"),
            SecurityVerdict::Allowed
        );
    }

    #[test]
    fn denies_dangerous_rm_rf() {
        assert!(matches!(
            validate_bash_command("rm -rf /"),
            SecurityVerdict::Denied(_)
        ));
    }

    #[test]
    fn denies_force_push() {
        assert!(matches!(
            validate_bash_command("git push --force origin main"),
            SecurityVerdict::Denied(_)
        ));
    }

    #[test]
    fn flags_eval_as_needing_confirmation() {
        assert!(matches!(
            validate_bash_command("eval 'echo hello'"),
            SecurityVerdict::NeedsConfirmation(_)
        ));
    }

    #[test]
    fn allows_git_status() {
        assert_eq!(
            validate_bash_command("git status"),
            SecurityVerdict::Allowed
        );
    }

    #[test]
    fn allows_ls() {
        assert_eq!(validate_bash_command("ls -la"), SecurityVerdict::Allowed);
    }
}
