//! Shell tab-completion stub.
//!
//! Interactive shell completion is UI-layer functionality that is not
//! critical for the security pipeline. This module provides the types
//! and a minimal stub so that the module compiles and can be extended
//! later when a shell execution runtime is available.

use serde::{Deserialize, Serialize};

/// The kind of entity being completed in shell tab-completion.
#[derive(Debug, Clone, PartialEq, Eq, Hash, Serialize, Deserialize)]
pub enum ShellCompletionType {
    Command,
    Variable,
    File,
}

/// A single completion suggestion.
#[derive(Debug, Clone)]
pub struct CompletionSuggestion {
    pub id: String,
    pub display_text: String,
    pub description: Option<String>,
    pub completion_type: ShellCompletionType,
}

/// Get shell completions for the given input.
///
/// This is a stub that returns an empty vector. The full implementation
/// requires a live shell process (bash/zsh) to run `compgen` commands,
/// which is not available in the current Rust execution context.
pub fn get_shell_completions(_input: &str, _cursor_offset: usize) -> Vec<CompletionSuggestion> {
    Vec::new()
}

// ---------------------------------------------------------------------------
// Tests
// ---------------------------------------------------------------------------

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn stub_returns_empty() {
        let results = get_shell_completions("echo", 4);
        assert!(results.is_empty());
    }

    #[test]
    fn completion_type_variants() {
        assert_ne!(ShellCompletionType::Command, ShellCompletionType::Variable);
        assert_ne!(ShellCompletionType::Variable, ShellCompletionType::File);
        assert_ne!(ShellCompletionType::Command, ShellCompletionType::File);
    }
}
