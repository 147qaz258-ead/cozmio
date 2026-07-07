//! Shared application state and in-process stores (RP-14).
//!
//! Each store is wrapped in `Arc<Mutex<..>>` so tools can read/mutate
//! state from any thread without requiring a single mutable reference.

use std::path::PathBuf;
use std::sync::{Arc, Mutex};

use serde::{Deserialize, Serialize};

/// Shared application state for tool handlers.
#[derive(Debug, Clone, Default)]
pub struct AppState {
    pub data_dir: PathBuf,
    pub tasks: Arc<Mutex<TaskStore>>,
    pub teams: Arc<Mutex<TeamStore>>,
    pub plan_mode: Arc<Mutex<PlanModeState>>,
    pub worktrees: Arc<Mutex<WorktreeStore>>,
    /// Hook configuration loaded from settings.json.
    /// `None` when no hook runtime is available.
    pub hook_config: Option<cozmio_hooks::HookConfig>,
}

// ---------------------------------------------------------------------------
// TaskStore
// ---------------------------------------------------------------------------

#[derive(Debug, Clone, Default)]
pub struct TaskStore {
    tasks: Vec<TaskEntry>,
}

#[derive(Debug, Clone, Serialize, Deserialize)]
pub struct TaskEntry {
    pub id: String,
    pub description: String,
    pub status: String,
}

impl TaskStore {
    pub fn create(&mut self, id: String, description: String) {
        self.tasks.push(TaskEntry {
            id,
            description,
            status: "pending".into(),
        });
    }

    pub fn get(&self, id: &str) -> Option<&TaskEntry> {
        self.tasks.iter().find(|t| t.id == id)
    }

    pub fn list(&self) -> &[TaskEntry] {
        &self.tasks
    }

    pub fn stop(&mut self, id: &str) -> bool {
        if let Some(t) = self.tasks.iter_mut().find(|t| t.id == id) {
            t.status = "stopped".into();
            true
        } else {
            false
        }
    }

    pub fn update(&mut self, id: &str, status: String) -> bool {
        if let Some(t) = self.tasks.iter_mut().find(|t| t.id == id) {
            t.status = status;
            true
        } else {
            false
        }
    }
}

// ---------------------------------------------------------------------------
// TeamStore
// ---------------------------------------------------------------------------

#[derive(Debug, Clone, Default)]
pub struct TeamStore {
    teams: Vec<TeamEntry>,
}

#[derive(Debug, Clone, Serialize, Deserialize)]
pub struct TeamEntry {
    pub id: String,
    pub name: String,
    pub members: Vec<String>,
}

impl TeamStore {
    pub fn create(&mut self, id: String, name: String, members: Vec<String>) {
        self.teams.push(TeamEntry { id, name, members });
    }

    pub fn delete(&mut self, id: &str) -> bool {
        let before = self.teams.len();
        self.teams.retain(|t| t.id != id);
        before != self.teams.len()
    }
}

// ---------------------------------------------------------------------------
// PlanModeState
// ---------------------------------------------------------------------------

#[derive(Debug, Clone, Default)]
pub struct PlanModeState {
    active: bool,
}

impl PlanModeState {
    pub fn enter(&mut self) {
        self.active = true;
    }

    pub fn exit(&mut self) {
        self.active = false;
    }

    pub fn is_active(&self) -> bool {
        self.active
    }
}

// ---------------------------------------------------------------------------
// WorktreeStore
// ---------------------------------------------------------------------------

#[derive(Debug, Clone, Default)]
pub struct WorktreeStore {
    worktrees: Vec<WorktreeEntry>,
}

#[derive(Debug, Clone, Serialize, Deserialize)]
pub struct WorktreeEntry {
    pub id: String,
    pub path: String,
}

impl WorktreeStore {
    pub fn enter(&mut self, id: String, path: String) {
        self.worktrees.push(WorktreeEntry { id, path });
    }

    pub fn exit(&mut self, id: &str) -> bool {
        let before = self.worktrees.len();
        self.worktrees.retain(|w| w.id != id);
        before != self.worktrees.len()
    }
}
