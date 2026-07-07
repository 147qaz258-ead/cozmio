//! Beta feature flag header strings for the API.
//!
//! Adapted from Claude Code's betas.ts. In Cozmio, feature flags
//! are config-based rather than build-time defines. Beta headers
//! that were conditional on `feature('X')` or `process.env.USER_TYPE`
//! are always included; callers can filter at request-build time.

/// Core Claude Code beta header.
pub const CLAUDE_CODE_BETA_HEADER: &str = "claude-code-20250219";

/// Interleaved thinking beta header.
pub const INTERLEAVED_THINKING_BETA_HEADER: &str = "interleaved-thinking-2025-05-14";

/// 1M context window beta header.
pub const CONTEXT_1M_BETA_HEADER: &str = "context-1m-2025-08-07";

/// Context management beta header.
pub const CONTEXT_MANAGEMENT_BETA_HEADER: &str = "context-management-2025-06-27";

/// Structured outputs beta header.
pub const STRUCTURED_OUTPUTS_BETA_HEADER: &str = "structured-outputs-2025-12-15";

/// Web search beta header.
pub const WEB_SEARCH_BETA_HEADER: &str = "web-search-2025-03-05";

/// Tool search beta header for first-party (Claude API / Foundry).
pub const TOOL_SEARCH_BETA_HEADER_1P: &str = "advanced-tool-use-2025-11-20";

/// Tool search beta header for third-party (Vertex AI / Bedrock).
pub const TOOL_SEARCH_BETA_HEADER_3P: &str = "tool-search-tool-2025-10-19";

/// Effort level beta header.
pub const EFFORT_BETA_HEADER: &str = "effort-2025-11-24";

/// Task budgets beta header.
pub const TASK_BUDGETS_BETA_HEADER: &str = "task-budgets-2026-03-13";

/// Prompt caching scope beta header.
pub const PROMPT_CACHING_SCOPE_BETA_HEADER: &str = "prompt-caching-scope-2026-01-05";

/// Fast mode beta header.
pub const FAST_MODE_BETA_HEADER: &str = "fast-mode-2026-02-01";

/// Redact thinking beta header.
pub const REDACT_THINKING_BETA_HEADER: &str = "redact-thinking-2026-02-12";

/// Token-efficient tools beta header.
pub const TOKEN_EFFICIENT_TOOLS_BETA_HEADER: &str = "token-efficient-tools-2026-03-28";

/// Summarize connector text beta header.
pub const SUMMARIZE_CONNECTOR_TEXT_BETA_HEADER: &str = "summarize-connector-text-2026-03-13";

/// AFK mode beta header.
pub const AFK_MODE_BETA_HEADER: &str = "afk-mode-2026-01-31";

/// CLI internal beta header.
pub const CLI_INTERNAL_BETA_HEADER: &str = "cli-internal-2026-02-09";

/// Advisor tool beta header.
pub const ADVISOR_BETA_HEADER: &str = "advisor-tool-2026-03-01";

use once_cell::sync::Lazy;
use std::collections::HashSet;

/// Beta headers that should be in Bedrock extraBodyParams (not headers).
pub static BEDROCK_EXTRA_PARAMS_HEADERS: Lazy<HashSet<&'static str>> = Lazy::new(|| {
    let mut s = HashSet::new();
    s.insert(INTERLEAVED_THINKING_BETA_HEADER);
    s.insert(CONTEXT_1M_BETA_HEADER);
    s.insert(TOOL_SEARCH_BETA_HEADER_3P);
    s
});

/// Betas allowed on Vertex countTokens API.
pub static VERTEX_COUNT_TOKENS_ALLOWED_BETAS: Lazy<HashSet<&'static str>> = Lazy::new(|| {
    let mut s = HashSet::new();
    s.insert(CLAUDE_CODE_BETA_HEADER);
    s.insert(INTERLEAVED_THINKING_BETA_HEADER);
    s.insert(CONTEXT_MANAGEMENT_BETA_HEADER);
    s
});
