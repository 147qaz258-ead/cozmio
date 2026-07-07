//! `bash` tool prompt: bounded shell command execution.

use once_cell::sync::Lazy;
use serde_json::{json, Value};

pub const NAME: &str = "bash";

pub const DESCRIPTION: &str =
    "Execute a bounded command in the local shell. Dangerous commands are \
     blocked by the security pipeline; read-only git/gh/docker commands are \
     auto-allowed. Oversized output is persisted to disk with a readable path.";

pub static SPEC: Lazy<Value> = Lazy::new(|| {
    json!({
        "type": "function",
        "function": {
            "name": NAME,
            "description": DESCRIPTION,
            "parameters": {
                "type": "object",
                "properties": {
                    "command": {
                        "type": "string",
                        "description": "The shell command to execute."
                    },
                    "timeout_ms": {
                        "type": "integer",
                        "description": "Timeout in milliseconds. Default 120000, max 600000."
                    },
                    "shell_type": {
                        "type": "string",
                        "description": "Optional shell type override: 'bash' or 'powershell'/'pwsh'. \
                         When omitted, uses the default shell resolution.",
                        "enum": ["bash", "powershell", "pwsh"]
                    }
                },
                "required": ["command"]
            }
        }
    })
});
