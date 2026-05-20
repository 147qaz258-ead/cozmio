//! Decision Queue Module
//!
//! Standalone decision queue with JSONL persistence and Tauri IPC commands.
//!
//! Provides a persistent queue for decisions that require user action,
//! separate from shadow mode proposals. Each decision is self-contained
//! with title, reason, recommended action, alternatives, and risk level.

use chrono::Utc;
use serde::{Deserialize, Serialize};
use std::fs::{self, OpenOptions};
use std::io::{BufRead, BufReader, Write};
use std::path::PathBuf;
use std::sync::Mutex;
use uuid::Uuid;

// ---------------------------------------------------------------------------
// Constants
// ---------------------------------------------------------------------------

const MAX_DECISIONS: usize = 500;

const STATUS_PENDING: &str = "pending";
const STATUS_RESOLVED: &str = "resolved";
const STATUS_DISMISSED: &str = "dismissed";

// ---------------------------------------------------------------------------
// Store lock (same pattern as shadow_mode.rs)
// ---------------------------------------------------------------------------

static DECISION_STORE_LOCK: Mutex<()> = Mutex::new(());

// ---------------------------------------------------------------------------
// DecisionItem
// ---------------------------------------------------------------------------

#[derive(Debug, Clone, Serialize, Deserialize)]
pub struct DecisionItem {
    pub id: String,
    pub trace_id: String,
    /// One of: "dispatch_confirmation", "budget_exhaustion",
    /// "recovery_needed", "verification_missing", "memory_activation"
    pub source_kind: String,
    pub source_id: String,
    pub title: String,
    pub reason: String,
    pub recommended_action: String,
    pub alternatives: Vec<String>,
    pub blocked_session_ids: Vec<String>,
    /// One of: "low", "medium", "high"
    pub risk_level: String,
    pub created_at: String,
    pub updated_at: String,
    /// One of: "pending", "resolved", "dismissed"
    pub status: String,
    pub resolution: Option<String>,
    pub resolved_at: Option<String>,
}

// ---------------------------------------------------------------------------
// Store path
// ---------------------------------------------------------------------------

fn decision_store_path() -> PathBuf {
    if let Ok(path) = std::env::var("COZMIO_DECISIONS_PATH") {
        return PathBuf::from(path);
    }
    dirs::data_local_dir()
        .unwrap_or_else(|| PathBuf::from("."))
        .join("cozmio")
        .join("decisions")
        .join("decisions.jsonl")
}

// ---------------------------------------------------------------------------
// JSONL store primitives (unlocked — caller must hold DECISION_STORE_LOCK)
// ---------------------------------------------------------------------------

fn load_all_unlocked() -> Result<Vec<DecisionItem>, String> {
    let path = decision_store_path();
    let file = match fs::File::open(&path) {
        Ok(file) => file,
        Err(_) => return Ok(Vec::new()),
    };
    let reader = BufReader::new(file);
    let mut items = Vec::new();
    for line in reader.lines() {
        let line = line.map_err(|e| format!("Failed to read decision line: {e}"))?;
        let trimmed = line.trim();
        if trimmed.is_empty() {
            continue;
        }
        let item = serde_json::from_str::<DecisionItem>(trimmed)
            .map_err(|e| format!("Failed to parse decision item: {e}"))?;
        items.push(item);
    }
    Ok(items)
}

fn rewrite_all_unlocked(items: &[DecisionItem]) -> Result<(), String> {
    let path = decision_store_path();
    if let Some(parent) = path.parent() {
        fs::create_dir_all(parent)
            .map_err(|e| format!("Failed to create decision directory: {e}"))?;
    }
    let mut content = String::new();
    for item in items {
        let line = serde_json::to_string(item)
            .map_err(|e| format!("Failed to serialize decision: {e}"))?;
        content.push_str(&line);
        content.push('\n');
    }
    fs::write(path, content).map_err(|e| format!("Failed to write decisions: {e}"))
}

fn append_unlocked(item: &DecisionItem) -> Result<(), String> {
    let path = decision_store_path();
    if let Some(parent) = path.parent() {
        fs::create_dir_all(parent)
            .map_err(|e| format!("Failed to create decision directory: {e}"))?;
    }
    let line =
        serde_json::to_string(item).map_err(|e| format!("Failed to serialize decision: {e}"))?;
    let mut file = OpenOptions::new()
        .create(true)
        .append(true)
        .open(path)
        .map_err(|e| format!("Failed to open decision store: {e}"))?;
    writeln!(file, "{line}").map_err(|e| format!("Failed to append decision: {e}"))
}

// ---------------------------------------------------------------------------
// Public store API
// ---------------------------------------------------------------------------

/// Load all decisions from disk, sorted by created_at descending.
pub fn load_all() -> Result<Vec<DecisionItem>, String> {
    let _guard = DECISION_STORE_LOCK
        .lock()
        .map_err(|_| String::from("decision store lock poisoned"))?;
    let mut items = load_all_unlocked()?;
    items.sort_by(|a, b| b.created_at.cmp(&a.created_at));
    Ok(items)
}

/// Append a single decision to the store.
pub fn append_decision(item: &DecisionItem) -> Result<(), String> {
    let _guard = DECISION_STORE_LOCK
        .lock()
        .map_err(|_| String::from("decision store lock poisoned"))?;
    append_unlocked(item)
}

/// Update a decision by id: set status, resolution, resolved_at.
/// Rewrites the entire file (same pattern as shadow_mode).
pub fn update_decision(
    id: &str,
    status: &str,
    resolution: Option<&str>,
) -> Result<DecisionItem, String> {
    let _guard = DECISION_STORE_LOCK
        .lock()
        .map_err(|_| String::from("decision store lock poisoned"))?;
    let mut items = load_all_unlocked()?;
    let item = items
        .iter_mut()
        .find(|item| item.id == id)
        .ok_or_else(|| format!("Decision not found: {id}"))?;
    item.status = status.to_string();
    item.resolution = resolution.map(|s| s.to_string());
    item.resolved_at = Some(Utc::now().to_rfc3339());
    item.updated_at = Utc::now().to_rfc3339();
    let updated = item.clone();
    rewrite_all_unlocked(&items)?;
    Ok(updated)
}

/// List only pending decisions, sorted by created_at ascending (oldest first).
pub fn list_pending() -> Result<Vec<DecisionItem>, String> {
    let _guard = DECISION_STORE_LOCK
        .lock()
        .map_err(|_| String::from("decision store lock poisoned"))?;
    let mut items = load_all_unlocked()?;
    items.retain(|item| item.status == STATUS_PENDING);
    items.sort_by(|a, b| a.created_at.cmp(&b.created_at));
    Ok(items)
}

// ---------------------------------------------------------------------------
// Helper: create_decision
// ---------------------------------------------------------------------------

/// Create a new DecisionItem with auto-generated id and timestamps.
///
/// `source_kind` must be one of: "dispatch_confirmation", "budget_exhaustion",
/// "recovery_needed", "verification_missing", "memory_activation".
pub fn create_decision(
    trace_id: &str,
    source_kind: &str,
    source_id: &str,
    title: &str,
    reason: &str,
    recommended_action: &str,
    alternatives: Vec<String>,
    blocked_session_ids: Vec<String>,
    risk_level: &str,
) -> DecisionItem {
    let now = Utc::now().to_rfc3339();
    DecisionItem {
        id: format!("decision-{}", Uuid::new_v4()),
        trace_id: trace_id.to_string(),
        source_kind: source_kind.to_string(),
        source_id: source_id.to_string(),
        title: title.to_string(),
        reason: reason.to_string(),
        recommended_action: recommended_action.to_string(),
        alternatives,
        blocked_session_ids,
        risk_level: risk_level.to_string(),
        created_at: now.clone(),
        updated_at: now,
        status: STATUS_PENDING.to_string(),
        resolution: None,
        resolved_at: None,
    }
}

// ---------------------------------------------------------------------------
// Tauri IPC Commands
// ---------------------------------------------------------------------------

/// List decisions. Optionally filter by status ("pending", "resolved",
/// "dismissed", or "all"). Defaults to "all".
#[tauri::command]
pub fn list_decisions(status: Option<String>) -> Result<Vec<DecisionItem>, String> {
    let filter = status.unwrap_or_else(|| "all".to_string());
    let items = load_all()?;
    if filter == "all" {
        Ok(items)
    } else {
        Ok(items.into_iter().filter(|i| i.status == filter).collect())
    }
}

/// Resolve a pending decision with a resolution string.
#[tauri::command]
pub fn resolve_decision(id: String, resolution: String) -> Result<(), String> {
    let _guard = DECISION_STORE_LOCK
        .lock()
        .map_err(|_| String::from("decision store lock poisoned"))?;
    let mut items = load_all_unlocked()?;
    let item = items
        .iter_mut()
        .find(|item| item.id == id)
        .ok_or_else(|| format!("Decision not found: {id}"))?;
    if item.status != STATUS_PENDING {
        return Err(format!(
            "Decision is not pending: {} (status={})",
            id, item.status
        ));
    }
    item.status = STATUS_RESOLVED.to_string();
    item.resolution = Some(resolution);
    item.resolved_at = Some(Utc::now().to_rfc3339());
    item.updated_at = Utc::now().to_rfc3339();
    rewrite_all_unlocked(&items)
}

/// Dismiss a pending decision without resolving it.
#[tauri::command]
pub fn dismiss_decision(id: String) -> Result<(), String> {
    let _guard = DECISION_STORE_LOCK
        .lock()
        .map_err(|_| String::from("decision store lock poisoned"))?;
    let mut items = load_all_unlocked()?;
    let item = items
        .iter_mut()
        .find(|item| item.id == id)
        .ok_or_else(|| format!("Decision not found: {id}"))?;
    if item.status != STATUS_PENDING {
        return Err(format!(
            "Decision is not pending: {} (status={})",
            id, item.status
        ));
    }
    item.status = STATUS_DISMISSED.to_string();
    item.resolved_at = Some(Utc::now().to_rfc3339());
    item.updated_at = Utc::now().to_rfc3339();
    rewrite_all_unlocked(&items)
}

// ---------------------------------------------------------------------------
// Tests
// ---------------------------------------------------------------------------

#[cfg(test)]
mod tests {
    use super::*;

    fn with_temp_store<T>(test: impl FnOnce() -> T) -> T {
        let _lock = crate::trace_ledger::DISK_TEST_LOCK
            .lock()
            .unwrap_or_else(|e| e.into_inner());
        let temp = tempfile::tempdir().unwrap();
        let path = temp.path().join("decisions.jsonl");
        std::env::set_var("COZMIO_DECISIONS_PATH", &path);
        let result = test();
        std::env::remove_var("COZMIO_DECISIONS_PATH");
        result
    }

    fn sample_decision() -> DecisionItem {
        create_decision(
            "trace-1",
            "dispatch_confirmation",
            "source-1",
            "Should dispatch task?",
            "Model suggests dispatching a new task",
            "dispatch_task",
            vec!["skip".to_string(), "defer".to_string()],
            vec!["session-1".to_string()],
            "medium",
        )
    }

    #[test]
    fn create_decision_has_auto_fields() {
        let item = sample_decision();
        assert!(item.id.starts_with("decision-"));
        assert!(!item.created_at.is_empty());
        assert_eq!(item.status, "pending");
        assert!(item.resolution.is_none());
        assert!(item.resolved_at.is_none());
    }

    #[test]
    fn append_and_load_roundtrip() {
        with_temp_store(|| {
            let item = sample_decision();
            append_decision(&item).expect("append decision");
            let all = load_all().expect("load all");
            assert_eq!(all.len(), 1);
            assert_eq!(all[0].id, item.id);
            assert_eq!(all[0].title, "Should dispatch task?");
            assert_eq!(all[0].risk_level, "medium");
        });
    }

    #[test]
    fn list_pending_filters_resolved() {
        with_temp_store(|| {
            let mut item1 = sample_decision();
            item1.id = "decision-a".to_string();
            append_decision(&item1).expect("append 1");

            let mut item2 = sample_decision();
            item2.id = "decision-b".to_string();
            append_decision(&item2).expect("append 2");

            // Resolve item1
            update_decision("decision-a", "resolved", Some("done")).expect("resolve");

            let pending = list_pending().expect("list pending");
            assert_eq!(pending.len(), 1);
            assert_eq!(pending[0].id, "decision-b");
        });
    }

    #[test]
    fn resolve_decision_sets_fields() {
        with_temp_store(|| {
            let item = sample_decision();
            append_decision(&item).expect("append");

            let updated = update_decision(&item.id, "resolved", Some("approved")).expect("resolve");
            assert_eq!(updated.status, "resolved");
            assert_eq!(updated.resolution.as_deref(), Some("approved"));
            assert!(updated.resolved_at.is_some());
        });
    }

    #[test]
    fn resolve_command_rejects_non_pending() {
        with_temp_store(|| {
            let item = sample_decision();
            append_decision(&item).expect("append");
            dismiss_decision(item.id.clone()).expect("dismiss");
            let result = resolve_decision(item.id.clone(), "too late".to_string());
            assert!(result.is_err());
            assert!(result.unwrap_err().contains("not pending"));
        });
    }

    #[test]
    fn dismiss_command_sets_status() {
        with_temp_store(|| {
            let item = sample_decision();
            append_decision(&item).expect("append");
            dismiss_decision(item.id.clone()).expect("dismiss");

            let all = load_all().expect("load all");
            assert_eq!(all[0].status, "dismissed");
            assert!(all[0].resolved_at.is_some());
        });
    }

    #[test]
    fn list_decisions_command_with_status_filter() {
        with_temp_store(|| {
            let mut item1 = sample_decision();
            item1.id = "decision-x".to_string();
            append_decision(&item1).expect("append 1");

            let mut item2 = sample_decision();
            item2.id = "decision-y".to_string();
            append_decision(&item2).expect("append 2");

            dismiss_decision("decision-y".to_string()).expect("dismiss");

            let all = list_decisions(Some("all".to_string())).expect("all");
            assert_eq!(all.len(), 2);

            let pending = list_decisions(Some("pending".to_string())).expect("pending");
            assert_eq!(pending.len(), 1);
            assert_eq!(pending[0].id, "decision-x");

            let dismissed = list_decisions(Some("dismissed".to_string())).expect("dismissed");
            assert_eq!(dismissed.len(), 1);
            assert_eq!(dismissed[0].id, "decision-y");
        });
    }

    #[test]
    fn update_decision_not_found() {
        with_temp_store(|| {
            let result = update_decision("nonexistent", "resolved", None);
            assert!(result.is_err());
            assert!(result.unwrap_err().contains("not found"));
        });
    }
}
