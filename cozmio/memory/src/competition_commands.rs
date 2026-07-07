//! Competition IPC commands.
//!
//! The current memory crate exposes competition as reminder-context assembly.

use crate::{ActivityNote, Database, MemoryCore};
use chrono::Utc;
use serde::{Deserialize, Serialize};
use std::io::Write;
use std::path::PathBuf;

use crate::commands::{embed_pending_agent_memories_impl, EvidenceRefDto};

#[derive(Debug, Clone, Serialize, Deserialize)]
pub struct CompetitionResultDto {
    pub current_activity: String,
    pub recent_context: String,
    pub related_decisions: String,
    pub relevant_skills: String,
    pub task_state: Option<String>,
    pub evidence_refs: Vec<EvidenceRefDto>,
}

#[derive(Debug, Clone, Serialize, Deserialize)]
pub struct CompetitionPreviewEntryDto {
    pub timestamp: String,
    pub window_title: String,
    pub evidence_ref_count: usize,
    pub recent_context_chars: usize,
    pub related_decisions_chars: usize,
    pub relevant_skills_chars: usize,
}

#[derive(Debug, Clone, Serialize, Deserialize)]
struct StoredCompetitionResult {
    timestamp: String,
    window_title: String,
    result: CompetitionResultDto,
}

fn memory_db_path() -> PathBuf {
    Database::memory_dir().join("cozmio.db")
}

fn open_memory_db() -> Result<Database, String> {
    Database::new(&memory_db_path()).map_err(|e| e.to_string())
}

fn preview_file_path() -> PathBuf {
    Database::memory_dir().join("competition_preview.jsonl")
}

fn save_competition_result(
    window_title: &str,
    result: &CompetitionResultDto,
) -> Result<(), String> {
    let stored = StoredCompetitionResult {
        timestamp: Utc::now().to_rfc3339(),
        window_title: window_title.to_string(),
        result: result.clone(),
    };

    let json = serde_json::to_string(&stored).map_err(|e| e.to_string())?;
    let path = preview_file_path();
    if let Some(parent) = path.parent() {
        std::fs::create_dir_all(parent).map_err(|e| e.to_string())?;
    }

    let mut file = std::fs::OpenOptions::new()
        .create(true)
        .append(true)
        .open(&path)
        .map_err(|e| e.to_string())?;
    file.write_all(json.as_bytes()).map_err(|e| e.to_string())?;
    file.write_all(b"\n").map_err(|e| e.to_string())?;
    Ok(())
}

fn load_recent_previews(limit: usize) -> Result<Vec<CompetitionPreviewEntryDto>, String> {
    let path = preview_file_path();
    if !path.exists() {
        return Ok(Vec::new());
    }

    let content = std::fs::read_to_string(&path).map_err(|e| e.to_string())?;
    let mut results = Vec::new();
    for line in content.lines().rev().take(limit) {
        if let Ok(stored) = serde_json::from_str::<StoredCompetitionResult>(line) {
            results.push(CompetitionPreviewEntryDto {
                timestamp: stored.timestamp,
                window_title: stored.window_title,
                evidence_ref_count: stored.result.evidence_refs.len(),
                recent_context_chars: stored.result.recent_context.chars().count(),
                related_decisions_chars: stored.result.related_decisions.chars().count(),
                relevant_skills_chars: stored.result.relevant_skills.chars().count(),
            });
        }
    }
    Ok(results)
}

pub async fn compete_for_context(
    _app: tauri::AppHandle,
    note_text: String,
    window_title: String,
    _token_budget: usize,
) -> Result<CompetitionResultDto, String> {
    let db = open_memory_db()?;
    let core = MemoryCore::new(&db, None);
    let competition = core.competition();

    let note = ActivityNote {
        window_title: window_title.clone(),
        content_text: note_text,
        timestamp: Utc::now(),
        current_thread_id: None,
    };

    let ctx = competition
        .build_reminder_context(&note)
        .map_err(|e| e.to_string())?;

    let result = CompetitionResultDto {
        current_activity: ctx.current_activity,
        recent_context: ctx.recent_context,
        related_decisions: ctx.related_decisions,
        relevant_skills: ctx.relevant_skills,
        task_state: ctx.task_state,
        evidence_refs: ctx
            .evidence_refs
            .into_iter()
            .map(|e| EvidenceRefDto {
                source: e.source,
                memory_type: e.memory_type,
                id: e.id,
                content_snippet: e.content_snippet,
                timestamp: e.timestamp,
            })
            .collect(),
    };

    if let Err(error) = save_competition_result(&window_title, &result) {
        log::warn!("Failed to save competition preview: {}", error);
    }

    Ok(result)
}

pub async fn get_competition_preview(
    _app: tauri::AppHandle,
    limit: usize,
) -> Result<Vec<CompetitionPreviewEntryDto>, String> {
    load_recent_previews(limit)
}

pub async fn backfill_candidate_embeddings(
    _app: tauri::AppHandle,
    limit: usize,
) -> Result<usize, String> {
    let result = embed_pending_agent_memories_impl(limit)?;
    Ok(result.embedded)
}
