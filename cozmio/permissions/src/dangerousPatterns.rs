//! Dangerous shell-tool patterns for permission stripping.
//!
//! An allow rule like `Bash(python:*)` lets the model run arbitrary code
//! via that interpreter, bypassing the auto-mode classifier. These lists
//! feed the permission-setup logic that strips such rules at auto-mode entry.

/// Cross-platform code-execution entry points present on both Unix and Windows.
pub const CROSS_PLATFORM_CODE_EXEC: &[&str] = &[
    // Interpreters
    "python", "python3", "python2", "node", "deno", "tsx", "ruby", "perl", "php", "lua",
    // Package runners
    "npx", "bunx", "npm run", "yarn run", "pnpm run", "bun run",
    // Shells reachable from both (Git Bash / WSL on Windows, native on Unix)
    "bash", "sh", // Remote arbitrary-command wrapper (native OpenSSH on Win10+)
    "ssh",
];

/// Dangerous Bash command patterns — triggers for stripping allow rules in auto mode.
pub const DANGEROUS_BASH_PATTERNS: &[&str] = &[
    // Cross-platform (shared with PowerShell list)
    "python", "python3", "python2", "node", "deno", "tsx", "ruby", "perl", "php", "lua", "npx",
    "bunx", "npm run", "yarn run", "pnpm run", "bun run", "bash", "sh", "ssh",
    // Unix-specific shells and commands
    "zsh", "fish", "eval", "exec", "env", "xargs", "sudo",
];
