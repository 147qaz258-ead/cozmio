//! LSP tool: code intelligence via Language Server Protocol.
//!
//! Supports goToDefinition, findReferences, hover, documentSymbol,
//! workspaceSymbol, goToImplementation, prepareCallHierarchy,
//! incomingCalls, outgoingCalls.
//!
//! Communicates with LSP server processes via stdin/stdout using the
//! Language Server Protocol JSON-RPC format.

use std::collections::HashMap;
use std::io::{BufRead, BufReader, Read as IoRead, Write as IoWrite};
use std::path::Path;
use std::process::{Child, ChildStdin, ChildStdout, Command, Stdio};
use std::sync::Mutex;

use once_cell::sync::Lazy;
use serde_json::{json, Value};

use crate::tool_def::{required_str, required_usize, ToolCapability, ToolDef, ToolExecutionKind};
use crate::{ToolContext, ToolError};

use super::prompt;
use super::schemas::{LspInput, LspOperation, LspOutput};

const MAX_LSP_FILE_SIZE_BYTES: u64 = 10_000_000;

// ---------------------------------------------------------------------------
// LSP Server Manager
// ---------------------------------------------------------------------------

/// Manages LSP server processes keyed by language ID.
pub struct LspServerManager {
    /// Map from language ID (e.g. "rust", "typescript") to a running server.
    servers: HashMap<String, LspServerInstance>,
}

/// A single running LSP server process with its stdin/stdout handles.
struct LspServerInstance {
    _child: Child,
    stdin: ChildStdin,
    stdout: BufReader<ChildStdout>,
    /// Next JSON-RPC request ID.
    next_id: u64,
    /// Whether the server has been initialized.
    initialized: bool,
}

impl LspServerInstance {
    /// Send a JSON-RPC request and read the response.
    fn send_request(&mut self, method: &str, params: Value) -> Result<Value, ToolError> {
        let id = self.next_id;
        self.next_id += 1;

        let request = json!({
            "jsonrpc": "2.0",
            "id": id,
            "method": method,
            "params": params,
        });

        let request_str = serde_json::to_string(&request)
            .map_err(|e| ToolError::new("lsp_serialization_failed", e.to_string()))?;

        // Write Content-Length header + body (LSP base protocol).
        let header = format!("Content-Length: {}\r\n\r\n", request_str.len());
        self.stdin
            .write_all(header.as_bytes())
            .and_then(|_| self.stdin.write_all(request_str.as_bytes()))
            .and_then(|_| self.stdin.flush())
            .map_err(|e| {
                ToolError::new(
                    "lsp_write_failed",
                    format!("Failed to write to LSP server stdin: {}", e),
                )
            })?;

        // Read response: parse Content-Length header, then body.
        let mut header_line = String::new();
        let mut content_len: Option<usize> = None;
        loop {
            header_line.clear();
            let bytes_read = self.stdout.read_line(&mut header_line).map_err(|e| {
                ToolError::new(
                    "lsp_read_failed",
                    format!("Failed to read LSP server response header: {}", e),
                )
            })?;
            if bytes_read == 0 {
                return Err(ToolError::new(
                    "lsp_server_closed",
                    "LSP server closed the connection",
                ));
            }
            let trimmed = header_line.trim();
            if trimmed.is_empty() {
                // End of headers.
                break;
            }
            if let Some(rest) = trimmed.strip_prefix("Content-Length:") {
                content_len = Some(rest.trim().parse::<usize>().map_err(|e| {
                    ToolError::new(
                        "lsp_protocol_error",
                        format!("Invalid Content-Length: {}", e),
                    )
                })?);
            }
        }

        let len = content_len.ok_or_else(|| {
            ToolError::new(
                "lsp_protocol_error",
                "Missing Content-Length header in LSP response",
            )
        })?;

        let mut body_buf = vec![0u8; len];
        self.stdout.read_exact(&mut body_buf).map_err(|e| {
            ToolError::new(
                "lsp_read_failed",
                format!("Failed to read LSP server response body: {}", e),
            )
        })?;

        let response: Value = serde_json::from_slice(&body_buf).map_err(|e| {
            ToolError::new(
                "lsp_parse_failed",
                format!("Failed to parse LSP server response: {}", e),
            )
        })?;

        // Check for JSON-RPC error.
        if let Some(error) = response.get("error") {
            let msg = error
                .get("message")
                .and_then(|m| m.as_str())
                .unwrap_or("Unknown LSP error");
            return Err(ToolError::new("lsp_server_error", msg.to_string()));
        }

        Ok(response.get("result").cloned().unwrap_or(Value::Null))
    }
}

/// Global LSP server manager, lazily initialized.
static LSP_MANAGER: Lazy<Mutex<LspServerManager>> = Lazy::new(|| {
    Mutex::new(LspServerManager {
        servers: HashMap::new(),
    })
});

/// Known LSP server commands for common languages.
fn lsp_server_command(language_id: &str) -> Option<Vec<String>> {
    match language_id {
        "rust" => Some(vec!["rust-analyzer".to_string()]),
        "typescript" | "javascript" => Some(vec![
            "typescript-language-server".to_string(),
            "--stdio".to_string(),
        ]),
        "python" => Some(vec!["pylsp".to_string()]),
        "go" => Some(vec!["gopls".to_string()]),
        "c" | "cpp" => Some(vec!["clangd".to_string()]),
        _ => None,
    }
}

/// Determine language ID from file extension.
fn language_id_from_path(path: &str) -> &str {
    let p = Path::new(path);
    match p.extension().and_then(|e| e.to_str()).unwrap_or("") {
        "rs" => "rust",
        "ts" | "tsx" => "typescript",
        "js" | "jsx" => "javascript",
        "py" => "python",
        "go" => "go",
        "c" => "c",
        "cpp" | "cc" | "cxx" => "cpp",
        _ => "unknown",
    }
}

// ---------------------------------------------------------------------------
// Tool struct
// ---------------------------------------------------------------------------

pub struct LspTool;

impl ToolDef for LspTool {
    fn name(&self) -> &'static str {
        prompt::NAME
    }

    fn description(&self) -> &'static str {
        prompt::DESCRIPTION
    }

    fn spec(&self) -> &'static Lazy<Value> {
        &prompt::SPEC
    }

    fn execution(&self) -> ToolExecutionKind {
        ToolExecutionKind::InProcess
    }

    fn capability(&self) -> ToolCapability {
        ToolCapability::Read
    }

    fn is_concurrency_safe(&self) -> bool {
        true
    }

    fn execute(&self, _ctx: &ToolContext, args: &Value) -> Result<Value, ToolError> {
        let input = parse_input(args)?;
        let _ = MAX_LSP_FILE_SIZE_BYTES;

        let language_id = language_id_from_path(&input.file_path);
        let server_cmd = lsp_server_command(language_id);

        // If we don't know how to start an LSP server for this language,
        // return an informative message.
        let server_cmd = match server_cmd {
            Some(cmd) => cmd,
            None => {
                let output = LspOutput {
                    status: "lsp_unsupported_language",
                    operation: input.operation.as_str().to_string(),
                    result: String::new(),
                    file_path: input.file_path.clone(),
                    result_count: None,
                    file_count: None,
                    message: Some("No LSP server configured for this file type"),
                };
                return serde_json::to_value(output)
                    .map_err(|e| ToolError::new("serialization_failed", e.to_string()));
            }
        };

        // Try to get or start the LSP server.
        let lsp_result = {
            let mut manager = LSP_MANAGER.lock().map_err(|e| {
                ToolError::new(
                    "lsp_lock_failed",
                    format!("Failed to acquire LSP manager lock: {}", e),
                )
            })?;

            // Ensure server is started.
            if !manager.servers.contains_key(language_id) {
                let cmd_parts = &server_cmd;
                if cmd_parts.is_empty() {
                    return Err(ToolError::new(
                        "lsp_server_not_configured",
                        format!("Empty command for language: {}", language_id),
                    ));
                }

                let mut cmd = Command::new(&cmd_parts[0]);
                if cmd_parts.len() > 1 {
                    cmd.args(&cmd_parts[1..]);
                }
                cmd.stdin(Stdio::piped())
                    .stdout(Stdio::piped())
                    .stderr(Stdio::null());

                let mut child = cmd.spawn().map_err(|e| {
                    ToolError::new(
                        "lsp_spawn_failed",
                        format!("Failed to start LSP server '{}': {}", cmd_parts[0], e),
                    )
                })?;

                let stdin = child.stdin.take().ok_or_else(|| {
                    ToolError::new("lsp_stdin_failed", "Failed to acquire LSP server stdin")
                })?;
                let stdout = child.stdout.take().ok_or_else(|| {
                    ToolError::new("lsp_stdout_failed", "Failed to acquire LSP server stdout")
                })?;

                manager.servers.insert(
                    language_id.to_string(),
                    LspServerInstance {
                        _child: child,
                        stdin,
                        stdout: BufReader::new(stdout),
                        next_id: 1,
                        initialized: false,
                    },
                );
            }

            let instance = manager.servers.get_mut(language_id).expect("just inserted");

            // Send initialize request if not yet initialized.
            if !instance.initialized {
                let init_params = json!({
                    "processId": std::process::id(),
                    "rootUri": null,
                    "capabilities": {},
                });
                let _init_result = instance.send_request("initialize", init_params)?;
                instance.initialized = true;

                // Send initialized notification (no response expected).
                let notification = json!({
                    "jsonrpc": "2.0",
                    "method": "initialized",
                    "params": {},
                });
                let notif_str = serde_json::to_string(&notification)
                    .map_err(|e| ToolError::new("lsp_serialization_failed", e.to_string()))?;
                let header = format!("Content-Length: {}\r\n\r\n", notif_str.len());
                let _ = instance.stdin.write_all(header.as_bytes());
                let _ = instance.stdin.write_all(notif_str.as_bytes());
                let _ = instance.stdin.flush();
            }

            // Resolve the absolute path.
            let absolute_path = if Path::new(&input.file_path).is_absolute() {
                input.file_path.clone()
            } else {
                input.file_path.clone()
            };

            // Build and send the LSP request.
            let (method, params) = get_method_and_params(&input, &absolute_path);
            instance.send_request(&method, params)
        };

        // Process the result.
        match lsp_result {
            Ok(result_value) => {
                let result_str = serde_json::to_string_pretty(&result_value)
                    .unwrap_or_else(|_| result_value.to_string());
                let result_count = count_lsp_results(&result_value);
                let file_count = count_lsp_files(&result_value);

                let output = LspOutput {
                    status: "lsp_result",
                    operation: input.operation.as_str().to_string(),
                    result: result_str,
                    file_path: input.file_path.clone(),
                    result_count: Some(result_count),
                    file_count: Some(file_count),
                    message: None,
                };
                serde_json::to_value(output)
                    .map_err(|e| ToolError::new("serialization_failed", e.to_string()))
            }
            Err(e) => {
                let output = LspOutput {
                    status: "lsp_error",
                    operation: input.operation.as_str().to_string(),
                    result: String::new(),
                    file_path: input.file_path.clone(),
                    result_count: None,
                    file_count: None,
                    message: None,
                };
                let mut val = serde_json::to_value(output)
                    .map_err(|e2| ToolError::new("serialization_failed", e2.to_string()))?;
                val["error"] = json!(e.message);
                Ok(val)
            }
        }
    }
}

// ---------------------------------------------------------------------------
// Helpers
// ---------------------------------------------------------------------------

/// Count the number of result items in an LSP response.
fn count_lsp_results(result: &Value) -> usize {
    match result {
        Value::Array(arr) => arr.len(),
        Value::Null => 0,
        _ => 1,
    }
}

/// Count the number of distinct files in an LSP response.
fn count_lsp_files(result: &Value) -> usize {
    if let Some(arr) = result.as_array() {
        let mut files = std::collections::HashSet::new();
        for item in arr {
            if let Some(uri) = item.get("uri").and_then(|u| u.as_str()).or_else(|| {
                item.get("location")
                    .and_then(|l| l.get("uri"))
                    .and_then(|u| u.as_str())
            }) {
                files.insert(uri.to_string());
            }
        }
        files.len()
    } else {
        0
    }
}

/// Parse and validate the raw JSON args into LspInput.
fn parse_input(args: &Value) -> Result<LspInput, ToolError> {
    let op_str = required_str(args, "operation")?;
    let operation = LspOperation::from_str_lossy(op_str).ok_or_else(|| {
        ToolError::new(
            "invalid_argument",
            format!(
                "Invalid operation '{}'. Must be one of: {}",
                op_str,
                LspOperation::ALL
                    .iter()
                    .map(|o| o.as_str())
                    .collect::<Vec<_>>()
                    .join(", ")
            ),
        )
    })?;
    let file_path = required_str(args, "filePath")?.to_string();
    let line = required_usize(args, "line")?;
    let character = required_usize(args, "character")?;

    if line == 0 {
        return Err(ToolError::new(
            "invalid_argument",
            "line must be positive (1-based)",
        ));
    }
    if character == 0 {
        return Err(ToolError::new(
            "invalid_argument",
            "character must be positive (1-based)",
        ));
    }

    Ok(LspInput {
        operation,
        file_path,
        line,
        character,
    })
}

/// Build the LSP method string and JSON params for the given input.
#[allow(dead_code)]
fn get_method_and_params(input: &LspInput, absolute_path: &str) -> (String, Value) {
    let uri = path_to_file_uri(absolute_path);
    // Convert from 1-based (user-friendly) to 0-based (LSP protocol)
    let position = json!({
        "line": input.line - 1,
        "character": input.character - 1,
    });

    let method = input.operation.lsp_method().to_string();

    let params = match input.operation {
        LspOperation::GoToDefinition
        | LspOperation::Hover
        | LspOperation::GoToImplementation
        | LspOperation::PrepareCallHierarchy
        | LspOperation::IncomingCalls
        | LspOperation::OutgoingCalls => json!({
            "textDocument": { "uri": uri },
            "position": position,
        }),
        LspOperation::FindReferences => json!({
            "textDocument": { "uri": uri },
            "position": position,
            "context": { "includeDeclaration": true },
        }),
        LspOperation::DocumentSymbol => json!({
            "textDocument": { "uri": uri },
        }),
        LspOperation::WorkspaceSymbol => json!({
            "query": "",
        }),
    };

    (method, params)
}

/// Convert an absolute file path to a file:// URI.
#[allow(dead_code)]
fn path_to_file_uri(path: &str) -> String {
    // On Windows, convert backslashes to forward slashes for URI
    let normalized = path.replace('\\', "/");
    if normalized.starts_with('/') {
        format!("file://{}", normalized)
    } else {
        // Windows drive-letter path like C:/...
        format!("file:///{}", normalized)
    }
}

/// Extract a file path from a file:// URI, decoding percent-encoded chars.
pub fn uri_to_file_path(uri: &str) -> String {
    let mut file_path = uri.trim_start_matches("file://");
    // On Windows, file:///C:/path becomes /C:/path — strip leading slash
    if file_path.starts_with('/') && file_path.len() > 2 && file_path.as_bytes()[2] == b':' {
        file_path = &file_path[1..];
    }
    match urlencoding::decode(file_path) {
        Ok(s) => s.into_owned(),
        Err(_) => file_path.to_string(),
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn parse_input_valid() {
        let args = json!({
            "operation": "goToDefinition",
            "filePath": "/tmp/test.rs",
            "line": 1,
            "character": 1,
        });
        let input = parse_input(&args).unwrap();
        assert_eq!(input.operation, LspOperation::GoToDefinition);
        assert_eq!(input.file_path, "/tmp/test.rs");
        assert_eq!(input.line, 1);
        assert_eq!(input.character, 1);
    }

    #[test]
    fn parse_input_invalid_operation() {
        let args = json!({
            "operation": "bogus",
            "filePath": "/tmp/test.rs",
            "line": 1,
            "character": 1,
        });
        let err = parse_input(&args).unwrap_err();
        assert_eq!(err.error_kind, "invalid_argument");
    }

    #[test]
    fn parse_input_zero_line() {
        let args = json!({
            "operation": "hover",
            "filePath": "/tmp/test.rs",
            "line": 0,
            "character": 1,
        });
        let err = parse_input(&args).unwrap_err();
        assert_eq!(err.error_kind, "invalid_argument");
    }

    #[test]
    fn get_method_and_params_definition() {
        let input = LspInput {
            operation: LspOperation::GoToDefinition,
            file_path: "test.rs".to_string(),
            line: 5,
            character: 10,
        };
        let (method, params) = get_method_and_params(&input, "/abs/test.rs");
        assert_eq!(method, "textDocument/definition");
        assert_eq!(params["position"]["line"], 4);
        assert_eq!(params["position"]["character"], 9);
    }

    #[test]
    fn get_method_and_params_references() {
        let input = LspInput {
            operation: LspOperation::FindReferences,
            file_path: "test.rs".to_string(),
            line: 1,
            character: 1,
        };
        let (method, params) = get_method_and_params(&input, "/abs/test.rs");
        assert_eq!(method, "textDocument/references");
        assert_eq!(params["context"]["includeDeclaration"], true);
    }

    #[test]
    fn path_to_file_uri_unix() {
        assert_eq!(
            path_to_file_uri("/home/user/test.rs"),
            "file:///home/user/test.rs"
        );
    }

    #[test]
    fn path_to_file_uri_windows() {
        assert_eq!(
            path_to_file_uri("C:\\Users\\test.rs"),
            "file:///C:/Users/test.rs"
        );
    }

    #[test]
    fn uri_to_file_path_roundtrip() {
        let uri = "file:///C:/Users/test.rs";
        assert_eq!(uri_to_file_path(uri), "C:/Users/test.rs");
    }

    #[test]
    fn language_id_from_extension() {
        assert_eq!(language_id_from_path("foo.rs"), "rust");
        assert_eq!(language_id_from_path("bar.ts"), "typescript");
        assert_eq!(language_id_from_path("baz.py"), "python");
        assert_eq!(language_id_from_path("qux.go"), "go");
        assert_eq!(language_id_from_path("unknown.xyz"), "unknown");
    }

    #[test]
    fn count_lsp_results_array() {
        let result = json!([{"name": "a"}, {"name": "b"}]);
        assert_eq!(count_lsp_results(&result), 2);
    }

    #[test]
    fn count_lsp_results_null() {
        let result = Value::Null;
        assert_eq!(count_lsp_results(&result), 0);
    }
}
