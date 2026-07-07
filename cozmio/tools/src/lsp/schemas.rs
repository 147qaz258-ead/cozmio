//! LSP operation types and validation.

use serde::{Deserialize, Serialize};

/// All supported LSP operations.
#[derive(Debug, Clone, Copy, PartialEq, Eq, Serialize, Deserialize)]
#[serde(rename_all = "camelCase")]
pub enum LspOperation {
    GoToDefinition,
    FindReferences,
    Hover,
    DocumentSymbol,
    WorkspaceSymbol,
    GoToImplementation,
    PrepareCallHierarchy,
    IncomingCalls,
    OutgoingCalls,
}

impl LspOperation {
    /// All valid operation variants, in order.
    pub const ALL: [LspOperation; 9] = [
        LspOperation::GoToDefinition,
        LspOperation::FindReferences,
        LspOperation::Hover,
        LspOperation::DocumentSymbol,
        LspOperation::WorkspaceSymbol,
        LspOperation::GoToImplementation,
        LspOperation::PrepareCallHierarchy,
        LspOperation::IncomingCalls,
        LspOperation::OutgoingCalls,
    ];

    /// Parse from the camelCase string used in the tool schema.
    pub fn from_str_lossy(s: &str) -> Option<LspOperation> {
        match s {
            "goToDefinition" => Some(LspOperation::GoToDefinition),
            "findReferences" => Some(LspOperation::FindReferences),
            "hover" => Some(LspOperation::Hover),
            "documentSymbol" => Some(LspOperation::DocumentSymbol),
            "workspaceSymbol" => Some(LspOperation::WorkspaceSymbol),
            "goToImplementation" => Some(LspOperation::GoToImplementation),
            "prepareCallHierarchy" => Some(LspOperation::PrepareCallHierarchy),
            "incomingCalls" => Some(LspOperation::IncomingCalls),
            "outgoingCalls" => Some(LspOperation::OutgoingCalls),
            _ => None,
        }
    }

    /// Return the camelCase string used in the tool schema.
    pub fn as_str(&self) -> &'static str {
        match self {
            LspOperation::GoToDefinition => "goToDefinition",
            LspOperation::FindReferences => "findReferences",
            LspOperation::Hover => "hover",
            LspOperation::DocumentSymbol => "documentSymbol",
            LspOperation::WorkspaceSymbol => "workspaceSymbol",
            LspOperation::GoToImplementation => "goToImplementation",
            LspOperation::PrepareCallHierarchy => "prepareCallHierarchy",
            LspOperation::IncomingCalls => "incomingCalls",
            LspOperation::OutgoingCalls => "outgoingCalls",
        }
    }

    /// Map operation to the LSP method string.
    pub fn lsp_method(&self) -> &'static str {
        match self {
            LspOperation::GoToDefinition => "textDocument/definition",
            LspOperation::FindReferences => "textDocument/references",
            LspOperation::Hover => "textDocument/hover",
            LspOperation::DocumentSymbol => "textDocument/documentSymbol",
            LspOperation::WorkspaceSymbol => "workspace/symbol",
            LspOperation::GoToImplementation => "textDocument/implementation",
            LspOperation::PrepareCallHierarchy
            | LspOperation::IncomingCalls
            | LspOperation::OutgoingCalls => "textDocument/prepareCallHierarchy",
        }
    }

    /// Whether this operation needs a follow-up call after prepareCallHierarchy.
    pub fn needs_call_hierarchy_follow_up(&self) -> bool {
        matches!(
            self,
            LspOperation::IncomingCalls | LspOperation::OutgoingCalls
        )
    }

    /// The follow-up LSP method for call hierarchy operations.
    pub fn call_hierarchy_follow_up_method(&self) -> Option<&'static str> {
        match self {
            LspOperation::IncomingCalls => Some("callHierarchy/incomingCalls"),
            LspOperation::OutgoingCalls => Some("callHierarchy/outgoingCalls"),
            _ => None,
        }
    }

    /// Whether results from this operation should be filtered for gitignored files.
    pub fn should_filter_gitignored(&self) -> bool {
        matches!(
            self,
            LspOperation::FindReferences
                | LspOperation::GoToDefinition
                | LspOperation::GoToImplementation
                | LspOperation::WorkspaceSymbol
        )
    }
}

/// LSP SymbolKind numeric codes (per LSP spec).
pub mod symbol_kind {
    pub const FILE: u32 = 1;
    pub const MODULE: u32 = 2;
    pub const NAMESPACE: u32 = 3;
    pub const PACKAGE: u32 = 4;
    pub const CLASS: u32 = 5;
    pub const METHOD: u32 = 6;
    pub const PROPERTY: u32 = 7;
    pub const FIELD: u32 = 8;
    pub const CONSTRUCTOR: u32 = 9;
    pub const ENUM: u32 = 10;
    pub const INTERFACE: u32 = 11;
    pub const FUNCTION: u32 = 12;
    pub const VARIABLE: u32 = 13;
    pub const CONSTANT: u32 = 14;
    pub const STRING: u32 = 15;
    pub const NUMBER: u32 = 16;
    pub const BOOLEAN: u32 = 17;
    pub const ARRAY: u32 = 18;
    pub const OBJECT: u32 = 19;
    pub const KEY: u32 = 20;
    pub const NULL: u32 = 21;
    pub const ENUM_MEMBER: u32 = 22;
    pub const STRUCT: u32 = 23;
    pub const EVENT: u32 = 24;
    pub const OPERATOR: u32 = 25;
    pub const TYPE_PARAMETER: u32 = 26;
}

/// Convert a numeric SymbolKind to a human-readable label.
pub fn symbol_kind_to_string(kind: u32) -> &'static str {
    match kind {
        symbol_kind::FILE => "File",
        symbol_kind::MODULE => "Module",
        symbol_kind::NAMESPACE => "Namespace",
        symbol_kind::PACKAGE => "Package",
        symbol_kind::CLASS => "Class",
        symbol_kind::METHOD => "Method",
        symbol_kind::PROPERTY => "Property",
        symbol_kind::FIELD => "Field",
        symbol_kind::CONSTRUCTOR => "Constructor",
        symbol_kind::ENUM => "Enum",
        symbol_kind::INTERFACE => "Interface",
        symbol_kind::FUNCTION => "Function",
        symbol_kind::VARIABLE => "Variable",
        symbol_kind::CONSTANT => "Constant",
        symbol_kind::STRING => "String",
        symbol_kind::NUMBER => "Number",
        symbol_kind::BOOLEAN => "Boolean",
        symbol_kind::ARRAY => "Array",
        symbol_kind::OBJECT => "Object",
        symbol_kind::KEY => "Key",
        symbol_kind::NULL => "Null",
        symbol_kind::ENUM_MEMBER => "EnumMember",
        symbol_kind::STRUCT => "Struct",
        symbol_kind::EVENT => "Event",
        symbol_kind::OPERATOR => "Operator",
        symbol_kind::TYPE_PARAMETER => "TypeParameter",
        _ => "Unknown",
    }
}

/// Parsed LSP tool input extracted from the raw JSON args.
#[derive(Debug)]
pub struct LspInput {
    pub operation: LspOperation,
    pub file_path: String,
    /// 1-based line number (as shown in editors).
    pub line: usize,
    /// 1-based character offset (as shown in editors).
    pub character: usize,
}

/// LSP tool output structure.
#[derive(Debug, Clone, Serialize)]
#[serde(rename_all = "camelCase")]
pub struct LspOutput {
    pub status: &'static str,
    pub operation: String,
    pub result: String,
    pub file_path: String,
    #[serde(skip_serializing_if = "Option::is_none")]
    pub result_count: Option<usize>,
    #[serde(skip_serializing_if = "Option::is_none")]
    pub file_count: Option<usize>,
    #[serde(skip_serializing_if = "Option::is_none")]
    pub message: Option<&'static str>,
}

/// Summary counts extracted from an LSP result after formatting.
pub struct FormatCounts {
    pub result_count: usize,
    pub file_count: usize,
}
