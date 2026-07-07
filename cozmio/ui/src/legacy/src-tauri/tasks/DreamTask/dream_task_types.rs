//! Types for the dream (memory consolidation) background task.
//!
//! Split from `DreamTask/DreamTask.rs` to stay under the 300-line limit.

use std::sync::atomic::{AtomicBool, Ordering};
use std::sync::Arc;

use serde::{Deserialize, Serialize};

use crate::tasks::in_process_teammate_task::types::TaskStateBase;
use crate::tasks::pill_label::TaskType;
use crate::utils::types::TaskStatus;

// ---------------------------------------------------------------------------
// DreamTurn
// ---------------------------------------------------------------------------

/// A single assistant turn from the dream agent, tool uses collapsed to a count.
#[derive(Debug, Clone, Serialize, Deserialize)]
#[serde(rename_all = "camelCase")]
pub struct DreamTurn {
    /// The assistant's text response.
    pub text: String,
    /// Number of tool_use blocks in this turn.
    pub tool_use_count: u32,
}

// ---------------------------------------------------------------------------
// DreamPhase
// ---------------------------------------------------------------------------

/// Phase of the dream task.
#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize)]
#[serde(rename_all = "snake_case")]
pub enum DreamPhase {
    /// Dream agent has been launched but hasn't produced any file changes yet.
    Starting,
    /// Dream agent has produced at least one Edit/Write tool_use.
    Updating,
}

// ---------------------------------------------------------------------------
// DreamTaskState
// ---------------------------------------------------------------------------

/// State for a dream (memory consolidation) background task.
#[derive(Debug, Clone)]
pub struct DreamTaskState {
    // --- TaskStateBase fields (flattened) ---
    pub id: String,
    pub task_type: TaskType,
    pub status: TaskStatus,
    pub description: String,
    pub tool_use_id: Option<String>,
    pub start_time: i64,
    pub end_time: Option<i64>,
    pub total_paused_ms: Option<i64>,
    pub output_file: String,
    pub output_offset: u64,
    pub notified: bool,

    // --- Dream-specific fields ---
    pub phase: DreamPhase,
    pub sessions_reviewing: u32,
    pub files_touched: Vec<String>,
    pub turns: Vec<DreamTurn>,
    pub abort_flag: Option<Arc<AtomicBool>>,
    pub prior_mtime: i64,
}

// ---------------------------------------------------------------------------
// Serialization
// ---------------------------------------------------------------------------

impl Serialize for DreamTaskState {
    fn serialize<S>(&self, serializer: S) -> Result<S::Ok, S::Error>
    where
        S: serde::Serializer,
    {
        use serde::ser::SerializeStruct;

        let mut s = serializer.serialize_struct("DreamTaskState", 16)?;
        s.serialize_field("id", &self.id)?;
        s.serialize_field("type", "dream")?;
        s.serialize_field("status", &self.status)?;
        s.serialize_field("description", &self.description)?;
        s.serialize_field("toolUseId", &self.tool_use_id)?;
        s.serialize_field("startTime", &self.start_time)?;
        s.serialize_field("endTime", &self.end_time)?;
        s.serialize_field("totalPausedMs", &self.total_paused_ms)?;
        s.serialize_field("outputFile", &self.output_file)?;
        s.serialize_field("outputOffset", &self.output_offset)?;
        s.serialize_field("notified", &self.notified)?;
        s.serialize_field("phase", &self.phase)?;
        s.serialize_field("sessionsReviewing", &self.sessions_reviewing)?;
        s.serialize_field("filesTouched", &self.files_touched)?;
        s.serialize_field("turns", &self.turns)?;
        s.serialize_field("priorMtime", &self.prior_mtime)?;
        s.end()
    }
}

impl<'de> Deserialize<'de> for DreamTaskState {
    fn deserialize<D>(deserializer: D) -> Result<Self, D::Error>
    where
        D: serde::Deserializer<'de>,
    {
        #[derive(Deserialize)]
        #[serde(rename_all = "camelCase")]
        struct Helper {
            id: String,
            #[serde(alias = "taskType", rename = "type")]
            task_type_str: String,
            status: TaskStatus,
            description: String,
            tool_use_id: Option<String>,
            start_time: i64,
            end_time: Option<i64>,
            total_paused_ms: Option<i64>,
            output_file: String,
            output_offset: u64,
            notified: bool,
            phase: DreamPhase,
            sessions_reviewing: u32,
            files_touched: Vec<String>,
            turns: Vec<DreamTurn>,
            prior_mtime: i64,
        }

        let h = Helper::deserialize(deserializer)?;

        if h.task_type_str != "dream" {
            return Err(serde::de::Error::custom(format!(
                "expected type 'dream', got '{}'",
                h.task_type_str
            )));
        }

        Ok(DreamTaskState {
            id: h.id,
            task_type: TaskType::Dream,
            status: h.status,
            description: h.description,
            tool_use_id: h.tool_use_id,
            start_time: h.start_time,
            end_time: h.end_time,
            total_paused_ms: h.total_paused_ms,
            output_file: h.output_file,
            output_offset: h.output_offset,
            notified: h.notified,
            phase: h.phase,
            sessions_reviewing: h.sessions_reviewing,
            files_touched: h.files_touched,
            turns: h.turns,
            abort_flag: None,
            prior_mtime: h.prior_mtime,
        })
    }
}

// ---------------------------------------------------------------------------
// TaskStateBase access + abort helpers
// ---------------------------------------------------------------------------

impl DreamTaskState {
    /// Extract the `TaskStateBase` portion of this state.
    pub fn base(&self) -> TaskStateBase {
        TaskStateBase {
            id: self.id.clone(),
            task_type: self.task_type.clone(),
            status: self.status.clone(),
            description: self.description.clone(),
            tool_use_id: self.tool_use_id.clone(),
            start_time: self.start_time,
            end_time: self.end_time,
            total_paused_ms: self.total_paused_ms,
            output_file: self.output_file.clone(),
            output_offset: self.output_offset,
            notified: self.notified,
        }
    }

    /// Signal the abort flag.
    pub fn request_abort(&self) {
        if let Some(ref flag) = self.abort_flag {
            flag.store(true, Ordering::Release);
        }
    }

    /// Check whether abort has been requested.
    pub fn is_abort_requested(&self) -> bool {
        self.abort_flag
            .as_ref()
            .map_or(false, |f| f.load(Ordering::Acquire))
    }
}
