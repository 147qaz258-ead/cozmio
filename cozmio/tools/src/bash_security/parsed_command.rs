//! Parsed command abstraction.
//!
//! Provides a unified interface for working with parsed bash commands,
//! supporting both AST-based and fallback (legacy) parsing.

use crate::bash_security::{
    commands, tree_sitter_analysis,
    types::{OutputRedirection, OutputRedirectionOp, SimpleCommand, TreeSitterAnalysis},
};

/// Interface for parsed command implementations.
pub trait ParsedCommand {
    /// The original command string.
    fn original_command(&self) -> &str;

    /// Get pipe segments from the command.
    fn pipe_segments(&self) -> Vec<String>;

    /// Command with output redirections removed.
    fn without_output_redirections(&self) -> String;

    /// Extract output redirections.
    fn output_redirections(&self) -> Vec<OutputRedirection>;

    /// Get tree-sitter analysis if available.
    fn tree_sitter_analysis_data(&self) -> Option<TreeSitterAnalysis>;
}

/// Simple parsed command using the legacy regex/shell-quote path.
pub struct SimpleParsedCommand {
    command: String,
    analysis: Option<TreeSitterAnalysis>,
}

impl SimpleParsedCommand {
    pub fn new(command: &str) -> Self {
        let analysis = Some(tree_sitter_analysis::analyze_command(command));
        Self {
            command: command.to_string(),
            analysis,
        }
    }
}

impl ParsedCommand for SimpleParsedCommand {
    fn original_command(&self) -> &str {
        &self.command
    }

    fn pipe_segments(&self) -> Vec<String> {
        let parts = commands::split_command_with_operators(&self.command);
        let mut segments: Vec<String> = Vec::new();
        let mut current: Vec<String> = Vec::new();

        for part in &parts {
            if part == "|" {
                if !current.is_empty() {
                    segments.push(current.join(" "));
                    current.clear();
                }
            } else {
                current.push(part.clone());
            }
        }

        if !current.is_empty() {
            segments.push(current.join(" "));
        }

        if segments.is_empty() {
            segments.push(self.command.clone());
        }

        segments
    }

    fn without_output_redirections(&self) -> String {
        if !self.command.contains('>') {
            return self.command.clone();
        }
        let result = commands::extract_output_redirections(&self.command);
        if result.redirections.is_empty() {
            self.command.clone()
        } else {
            result.command_without_redirections
        }
    }

    fn output_redirections(&self) -> Vec<OutputRedirection> {
        commands::extract_output_redirections(&self.command)
            .redirections
            .into_iter()
            .map(|r| OutputRedirection {
                target: r.target,
                operator: match r.operator {
                    commands::RedirectionOp::Write => OutputRedirectionOp::Write,
                    commands::RedirectionOp::Append => OutputRedirectionOp::Append,
                },
            })
            .collect()
    }

    fn tree_sitter_analysis_data(&self) -> Option<TreeSitterAnalysis> {
        self.analysis.clone()
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn test_pipe_segments() {
        let pc = SimpleParsedCommand::new("echo hello | grep world");
        let segs = pc.pipe_segments();
        assert_eq!(segs.len(), 2);
    }

    #[test]
    fn test_original_command() {
        let pc = SimpleParsedCommand::new("git status");
        assert_eq!(pc.original_command(), "git status");
    }
}
