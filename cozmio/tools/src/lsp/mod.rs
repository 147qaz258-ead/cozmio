//! LSP (Language Server Protocol) tool module.
//!
//! Provides code intelligence features (go to definition, find references,
//! hover, symbols, call hierarchy) via LSP servers.

pub mod format_dispatch;
pub mod formatters;
pub mod prompt;
pub mod schemas;
pub mod symbol_context;

#[path = "LSPTool.rs"]
pub mod lsp_tool;

pub use lsp_tool::LspTool;
