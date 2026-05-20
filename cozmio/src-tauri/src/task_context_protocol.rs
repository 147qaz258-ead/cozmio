use chrono::Utc;
use serde::{Deserialize, Serialize};
use sha256::digest;
use std::fs;
use std::path::{Path, PathBuf};

pub const MEMORY_TASKS_DIR_NAME: &str = "tasks";
pub const CURRENT_TASKS_DIR_NAME: &str = "current";
pub const TASK_BRIEF_FILE_NAME: &str = "brief.md";
pub const TASK_AMENDMENTS_FILE_NAME: &str = "amendments.md";
pub const TASK_MATERIALS_FILE_NAME: &str = "materials.md";
pub const TASK_DECISIONS_FILE_NAME: &str = "decisions.md";
pub const TASK_OPEN_QUESTIONS_FILE_NAME: &str = "open_questions.md";
pub const TASK_MANIFEST_FILE_NAME: &str = "manifest.json";
pub const CURRENT_TASK_POINTER_FILE_NAME: &str = "current_task_id.txt";
pub const TASK_PROPOSALS_DIR_NAME: &str = "proposals";
pub const TASK_PROPOSALS_PENDING_DIR_NAME: &str = "pending";
pub const TASK_PROPOSALS_ACCEPTED_DIR_NAME: &str = "accepted";
pub const TASK_PROPOSALS_REJECTED_DIR_NAME: &str = "rejected";
pub const TASK_PROPOSALS_DEFERRED_DIR_NAME: &str = "deferred";

#[derive(Debug, Clone, Serialize, Deserialize, PartialEq, Eq)]
pub struct TaskContextPaths {
    pub task_id: String,
    pub root_path: String,
    pub brief_path: String,
    pub amendments_path: String,
    pub materials_path: String,
    pub decisions_path: String,
    pub open_questions_path: String,
    pub proposals_pending_path: String,
    pub proposals_accepted_path: String,
    pub proposals_rejected_path: String,
    pub proposals_deferred_path: String,
}

#[derive(Debug, Clone, PartialEq, Eq)]
pub struct TaskContextCreateRequest {
    pub task_id: String,
    pub brief: String,
    pub materials: String,
    pub open_questions: String,
    pub source_refs: Vec<String>,
    pub created_by: String,
}

#[derive(Debug, Clone, Copy, Serialize, Deserialize, PartialEq, Eq)]
#[serde(rename_all = "snake_case")]
pub enum TaskProposalStatus {
    Pending,
    Accepted,
    EditedAccepted,
    Rejected,
    Deferred,
}

impl TaskProposalStatus {
    pub fn as_str(self) -> &'static str {
        match self {
            Self::Pending => "pending",
            Self::Accepted => "accepted",
            Self::EditedAccepted => "edited_accepted",
            Self::Rejected => "rejected",
            Self::Deferred => "deferred",
        }
    }
}

#[derive(Debug, Clone, Serialize, Deserialize, PartialEq, Eq)]
pub struct TaskProposalRecord {
    pub proposal_id: String,
    pub task_id: String,
    pub created_at: i64,
    pub source_refs: Vec<String>,
    pub proposed_title: String,
    pub proposed_next_step: String,
    pub missing_questions: Vec<String>,
    pub risk_notes: Vec<String>,
    pub agent_rationale_text: String,
    pub status: TaskProposalStatus,
    pub user_edit: Option<String>,
    pub decision_at: Option<i64>,
}

#[derive(Debug, Clone, Serialize, Deserialize, PartialEq, Eq)]
pub struct TaskContextManifest {
    pub task_id: String,
    pub created_at: i64,
    pub updated_at: i64,
    pub created_by: String,
    pub source_refs: Vec<String>,
    pub brief_sha256: String,
    pub amendments_sha256: String,
    pub materials_sha256: String,
    pub decisions_sha256: String,
    pub open_questions_sha256: String,
}

#[derive(Debug, Clone, PartialEq, Eq)]
pub struct TaskContextPromptPacket {
    pub task_id: String,
    pub brief: String,
    pub amendments: String,
    pub decisions: String,
    pub materials: String,
    pub open_questions: String,
}

impl TaskContextPromptPacket {
    pub fn to_prompt_block(&self, max_chars_per_section: usize) -> String {
        let mut lines = vec![format!("task_id: {}", self.task_id)];
        push_prompt_section(
            &mut lines,
            "current_brief",
            &self.brief,
            max_chars_per_section,
        );
        push_prompt_section(
            &mut lines,
            "latest_amendments",
            &self.amendments,
            max_chars_per_section,
        );
        push_prompt_section(
            &mut lines,
            "user_confirmed_decisions",
            &self.decisions,
            max_chars_per_section,
        );
        push_prompt_section(
            &mut lines,
            "source_materials",
            &self.materials,
            max_chars_per_section,
        );
        push_prompt_section(
            &mut lines,
            "open_questions",
            &self.open_questions,
            max_chars_per_section,
        );
        lines.join("\n")
    }
}

pub fn task_context_paths(task_id: &str) -> Result<TaskContextPaths, String> {
    let root =
        data_root_dir().ok_or_else(|| "failed to resolve local data directory".to_string())?;
    task_context_paths_at_root(&root, task_id)
}

pub fn create_task_context(request: &TaskContextCreateRequest) -> Result<TaskContextPaths, String> {
    let root =
        data_root_dir().ok_or_else(|| "failed to resolve local data directory".to_string())?;
    create_task_context_at_root(&root, request)
}

pub fn append_task_amendment(
    task_id: &str,
    amendment_text: &str,
    source_ref: &str,
) -> Result<(), String> {
    let root =
        data_root_dir().ok_or_else(|| "failed to resolve local data directory".to_string())?;
    append_task_amendment_at_root(&root, task_id, amendment_text, source_ref)
}

pub fn write_task_proposal(record: &TaskProposalRecord) -> Result<PathBuf, String> {
    let root =
        data_root_dir().ok_or_else(|| "failed to resolve local data directory".to_string())?;
    write_task_proposal_at_root(&root, record)
}

pub fn load_current_task_context_prompt_packet() -> Option<TaskContextPromptPacket> {
    let root = data_root_dir()?;
    load_current_task_context_prompt_packet_at_root(&root).ok()
}

fn data_root_dir() -> Option<PathBuf> {
    if let Ok(path) = std::env::var("COZMIO_TASK_CONTEXT_DATA_DIR") {
        let trimmed = path.trim();
        if !trimmed.is_empty() {
            return Some(PathBuf::from(trimmed));
        }
    }
    dirs::data_local_dir().map(|base| base.join("cozmio"))
}

fn current_tasks_dir(base_dir: &Path) -> PathBuf {
    base_dir
        .join("memory")
        .join(MEMORY_TASKS_DIR_NAME)
        .join(CURRENT_TASKS_DIR_NAME)
}

fn task_context_root_dir(base_dir: &Path, task_id: &str) -> Result<PathBuf, String> {
    validate_task_id(task_id)?;
    Ok(base_dir
        .join("memory")
        .join(MEMORY_TASKS_DIR_NAME)
        .join(CURRENT_TASKS_DIR_NAME)
        .join(task_id))
}

fn task_context_paths_at_root(base_dir: &Path, task_id: &str) -> Result<TaskContextPaths, String> {
    let root_path = task_context_root_dir(base_dir, task_id)?;
    let proposals_path = root_path.join(TASK_PROPOSALS_DIR_NAME);
    Ok(TaskContextPaths {
        task_id: task_id.to_string(),
        root_path: root_path.display().to_string(),
        brief_path: root_path.join(TASK_BRIEF_FILE_NAME).display().to_string(),
        amendments_path: root_path
            .join(TASK_AMENDMENTS_FILE_NAME)
            .display()
            .to_string(),
        materials_path: root_path
            .join(TASK_MATERIALS_FILE_NAME)
            .display()
            .to_string(),
        decisions_path: root_path
            .join(TASK_DECISIONS_FILE_NAME)
            .display()
            .to_string(),
        open_questions_path: root_path
            .join(TASK_OPEN_QUESTIONS_FILE_NAME)
            .display()
            .to_string(),
        proposals_pending_path: proposals_path
            .join(TASK_PROPOSALS_PENDING_DIR_NAME)
            .display()
            .to_string(),
        proposals_accepted_path: proposals_path
            .join(TASK_PROPOSALS_ACCEPTED_DIR_NAME)
            .display()
            .to_string(),
        proposals_rejected_path: proposals_path
            .join(TASK_PROPOSALS_REJECTED_DIR_NAME)
            .display()
            .to_string(),
        proposals_deferred_path: proposals_path
            .join(TASK_PROPOSALS_DEFERRED_DIR_NAME)
            .display()
            .to_string(),
    })
}

fn create_task_context_at_root(
    base_dir: &Path,
    request: &TaskContextCreateRequest,
) -> Result<TaskContextPaths, String> {
    validate_task_id(&request.task_id)?;
    let task_root = task_context_root_dir(base_dir, &request.task_id)?;
    let proposals_dir = task_root.join(TASK_PROPOSALS_DIR_NAME);
    fs::create_dir_all(proposals_dir.join(TASK_PROPOSALS_PENDING_DIR_NAME))
        .map_err(|error| format!("failed to create pending proposal directory: {error}"))?;
    fs::create_dir_all(proposals_dir.join(TASK_PROPOSALS_ACCEPTED_DIR_NAME))
        .map_err(|error| format!("failed to create accepted proposal directory: {error}"))?;
    fs::create_dir_all(proposals_dir.join(TASK_PROPOSALS_REJECTED_DIR_NAME))
        .map_err(|error| format!("failed to create rejected proposal directory: {error}"))?;
    fs::create_dir_all(proposals_dir.join(TASK_PROPOSALS_DEFERRED_DIR_NAME))
        .map_err(|error| format!("failed to create deferred proposal directory: {error}"))?;

    let brief = normalize_markdown(&request.brief);
    let amendments = format!(
        "# Amendments\n\nNo amendments recorded yet.\n\nSource refs:\n{}\n",
        format_markdown_refs(&request.source_refs)
    );
    let materials = if request.materials.trim().is_empty() {
        format!(
            "# Materials\n\n{}\n",
            format_markdown_refs(&request.source_refs)
        )
    } else {
        normalize_markdown(&request.materials)
    };
    let decisions = "# Decisions\n\nNo user-confirmed decisions recorded yet.\n".to_string();
    let open_questions = normalize_markdown(&request.open_questions);
    let created_at = Utc::now().timestamp();
    let manifest = TaskContextManifest {
        task_id: request.task_id.clone(),
        created_at,
        updated_at: created_at,
        created_by: request.created_by.trim().to_string(),
        source_refs: normalize_source_refs(&request.source_refs),
        brief_sha256: digest(&brief),
        amendments_sha256: digest(&amendments),
        materials_sha256: digest(&materials),
        decisions_sha256: digest(&decisions),
        open_questions_sha256: digest(&open_questions),
    };

    write_file_atomic(&task_root.join(TASK_BRIEF_FILE_NAME), brief.as_bytes())?;
    write_file_atomic(
        &task_root.join(TASK_AMENDMENTS_FILE_NAME),
        amendments.as_bytes(),
    )?;
    write_file_atomic(
        &task_root.join(TASK_MATERIALS_FILE_NAME),
        materials.as_bytes(),
    )?;
    write_file_atomic(
        &task_root.join(TASK_DECISIONS_FILE_NAME),
        decisions.as_bytes(),
    )?;
    write_file_atomic(
        &task_root.join(TASK_OPEN_QUESTIONS_FILE_NAME),
        open_questions.as_bytes(),
    )?;
    write_json_atomic(&task_root.join(TASK_MANIFEST_FILE_NAME), &manifest)?;
    write_file_atomic(
        &current_tasks_dir(base_dir).join(CURRENT_TASK_POINTER_FILE_NAME),
        request.task_id.as_bytes(),
    )?;

    task_context_paths_at_root(base_dir, &request.task_id)
}

fn append_task_amendment_at_root(
    base_dir: &Path,
    task_id: &str,
    amendment_text: &str,
    source_ref: &str,
) -> Result<(), String> {
    validate_task_id(task_id)?;
    let task_root = task_context_root_dir(base_dir, task_id)?;
    let amendment_path = task_root.join(TASK_AMENDMENTS_FILE_NAME);
    let previous = fs::read_to_string(&amendment_path).unwrap_or_default();
    let entry = format!(
        "\n## Amendment {}\n\nSource: {}\n\n{}\n",
        Utc::now().to_rfc3339(),
        source_ref.trim(),
        amendment_text.trim()
    );
    write_file_atomic(&amendment_path, format!("{previous}{entry}").as_bytes())
}

fn write_task_proposal_at_root(
    base_dir: &Path,
    record: &TaskProposalRecord,
) -> Result<PathBuf, String> {
    validate_task_id(&record.task_id)?;
    if record.proposal_id.trim().is_empty() {
        return Err("proposal_id must be non-empty".to_string());
    }
    let task_root = task_context_root_dir(base_dir, &record.task_id)?;
    let status_dir = match record.status {
        TaskProposalStatus::Pending => TASK_PROPOSALS_PENDING_DIR_NAME,
        TaskProposalStatus::Accepted | TaskProposalStatus::EditedAccepted => {
            TASK_PROPOSALS_ACCEPTED_DIR_NAME
        }
        TaskProposalStatus::Rejected => TASK_PROPOSALS_REJECTED_DIR_NAME,
        TaskProposalStatus::Deferred => TASK_PROPOSALS_DEFERRED_DIR_NAME,
    };
    let proposal_path = task_root
        .join(TASK_PROPOSALS_DIR_NAME)
        .join(status_dir)
        .join(format!("{}.json", record.proposal_id.trim()));
    write_json_atomic(&proposal_path, record)?;
    Ok(proposal_path)
}

fn load_current_task_context_prompt_packet_at_root(
    base_dir: &Path,
) -> Result<TaskContextPromptPacket, String> {
    let current_dir = current_tasks_dir(base_dir);
    let task_id = fs::read_to_string(current_dir.join(CURRENT_TASK_POINTER_FILE_NAME))
        .ok()
        .map(|value| value.trim().to_string())
        .filter(|value| !value.is_empty())
        .or_else(|| infer_single_task_id(&current_dir))
        .ok_or_else(|| "no current task context found".to_string())?;
    validate_task_id(&task_id)?;
    let task_root = task_context_root_dir(base_dir, &task_id)?;
    Ok(TaskContextPromptPacket {
        task_id,
        brief: read_optional_trimmed(task_root.join(TASK_BRIEF_FILE_NAME)),
        amendments: read_optional_trimmed(task_root.join(TASK_AMENDMENTS_FILE_NAME)),
        decisions: read_optional_trimmed(task_root.join(TASK_DECISIONS_FILE_NAME)),
        materials: read_optional_trimmed(task_root.join(TASK_MATERIALS_FILE_NAME)),
        open_questions: read_optional_trimmed(task_root.join(TASK_OPEN_QUESTIONS_FILE_NAME)),
    })
}

fn infer_single_task_id(current_dir: &Path) -> Option<String> {
    let entries = fs::read_dir(current_dir).ok()?;
    let mut task_ids = entries
        .filter_map(Result::ok)
        .filter_map(|entry| {
            if entry.file_type().ok()?.is_dir() {
                entry.file_name().to_str().map(str::to_string)
            } else {
                None
            }
        })
        .collect::<Vec<_>>();
    task_ids.sort();
    if task_ids.len() == 1 {
        task_ids.pop()
    } else {
        None
    }
}

fn read_optional_trimmed(path: PathBuf) -> String {
    fs::read_to_string(path)
        .map(|content| content.trim().to_string())
        .unwrap_or_default()
}

fn write_json_atomic<T: Serialize>(path: &Path, value: &T) -> Result<(), String> {
    let bytes = serde_json::to_vec_pretty(value).map_err(|error| error.to_string())?;
    write_file_atomic(path, &bytes)
}

fn write_file_atomic(path: &Path, bytes: &[u8]) -> Result<(), String> {
    let parent = path
        .parent()
        .ok_or_else(|| format!("target path has no parent: {}", path.display()))?;
    fs::create_dir_all(parent).map_err(|error| {
        format!(
            "failed to create parent directory {}: {error}",
            parent.display()
        )
    })?;
    let temp_path = path.with_file_name(format!(
        "{}.tmp_{}_{}",
        path.file_name()
            .and_then(|name| name.to_str())
            .unwrap_or("task_context"),
        std::process::id(),
        Utc::now().timestamp_nanos_opt().unwrap_or_default()
    ));
    fs::write(&temp_path, bytes)
        .map_err(|error| format!("failed to stage {}: {error}", temp_path.display()))?;
    fs::rename(&temp_path, path)
        .map_err(|error| format!("failed to commit {}: {error}", path.display()))
}

fn validate_task_id(task_id: &str) -> Result<(), String> {
    let trimmed = task_id.trim();
    if trimmed.is_empty() {
        return Err("task_id must be non-empty".to_string());
    }
    if trimmed == "." || trimmed == ".." {
        return Err("task_id cannot be a relative path marker".to_string());
    }
    if !trimmed
        .chars()
        .all(|ch| ch.is_ascii_alphanumeric() || ch == '-' || ch == '_' || ch == '.')
    {
        return Err("task_id may only contain ASCII letters, digits, '.', '-', '_'".to_string());
    }
    Ok(())
}

fn normalize_markdown(content: &str) -> String {
    let trimmed = content.trim();
    if trimmed.is_empty() {
        String::new()
    } else {
        format!("{trimmed}\n")
    }
}

fn normalize_source_refs(source_refs: &[String]) -> Vec<String> {
    let mut refs = source_refs
        .iter()
        .map(|source_ref| source_ref.trim())
        .filter(|source_ref| !source_ref.is_empty())
        .map(str::to_string)
        .collect::<Vec<_>>();
    refs.sort();
    refs.dedup();
    refs
}

fn format_markdown_refs(source_refs: &[String]) -> String {
    let refs = normalize_source_refs(source_refs);
    if refs.is_empty() {
        "- none\n".to_string()
    } else {
        refs.iter()
            .map(|source_ref| format!("- {source_ref}\n"))
            .collect()
    }
}

fn push_prompt_section(lines: &mut Vec<String>, label: &str, value: &str, max_chars: usize) {
    let trimmed = value.trim();
    if trimmed.is_empty() {
        return;
    }
    lines.push(format!("{label}:"));
    lines.push(clip_chars(trimmed, max_chars));
}

fn clip_chars(value: &str, max_chars: usize) -> String {
    let clipped: String = value.chars().take(max_chars).collect();
    if value.chars().count() > max_chars {
        format!("{clipped}...")
    } else {
        clipped
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    fn test_root(name: &str) -> PathBuf {
        let path = std::env::temp_dir().join(format!(
            "cozmio_task_context_{}_{}_{}",
            name,
            std::process::id(),
            Utc::now().timestamp_nanos_opt().unwrap_or_default()
        ));
        let _ = fs::remove_dir_all(&path);
        fs::create_dir_all(&path).unwrap();
        path
    }

    fn sample_request() -> TaskContextCreateRequest {
        TaskContextCreateRequest {
            task_id: "task-context-v0".to_string(),
            brief: "# Brief\n\nBuild factual task context protocol.".to_string(),
            materials: "# Materials\n\n- source://article-a".to_string(),
            open_questions: "# Open Questions\n\n- none".to_string(),
            source_refs: vec![
                "source://article-b".to_string(),
                "source://article-a".to_string(),
                "source://article-a".to_string(),
            ],
            created_by: "test".to_string(),
        }
    }

    #[test]
    fn create_task_context_writes_all_protocol_files() {
        let root = test_root("create");
        let paths = create_task_context_at_root(&root, &sample_request()).unwrap();
        let task_root = PathBuf::from(paths.root_path);

        assert!(task_root.join(TASK_BRIEF_FILE_NAME).exists());
        assert!(task_root.join(TASK_AMENDMENTS_FILE_NAME).exists());
        assert!(task_root.join(TASK_MATERIALS_FILE_NAME).exists());
        assert!(task_root.join(TASK_DECISIONS_FILE_NAME).exists());
        assert!(task_root.join(TASK_OPEN_QUESTIONS_FILE_NAME).exists());
        assert!(task_root.join(TASK_MANIFEST_FILE_NAME).exists());
        assert!(PathBuf::from(paths.proposals_pending_path).exists());
        assert!(PathBuf::from(paths.proposals_accepted_path).exists());
        assert!(PathBuf::from(paths.proposals_rejected_path).exists());
        assert!(PathBuf::from(paths.proposals_deferred_path).exists());
        assert_eq!(
            fs::read_to_string(current_tasks_dir(&root).join(CURRENT_TASK_POINTER_FILE_NAME))
                .unwrap(),
            "task-context-v0"
        );

        let manifest: TaskContextManifest = serde_json::from_str(
            &fs::read_to_string(task_root.join(TASK_MANIFEST_FILE_NAME)).unwrap(),
        )
        .unwrap();
        assert_eq!(
            manifest.source_refs,
            vec![
                "source://article-a".to_string(),
                "source://article-b".to_string()
            ]
        );
    }

    #[test]
    fn append_task_amendment_keeps_latest_correction_visible() {
        let root = test_root("amendment");
        create_task_context_at_root(&root, &sample_request()).unwrap();
        append_task_amendment_at_root(
            &root,
            "task-context-v0",
            "This article should be used as the ending argument.",
            "user_chat:latest",
        )
        .unwrap();

        let amendments_path = task_context_root_dir(&root, "task-context-v0")
            .unwrap()
            .join(TASK_AMENDMENTS_FILE_NAME);
        let content = fs::read_to_string(amendments_path).unwrap();
        assert!(content.contains("user_chat:latest"));
        assert!(content.contains("ending argument"));
    }

    #[test]
    fn current_task_prompt_packet_orders_amendments_before_stable_memory_can_be_added() {
        let root = test_root("prompt_packet");
        create_task_context_at_root(&root, &sample_request()).unwrap();
        append_task_amendment_at_root(
            &root,
            "task-context-v0",
            "Latest user amendment overrides older stable memory.",
            "user_chat:override",
        )
        .unwrap();

        let packet = load_current_task_context_prompt_packet_at_root(&root).unwrap();
        let block = packet.to_prompt_block(400);

        assert!(block.contains("current_brief:"));
        assert!(block.contains("latest_amendments:"));
        assert!(block.contains("Latest user amendment overrides"));
        assert!(block.find("latest_amendments:") < block.find("user_confirmed_decisions:"));
    }

    #[test]
    fn proposal_is_written_to_status_bucket_without_mutating_decisions() {
        let root = test_root("proposal");
        create_task_context_at_root(&root, &sample_request()).unwrap();
        let proposal = TaskProposalRecord {
            proposal_id: "proposal-1".to_string(),
            task_id: "task-context-v0".to_string(),
            created_at: 1,
            source_refs: vec!["source://article-a".to_string()],
            proposed_title: "整理文章方向".to_string(),
            proposed_next_step: "Ask user whether this is for slides or code design.".to_string(),
            missing_questions: vec!["输出是路演材料还是代码设计?".to_string()],
            risk_notes: vec!["Agent interpretation; not a fact.".to_string()],
            agent_rationale_text: "Based on supplied evidence packet.".to_string(),
            status: TaskProposalStatus::Pending,
            user_edit: None,
            decision_at: None,
        };
        let proposal_path = write_task_proposal_at_root(&root, &proposal).unwrap();
        assert!(proposal_path.exists());

        let decisions = fs::read_to_string(
            task_context_root_dir(&root, "task-context-v0")
                .unwrap()
                .join(TASK_DECISIONS_FILE_NAME),
        )
        .unwrap();
        assert!(decisions.contains("No user-confirmed decisions"));
        assert!(!decisions.contains("整理文章方向"));
    }

    #[test]
    fn invalid_task_id_is_rejected() {
        let root = test_root("invalid");
        let mut request = sample_request();
        request.task_id = "../bad".to_string();
        assert!(create_task_context_at_root(&root, &request)
            .unwrap_err()
            .contains("task_id may only contain"));
    }
}
