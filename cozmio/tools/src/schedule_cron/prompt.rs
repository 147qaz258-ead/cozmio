//! `schedule_cron` tool prompts: name constants, descriptions, and
//! JSON specs for CronCreate / CronDelete / CronList.
//!
//! The cron scheduling system combines a build-time feature gate with
//! a runtime GrowthBook kill-switch. In this Rust port the feature
//! gate is replaced by a simple runtime flag (`is_kairos_cron_enabled`)
//! because Tauri does not use Bun dead-code elimination.

use once_cell::sync::Lazy;
use serde_json::{json, Value};

// ---------------------------------------------------------------------------
// Feature gates (simplified for Tauri: no build-time feature flags)
// ---------------------------------------------------------------------------

/// Default auto-expiry for recurring jobs (7 days), in days.
pub const DEFAULT_MAX_AGE_DAYS: u64 = 7;

/// Maximum number of concurrent scheduled jobs.
pub const MAX_JOBS: usize = 50;

/// Whether the cron scheduling subsystem is enabled at all.
/// In the TS original this consults a GrowthBook flag; here we
/// default to `true` and allow an env-var override.
pub fn is_kairos_cron_enabled() -> bool {
    std::env::var("CLAUDE_CODE_DISABLE_CRON")
        .map(|v| v != "1" && v.to_lowercase() != "true")
        .unwrap_or(true)
}

/// Whether durable (disk-persisted) cron jobs are allowed.
/// Defaults to `true`.
pub fn is_durable_cron_enabled() -> bool {
    std::env::var("CLAUDE_CODE_DISABLE_DURABLE_CRON")
        .map(|v| v != "1" && v.to_lowercase() != "true")
        .unwrap_or(true)
}

// ---------------------------------------------------------------------------
// Tool name constants
// ---------------------------------------------------------------------------

pub const CRON_CREATE_TOOL_NAME: &str = "CronCreate";
pub const CRON_DELETE_TOOL_NAME: &str = "CronDelete";
pub const CRON_LIST_TOOL_NAME: &str = "CronList";

// ---------------------------------------------------------------------------
// Descriptions
// ---------------------------------------------------------------------------

pub const CRON_CREATE_DESCRIPTION: &str =
    "Schedule a prompt to run at a future time — either recurring on a cron schedule, or once at a specific time.";

pub const CRON_DELETE_DESCRIPTION: &str = "Cancel a scheduled cron job by ID";

pub const CRON_LIST_DESCRIPTION: &str = "List scheduled cron jobs";

// ---------------------------------------------------------------------------
// JSON specs
// ---------------------------------------------------------------------------

pub static CRON_CREATE_SPEC: Lazy<Value> = Lazy::new(|| {
    json!({
        "type": "function",
        "function": {
            "name": CRON_CREATE_TOOL_NAME,
            "description": CRON_CREATE_DESCRIPTION,
            "parameters": {
                "type": "object",
                "properties": {
                    "cron": {
                        "type": "string",
                        "description": "Standard 5-field cron expression in local time: \"M H DoM Mon DoW\" (e.g. \"*/5 * * * *\" = every 5 minutes, \"30 14 28 2 *\" = Feb 28 at 2:30pm local once)."
                    },
                    "prompt": {
                        "type": "string",
                        "description": "The prompt to enqueue at each fire time."
                    },
                    "recurring": {
                        "type": "boolean",
                        "description": format!("true (default) = fire on every cron match until deleted or auto-expired after {} days. false = fire once at the next match, then auto-delete.", DEFAULT_MAX_AGE_DAYS)
                    },
                    "durable": {
                        "type": "boolean",
                        "description": "true = persist to .claude/scheduled_tasks.json and survive restarts. false (default) = in-memory only, dies when this Claude session ends."
                    }
                },
                "required": ["cron", "prompt"]
            }
        }
    })
});

pub static CRON_DELETE_SPEC: Lazy<Value> = Lazy::new(|| {
    json!({
        "type": "function",
        "function": {
            "name": CRON_DELETE_TOOL_NAME,
            "description": CRON_DELETE_DESCRIPTION,
            "parameters": {
                "type": "object",
                "properties": {
                    "id": {
                        "type": "string",
                        "description": "Job ID returned by CronCreate."
                    }
                },
                "required": ["id"]
            }
        }
    })
});

pub static CRON_LIST_SPEC: Lazy<Value> = Lazy::new(|| {
    json!({
        "type": "function",
        "function": {
            "name": CRON_LIST_TOOL_NAME,
            "description": CRON_LIST_DESCRIPTION,
            "parameters": {
                "type": "object",
                "properties": {}
            }
        }
    })
});
