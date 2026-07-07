//! `CronCreate` tool: schedule a prompt to run at a future time,
//! either recurring on a cron schedule or once at a specific time.
//!
//! Persists cron tasks to `{data_dir}/cron_tasks.json` via CronTaskStore.

use std::fs;
use std::path::PathBuf;

use once_cell::sync::Lazy;
use serde::{Deserialize, Serialize};
use serde_json::Value;

use crate::tool_def::required_str;
use crate::{ToolCapability, ToolContext, ToolDef, ToolError, ToolExecutionKind};

use super::prompt::{
    is_durable_cron_enabled, is_kairos_cron_enabled, CRON_CREATE_SPEC, CRON_CREATE_TOOL_NAME,
    DEFAULT_MAX_AGE_DAYS, MAX_JOBS,
};

// ---------------------------------------------------------------------------
// CronTaskStore: JSON file persistence
// ---------------------------------------------------------------------------

/// A single cron task entry stored on disk.
#[derive(Debug, Clone, Serialize, Deserialize)]
pub struct CronTask {
    pub id: String,
    pub cron: String,
    pub prompt: String,
    pub recurring: bool,
    pub durable: bool,
    pub human_schedule: String,
    /// ISO 8601 timestamp when the task was created.
    pub created_at: String,
}

/// File-backed store for cron tasks.
pub struct CronTaskStore {
    path: PathBuf,
}

impl CronTaskStore {
    /// Create a store pointing at `{data_dir}/cron_tasks.json`.
    pub fn new(data_dir: &PathBuf) -> Self {
        Self {
            path: data_dir.join("cron_tasks.json"),
        }
    }

    /// Load all tasks from disk. Returns an empty vec if the file does not exist.
    pub fn load(&self) -> Result<Vec<CronTask>, ToolError> {
        if !self.path.exists() {
            return Ok(vec![]);
        }
        let content = fs::read_to_string(&self.path).map_err(|e| {
            ToolError::new(
                "cron_store_read_failed",
                format!("Failed to read cron_tasks.json: {}", e),
            )
        })?;
        if content.trim().is_empty() {
            return Ok(vec![]);
        }
        serde_json::from_str(&content).map_err(|e| {
            ToolError::new(
                "cron_store_parse_failed",
                format!("Failed to parse cron_tasks.json: {}", e),
            )
        })
    }

    /// Atomically save all tasks to disk.
    pub fn save(&self, tasks: &[CronTask]) -> Result<(), ToolError> {
        let tmp_path = self.path.with_extension("json.tmp");

        if let Some(parent) = self.path.parent() {
            fs::create_dir_all(parent).map_err(|e| {
                ToolError::new(
                    "cron_store_write_failed",
                    format!("Failed to create cron store directory: {}", e),
                )
            })?;
        }

        let content = serde_json::to_string_pretty(tasks).map_err(|e| {
            ToolError::new(
                "serialization_failed",
                format!("Failed to serialize cron tasks: {}", e),
            )
        })?;

        fs::write(&tmp_path, &content).map_err(|e| {
            ToolError::new(
                "cron_store_write_failed",
                format!("Failed to write cron_tasks.json.tmp: {}", e),
            )
        })?;

        fs::rename(&tmp_path, &self.path).map_err(|e| {
            let _ = fs::remove_file(&tmp_path);
            ToolError::new(
                "cron_store_write_failed",
                format!("Failed to rename cron_tasks.json.tmp: {}", e),
            )
        })
    }

    /// Add a task and persist.
    pub fn add(&self, task: CronTask) -> Result<(), ToolError> {
        let mut tasks = self.load()?;
        if tasks.len() >= MAX_JOBS {
            return Err(ToolError::new(
                "cron_limit_reached",
                format!(
                    "Maximum number of cron jobs ({}) reached. Delete existing jobs first.",
                    MAX_JOBS
                ),
            ));
        }
        tasks.push(task);
        self.save(&tasks)
    }

    /// Delete a task by ID. Returns true if a task was found and removed.
    pub fn delete(&self, id: &str) -> Result<bool, ToolError> {
        let mut tasks = self.load()?;
        let before = tasks.len();
        tasks.retain(|t| t.id != id);
        let removed = tasks.len() < before;
        if removed {
            self.save(&tasks)?;
        }
        Ok(removed)
    }
}

// ---------------------------------------------------------------------------
// Output types
// ---------------------------------------------------------------------------

#[derive(Debug, Clone, Serialize)]
pub struct CronCreateOutput {
    pub status: &'static str,
    pub id: String,
    pub cron: String,
    pub human_schedule: String,
    pub recurring: bool,
    #[serde(skip_serializing_if = "Option::is_none")]
    pub durable: Option<bool>,
    pub message: String,
}

// ---------------------------------------------------------------------------
// Tool struct
// ---------------------------------------------------------------------------

pub struct CronCreateTool;

impl ToolDef for CronCreateTool {
    fn name(&self) -> &'static str {
        CRON_CREATE_TOOL_NAME
    }

    fn description(&self) -> &'static str {
        super::prompt::CRON_CREATE_DESCRIPTION
    }

    fn spec(&self) -> &'static Lazy<Value> {
        &CRON_CREATE_SPEC
    }

    fn execution(&self) -> ToolExecutionKind {
        ToolExecutionKind::InProcess
    }

    fn capability(&self) -> ToolCapability {
        ToolCapability::Write
    }

    fn is_concurrency_safe(&self) -> bool {
        false
    }

    fn model_visible(&self) -> bool {
        is_kairos_cron_enabled()
    }

    fn execute(&self, ctx: &ToolContext, args: &Value) -> Result<Value, ToolError> {
        let cron = required_str(args, "cron")?;
        let prompt_text = required_str(args, "prompt")?;
        let recurring = args
            .get("recurring")
            .and_then(|v| v.as_bool())
            .unwrap_or(true);
        let durable = args
            .get("durable")
            .and_then(|v| v.as_bool())
            .unwrap_or(false);

        // Validate cron expression format (5 fields).
        let fields: Vec<&str> = cron.split_whitespace().collect();
        if fields.len() != 5 {
            return Err(ToolError::new(
                "invalid_argument",
                format!(
                    "Invalid cron expression '{}'. Expected 5 fields: M H DoM Mon DoW.",
                    cron
                ),
            ));
        }

        // Kill switch forces session-only; schema stays stable so the model
        // sees no validation errors when the gate flips mid-session.
        let effective_durable = durable && is_durable_cron_enabled();

        let id = format!("cron-{}", uuid::Uuid::new_v4());
        let human_schedule = format_cron_human(cron);
        let created_at = chrono::Utc::now().to_rfc3339();

        let task = CronTask {
            id: id.clone(),
            cron: cron.to_string(),
            prompt: prompt_text.to_string(),
            recurring,
            durable: effective_durable,
            human_schedule: human_schedule.clone(),
            created_at,
        };

        // Persist to CronTaskStore.
        let store = CronTaskStore::new(&ctx.data_dir);
        store.add(task)?;

        let message = if effective_durable {
            format!(
                "Cron task created and persisted. Auto-expires after {} days.",
                DEFAULT_MAX_AGE_DAYS
            )
        } else {
            "Cron task created (session-only, will not survive restart).".to_string()
        };

        let output = CronCreateOutput {
            status: "cron_created",
            id,
            cron: cron.to_string(),
            human_schedule,
            recurring,
            durable: if effective_durable { Some(true) } else { None },
            message,
        };

        serde_json::to_value(output)
            .map_err(|e| ToolError::new("serialization_failed", e.to_string()))
    }
}

// ---------------------------------------------------------------------------
// Helpers
// ---------------------------------------------------------------------------

/// Minimal cron-to-human formatter for the 5-field format.
/// A full implementation would use a cron parser library.
fn format_cron_human(cron: &str) -> String {
    let parts: Vec<&str> = cron.split_whitespace().collect();
    if parts.len() != 5 {
        return cron.to_string();
    }
    let (minute, hour, dom, month, dow) = (parts[0], parts[1], parts[2], parts[3], parts[4]);

    // Handle common patterns.
    if minute.starts_with("*/") && hour == "*" && dom == "*" && month == "*" && dow == "*" {
        let n = &minute[2..];
        return format!("every {} minutes", n);
    }
    if minute == "0" && hour == "*" && dom == "*" && month == "*" && dow == "*" {
        return "hourly".to_string();
    }
    if dom == "*" && month == "*" {
        if dow == "*" {
            return format!("daily at {}:{}", hour, minute);
        }
        return format!("{} at {}:{}", dow, hour, minute);
    }
    if dom != "*" && month != "*" && dow == "*" {
        return format!("{} {} at {}:{}", month, dom, hour, minute);
    }
    // Fallback: raw expression.
    cron.to_string()
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn cron_create_output_serializes() {
        let output = CronCreateOutput {
            status: "cron_created",
            id: "cron-123".to_string(),
            cron: "*/5 * * * *".to_string(),
            human_schedule: "every 5 minutes".to_string(),
            recurring: true,
            durable: Some(true),
            message: "Cron task created and persisted.".to_string(),
        };
        let value = serde_json::to_value(&output).expect("serialization must succeed");
        assert_eq!(value["id"], "cron-123");
        assert_eq!(value["recurring"], true);
        assert_eq!(value["durable"], true);
        assert_eq!(value["status"], "cron_created");
    }

    #[test]
    fn format_cron_human_every_5_min() {
        assert_eq!(format_cron_human("*/5 * * * *"), "every 5 minutes");
    }

    #[test]
    fn format_cron_human_hourly() {
        assert_eq!(format_cron_human("0 * * * *"), "hourly");
    }

    #[test]
    fn cron_task_store_roundtrip() {
        let dir = tempfile::tempdir().expect("tempdir");
        let data_dir = PathBuf::from(dir.path());
        let store = CronTaskStore::new(&data_dir);

        // Initially empty.
        let tasks = store.load().expect("load should succeed");
        assert!(tasks.is_empty());

        // Add a task.
        let task = CronTask {
            id: "cron-test-1".to_string(),
            cron: "*/5 * * * *".to_string(),
            prompt: "test prompt".to_string(),
            recurring: true,
            durable: false,
            human_schedule: "every 5 minutes".to_string(),
            created_at: "2026-01-01T00:00:00Z".to_string(),
        };
        store.add(task).expect("add should succeed");

        // Load and verify.
        let tasks = store.load().expect("load should succeed");
        assert_eq!(tasks.len(), 1);
        assert_eq!(tasks[0].id, "cron-test-1");

        // Delete.
        let removed = store.delete("cron-test-1").expect("delete should succeed");
        assert!(removed);

        // Now empty.
        let tasks = store.load().expect("load should succeed");
        assert!(tasks.is_empty());
    }

    #[test]
    fn cron_task_store_delete_nonexistent() {
        let dir = tempfile::tempdir().expect("tempdir");
        let data_dir = PathBuf::from(dir.path());
        let store = CronTaskStore::new(&data_dir);

        let removed = store.delete("nonexistent").expect("should succeed");
        assert!(!removed);
    }
}
