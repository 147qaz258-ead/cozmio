use chrono::Utc;
use serde::{Deserialize, Serialize};
use sha256::digest;
use std::fs;
use std::path::{Path, PathBuf};

pub const HUMAN_CONTEXT_FILE_NAME: &str = "human_context.md";
pub const HUMAN_CONTEXT_METADATA_FILE_NAME: &str = "human_context.meta.json";
pub const MEMORY_PROTOCOL_DIR_NAME: &str = "memory_protocol";
pub const CHECKPOINTS_DIR_NAME: &str = "checkpoints";
pub const STABLE_GUIDE_SEMANTICS: &str = "long_term_stable_guide";
pub const COMPACTION_ARTIFACTS_DIR_NAME: &str = "compaction";
pub const LATEST_PACKET_FILE_NAME: &str = "latest_packet.json";
pub const LATEST_PROMPT_FILE_NAME: &str = "latest_prompt.md";
pub const LATEST_RUN_FILE_NAME: &str = "latest_run.json";
pub const LATEST_EXECUTION_FILE_NAME: &str = "latest_execution.txt";

/// Cozmio memory protocol is intentionally file-oriented.
///
/// The four layers are:
/// 1. fact logs: append-only observations and execution facts such as action_log.jsonl,
///    trace-events.jsonl, and experience_sources in cozmio.db.
/// 2. synthesis checkpoints: durable snapshots of packets, prompts, proposals, and status files
///    that show how the agent moved from facts toward candidate memory updates.
/// 3. stable guide: the canonical long-term guide file for future runtime recall.
///    Today this is human_context.md plus explicit sidecar provenance metadata.
/// 4. self-iteration state: durable status/checkpoint files for agent maintenance loops so
///    iteration progress does not disappear when the process exits.
///
/// Code should only preserve factual boundaries and protocol state. It must not pre-filter or
/// semantically reinterpret facts for the model.
#[derive(Debug, Clone, Copy, Serialize, Deserialize, PartialEq, Eq)]
#[serde(rename_all = "snake_case")]
pub enum MemoryProtocolPhase {
    Synthesis,
    Compaction,
    SelfIteration,
}

impl MemoryProtocolPhase {
    pub fn as_str(self) -> &'static str {
        match self {
            Self::Synthesis => "synthesis",
            Self::Compaction => "compaction",
            Self::SelfIteration => "self_iteration",
        }
    }
}

#[derive(Debug, Clone, Copy, Serialize, Deserialize, PartialEq, Eq)]
#[serde(rename_all = "snake_case")]
pub enum ProtocolStatusKind {
    Idle,
    Pending,
    Running,
    Updated,
    Succeeded,
    Failed,
}

impl ProtocolStatusKind {
    pub fn as_str(self) -> &'static str {
        match self {
            Self::Idle => "idle",
            Self::Pending => "pending",
            Self::Running => "running",
            Self::Updated => "updated",
            Self::Succeeded => "succeeded",
            Self::Failed => "failed",
        }
    }
}

#[derive(Debug, Clone, Serialize, Deserialize, PartialEq, Eq)]
pub struct ProtocolStatusRecord {
    pub phase: MemoryProtocolPhase,
    pub status: ProtocolStatusKind,
    pub updated_at: i64,
    pub run_id: Option<String>,
    pub checkpoint_id: Option<String>,
    pub detail: Option<String>,
}

#[derive(Debug, Clone, Serialize, Deserialize, PartialEq, Eq)]
pub struct ProtocolCheckpointRecord {
    pub checkpoint_id: String,
    pub phase: MemoryProtocolPhase,
    pub kind: String,
    pub created_at: i64,
    pub payload_path: String,
}

#[derive(Debug, Clone, Serialize, Deserialize, PartialEq, Eq)]
pub struct StableGuideMetadata {
    pub updated_at: i64,
    pub semantics: String,
    pub update_source: String,
    pub source_kind: Option<String>,
    pub source_ref: Option<String>,
    pub source_memory_id: Option<String>,
    pub source_refs: Vec<String>,
    pub promoted_from_memory_id: Option<String>,
    pub producer: Option<String>,
    pub previous_content_sha256: Option<String>,
    pub content_sha256: String,
}

#[derive(Debug, Clone, PartialEq, Eq)]
pub struct StableGuideWriteRequest {
    pub content: String,
    pub update_source: String,
    pub source_kind: Option<String>,
    pub source_ref: Option<String>,
    pub source_memory_id: Option<String>,
    pub source_refs: Vec<String>,
    pub promoted_from_memory_id: Option<String>,
    pub producer: Option<String>,
}

#[derive(Debug, Clone, Serialize, Deserialize, PartialEq, Eq)]
pub struct MemoryProtocolStateSummary {
    pub stable_guide_metadata_path: String,
    pub latest_stable_guide_metadata: Option<StableGuideMetadata>,
    pub synthesis_status: Option<ProtocolStatusRecord>,
    pub compaction_status: Option<ProtocolStatusRecord>,
    pub self_iteration_status: Option<ProtocolStatusRecord>,
    pub latest_packet_path: String,
    pub latest_prompt_path: String,
    pub latest_run_path: String,
    pub latest_execution_path: String,
    pub latest_packet_exists: bool,
    pub latest_prompt_exists: bool,
    pub latest_run_exists: bool,
    pub latest_execution_exists: bool,
}

#[derive(Debug, Clone, Serialize, Deserialize, PartialEq, Eq)]
pub struct CompactionPromptArtifact<'a> {
    pub packet_id: &'a str,
    pub prompt_markdown: &'a str,
    pub packet_json: &'a str,
}

#[derive(Debug, Clone, Serialize, Deserialize, PartialEq, Eq)]
pub struct CompactionRunArtifact<'a> {
    pub run_id: &'a str,
    pub trigger_kind: &'a str,
    pub route: &'a str,
    pub status: &'a str,
    pub packet_id: Option<&'a str>,
    pub model_name: Option<&'a str>,
    pub output_text: Option<&'a str>,
    pub error_text: Option<&'a str>,
}

#[derive(Debug, Clone, PartialEq, Eq)]
struct PendingAtomicWrite {
    target_path: PathBuf,
    contents: Vec<u8>,
}

impl PendingAtomicWrite {
    fn new(target_path: PathBuf, contents: Vec<u8>) -> Self {
        Self {
            target_path,
            contents,
        }
    }
}

#[derive(Debug, Clone, PartialEq, Eq)]
struct PreparedAtomicWrite {
    target_path: PathBuf,
    temp_path: PathBuf,
    backup_path: Option<PathBuf>,
}

#[derive(Debug, Clone, PartialEq, Eq)]
enum AtomicCommitFailpoint {
    None,
    #[cfg(test)]
    AfterCommit(usize),
}

pub fn human_context_path() -> Option<PathBuf> {
    data_root_dir().map(|base| base.join(HUMAN_CONTEXT_FILE_NAME))
}

pub fn stable_guide_metadata_path() -> Option<PathBuf> {
    data_root_dir().map(|base| base.join(HUMAN_CONTEXT_METADATA_FILE_NAME))
}

pub fn latest_compaction_packet_path() -> Option<PathBuf> {
    data_root_dir().map(|base| {
        base.join(MEMORY_PROTOCOL_DIR_NAME)
            .join(COMPACTION_ARTIFACTS_DIR_NAME)
            .join(LATEST_PACKET_FILE_NAME)
    })
}

pub fn latest_compaction_prompt_path() -> Option<PathBuf> {
    data_root_dir().map(|base| {
        base.join(MEMORY_PROTOCOL_DIR_NAME)
            .join(COMPACTION_ARTIFACTS_DIR_NAME)
            .join(LATEST_PROMPT_FILE_NAME)
    })
}

pub fn latest_compaction_run_path() -> Option<PathBuf> {
    data_root_dir().map(|base| {
        base.join(MEMORY_PROTOCOL_DIR_NAME)
            .join(COMPACTION_ARTIFACTS_DIR_NAME)
            .join(LATEST_RUN_FILE_NAME)
    })
}

pub fn latest_compaction_execution_path() -> Option<PathBuf> {
    data_root_dir().map(|base| {
        base.join(MEMORY_PROTOCOL_DIR_NAME)
            .join(COMPACTION_ARTIFACTS_DIR_NAME)
            .join(LATEST_EXECUTION_FILE_NAME)
    })
}

pub fn load_stable_guide_content() -> String {
    human_context_path()
        .and_then(|path| fs::read_to_string(path).ok())
        .unwrap_or_default()
}

pub fn load_stable_guide_metadata() -> Option<StableGuideMetadata> {
    let path = stable_guide_metadata_path()?;
    let content = fs::read_to_string(path).ok()?;
    serde_json::from_str(&content).ok()
}

pub fn load_stable_guide_for_prompt() -> String {
    let Some(path) = human_context_path() else {
        return "[hot_context_unavailable: failed to resolve local data directory]".to_string();
    };
    load_stable_guide_for_prompt_from_path(&path)
}

pub fn write_stable_guide(
    request: &StableGuideWriteRequest,
) -> Result<StableGuideMetadata, String> {
    let Some(content_path) = human_context_path() else {
        return Err("failed to resolve human_context.md path".to_string());
    };
    let Some(metadata_path) = stable_guide_metadata_path() else {
        return Err("failed to resolve human_context metadata path".to_string());
    };
    write_stable_guide_at_paths(&content_path, &metadata_path, request)
}

pub fn load_protocol_status(phase: MemoryProtocolPhase) -> Option<ProtocolStatusRecord> {
    let root = data_root_dir()?;
    let path = status_file_path(&root, phase);
    let content = fs::read_to_string(path).ok()?;
    serde_json::from_str(&content).ok()
}

pub fn load_memory_protocol_state_summary() -> Option<MemoryProtocolStateSummary> {
    let stable_guide_metadata_path = stable_guide_metadata_path()?;
    let latest_packet_path = latest_compaction_packet_path()?;
    let latest_prompt_path = latest_compaction_prompt_path()?;
    let latest_run_path = latest_compaction_run_path()?;
    let latest_execution_path = latest_compaction_execution_path()?;

    Some(MemoryProtocolStateSummary {
        stable_guide_metadata_path: stable_guide_metadata_path.display().to_string(),
        latest_stable_guide_metadata: load_stable_guide_metadata(),
        synthesis_status: load_protocol_status(MemoryProtocolPhase::Synthesis),
        compaction_status: load_protocol_status(MemoryProtocolPhase::Compaction),
        self_iteration_status: load_protocol_status(MemoryProtocolPhase::SelfIteration),
        latest_packet_path: latest_packet_path.display().to_string(),
        latest_prompt_path: latest_prompt_path.display().to_string(),
        latest_run_path: latest_run_path.display().to_string(),
        latest_execution_path: latest_execution_path.display().to_string(),
        latest_packet_exists: latest_packet_path.exists(),
        latest_prompt_exists: latest_prompt_path.exists(),
        latest_run_exists: latest_run_path.exists(),
        latest_execution_exists: latest_execution_path.exists(),
    })
}

pub fn write_protocol_status(record: &ProtocolStatusRecord) -> Result<(), String> {
    let Some(root) = data_root_dir() else {
        return Err("failed to resolve local data directory".to_string());
    };
    write_protocol_status_at_root(&root, record)
}

pub fn write_protocol_checkpoint<T: Serialize>(
    phase: MemoryProtocolPhase,
    kind: &str,
    payload: &T,
) -> Result<ProtocolCheckpointRecord, String> {
    let Some(root) = data_root_dir() else {
        return Err("failed to resolve local data directory".to_string());
    };
    write_protocol_checkpoint_at_root(&root, phase, kind, payload)
}

pub fn record_compaction_prompt(artifact: CompactionPromptArtifact<'_>) -> Result<(), String> {
    let root =
        data_root_dir().ok_or_else(|| "failed to resolve local data directory".to_string())?;
    let artifacts_dir = protocol_root_dir(&root).join(COMPACTION_ARTIFACTS_DIR_NAME);
    let packet_path = artifacts_dir.join(LATEST_PACKET_FILE_NAME);
    let prompt_path = artifacts_dir.join(LATEST_PROMPT_FILE_NAME);
    let checkpoint = write_protocol_checkpoint_at_root(
        &root,
        MemoryProtocolPhase::Compaction,
        "prompt_artifact",
        &serde_json::json!({
            "packet_id": artifact.packet_id,
            "packet_json": artifact.packet_json,
            "prompt_markdown": artifact.prompt_markdown,
        }),
    )?;
    let status = ProtocolStatusRecord {
        phase: MemoryProtocolPhase::Compaction,
        status: ProtocolStatusKind::Pending,
        updated_at: Utc::now().timestamp(),
        run_id: None,
        checkpoint_id: Some(checkpoint.checkpoint_id),
        detail: Some(format!(
            "compaction prompt prepared packet_id={}",
            artifact.packet_id
        )),
    };
    commit_atomic_writes(&[
        PendingAtomicWrite::new(packet_path, artifact.packet_json.as_bytes().to_vec()),
        PendingAtomicWrite::new(prompt_path, artifact.prompt_markdown.as_bytes().to_vec()),
        PendingAtomicWrite::new(
            status_file_path(&root, MemoryProtocolPhase::Compaction),
            serde_json::to_vec_pretty(&status).map_err(|error| error.to_string())?,
        ),
    ])
}

pub fn record_compaction_run(artifact: CompactionRunArtifact<'_>) -> Result<(), String> {
    let root =
        data_root_dir().ok_or_else(|| "failed to resolve local data directory".to_string())?;
    let artifacts_dir = protocol_root_dir(&root).join(COMPACTION_ARTIFACTS_DIR_NAME);
    let run_path = artifacts_dir.join(LATEST_RUN_FILE_NAME);
    let execution_path = artifacts_dir.join(LATEST_EXECUTION_FILE_NAME);
    let run_payload = serde_json::json!({
        "run_id": artifact.run_id,
        "trigger_kind": artifact.trigger_kind,
        "route": artifact.route,
        "status": artifact.status,
        "packet_id": artifact.packet_id,
        "model_name": artifact.model_name,
        "output_text": artifact.output_text,
        "error_text": artifact.error_text,
    });
    let checkpoint = write_protocol_checkpoint_at_root(
        &root,
        MemoryProtocolPhase::Compaction,
        "run_artifact",
        &run_payload,
    )?;
    let protocol_status = match artifact.status {
        "completed" | "succeeded" | "success" => ProtocolStatusKind::Succeeded,
        "failed" | "error" => ProtocolStatusKind::Failed,
        "updated" => ProtocolStatusKind::Updated,
        "pending" => ProtocolStatusKind::Pending,
        _ => ProtocolStatusKind::Running,
    };
    let status = ProtocolStatusRecord {
        phase: MemoryProtocolPhase::Compaction,
        status: protocol_status,
        updated_at: Utc::now().timestamp(),
        run_id: Some(artifact.run_id.to_string()),
        checkpoint_id: Some(checkpoint.checkpoint_id),
        detail: Some(format!(
            "compaction run {} route={} trigger={} packet_id={}",
            artifact.status,
            artifact.route,
            artifact.trigger_kind,
            artifact.packet_id.unwrap_or("-")
        )),
    };
    commit_atomic_writes(&[
        PendingAtomicWrite::new(
            run_path,
            serde_json::to_vec_pretty(&run_payload).map_err(|error| error.to_string())?,
        ),
        PendingAtomicWrite::new(
            execution_path,
            artifact.output_text.unwrap_or_default().as_bytes().to_vec(),
        ),
        PendingAtomicWrite::new(
            status_file_path(&root, MemoryProtocolPhase::Compaction),
            serde_json::to_vec_pretty(&status).map_err(|error| error.to_string())?,
        ),
    ])
}

pub fn write_json_file_atomic<T: Serialize>(path: &Path, value: &T) -> Result<(), String> {
    let contents = serde_json::to_vec_pretty(value).map_err(|error| error.to_string())?;
    commit_atomic_writes(&[PendingAtomicWrite::new(path.to_path_buf(), contents)])
}

fn data_root_dir() -> Option<PathBuf> {
    dirs::data_local_dir().map(|base| base.join("cozmio"))
}

fn protocol_root_dir(base_dir: &Path) -> PathBuf {
    base_dir.join(MEMORY_PROTOCOL_DIR_NAME)
}

fn status_file_path(base_dir: &Path, phase: MemoryProtocolPhase) -> PathBuf {
    protocol_root_dir(base_dir).join(format!("{}_status.json", phase.as_str()))
}

fn checkpoints_dir(base_dir: &Path, phase: MemoryProtocolPhase) -> PathBuf {
    protocol_root_dir(base_dir)
        .join(CHECKPOINTS_DIR_NAME)
        .join(phase.as_str())
}

pub(crate) fn load_stable_guide_for_prompt_from_path(path: &Path) -> String {
    match fs::read_to_string(path) {
        Ok(content) => {
            let trimmed = content.trim();
            if trimmed.is_empty() {
                "[hot_context_unavailable: human_context.md is empty]".to_string()
            } else {
                trimmed.to_string()
            }
        }
        Err(error) if error.kind() == std::io::ErrorKind::NotFound => format!(
            "[hot_context_unavailable: human_context.md not found at {}]",
            path.display()
        ),
        Err(error) => format!(
            "[hot_context_unavailable: failed to read {}: {}]",
            path.display(),
            error
        ),
    }
}

fn write_stable_guide_at_paths(
    content_path: &Path,
    metadata_path: &Path,
    request: &StableGuideWriteRequest,
) -> Result<StableGuideMetadata, String> {
    let normalized_content = request.content.trim().to_string();
    let previous_content = fs::read_to_string(content_path).unwrap_or_default();
    let previous_trimmed = previous_content.trim();
    let previous_content_sha256 = if previous_trimmed.is_empty() {
        None
    } else {
        Some(digest(previous_trimmed))
    };

    let metadata = StableGuideMetadata {
        updated_at: Utc::now().timestamp(),
        semantics: STABLE_GUIDE_SEMANTICS.to_string(),
        update_source: request.update_source.trim().to_string(),
        source_kind: request.source_kind.clone(),
        source_ref: request.source_ref.clone(),
        source_memory_id: request.source_memory_id.clone(),
        source_refs: normalize_source_refs(&request.source_refs),
        promoted_from_memory_id: request.promoted_from_memory_id.clone(),
        producer: request.producer.clone(),
        previous_content_sha256,
        content_sha256: digest(&normalized_content),
    };

    let base_dir = content_path
        .parent()
        .ok_or_else(|| "human_context.md has no parent directory".to_string())?;
    let (checkpoint, checkpoint_payload) = build_protocol_checkpoint_record_and_payload(
        base_dir,
        MemoryProtocolPhase::Synthesis,
        "stable_guide_update",
        &metadata,
    )?;
    let checkpoint_id = checkpoint.checkpoint_id.clone();
    let synthesis_status = ProtocolStatusRecord {
        phase: MemoryProtocolPhase::Synthesis,
        status: ProtocolStatusKind::Updated,
        updated_at: metadata.updated_at,
        run_id: None,
        checkpoint_id: Some(checkpoint_id.clone()),
        detail: Some(format!(
            "stable guide updated source={} semantics={}",
            metadata.update_source, metadata.semantics
        )),
    };
    let self_iteration_status = ProtocolStatusRecord {
        phase: MemoryProtocolPhase::SelfIteration,
        status: ProtocolStatusKind::Updated,
        updated_at: metadata.updated_at,
        run_id: None,
        checkpoint_id: Some(checkpoint_id),
        detail: Some("stable guide checkpoint persisted for future iteration".to_string()),
    };

    let writes = vec![
        PendingAtomicWrite::new(content_path.to_path_buf(), normalized_content.into_bytes()),
        PendingAtomicWrite::new(
            metadata_path.to_path_buf(),
            serde_json::to_vec_pretty(&metadata).map_err(|error| error.to_string())?,
        ),
        PendingAtomicWrite::new(PathBuf::from(&checkpoint.payload_path), checkpoint_payload),
        PendingAtomicWrite::new(
            status_file_path(base_dir, MemoryProtocolPhase::Synthesis),
            serde_json::to_vec_pretty(&synthesis_status).map_err(|error| error.to_string())?,
        ),
        PendingAtomicWrite::new(
            status_file_path(base_dir, MemoryProtocolPhase::SelfIteration),
            serde_json::to_vec_pretty(&self_iteration_status).map_err(|error| error.to_string())?,
        ),
    ];
    commit_atomic_writes(&writes)?;

    Ok(metadata)
}

fn write_protocol_status_at_root(
    base_dir: &Path,
    record: &ProtocolStatusRecord,
) -> Result<(), String> {
    let path = status_file_path(base_dir, record.phase);
    write_json_pretty(&path, record)
}

fn write_protocol_checkpoint_at_root<T: Serialize>(
    base_dir: &Path,
    phase: MemoryProtocolPhase,
    kind: &str,
    payload: &T,
) -> Result<ProtocolCheckpointRecord, String> {
    let (record, payload_json) =
        build_protocol_checkpoint_record_and_payload(base_dir, phase, kind, payload)?;
    fs::create_dir_all(checkpoints_dir(base_dir, phase))
        .map_err(|error| format!("failed to create checkpoint directory: {error}"))?;
    fs::write(&record.payload_path, payload_json)
        .map_err(|error| format!("failed to write checkpoint payload: {error}"))?;
    Ok(record)
}

fn build_protocol_checkpoint_record_and_payload<T: Serialize>(
    base_dir: &Path,
    phase: MemoryProtocolPhase,
    kind: &str,
    payload: &T,
) -> Result<(ProtocolCheckpointRecord, Vec<u8>), String> {
    let created_at = Utc::now().timestamp();
    let kind_trimmed = kind.trim();
    if kind_trimmed.is_empty() {
        return Err("checkpoint kind must be non-empty".to_string());
    }

    let payload_json = serde_json::to_vec_pretty(payload).map_err(|error| error.to_string())?;
    let checkpoint_id = format!(
        "{}_{}",
        phase.as_str(),
        &digest(format!(
            "{}:{}:{}",
            phase.as_str(),
            kind_trimmed,
            String::from_utf8_lossy(&payload_json)
        ))[..16]
    );
    let payload_path =
        checkpoints_dir(base_dir, phase).join(format!("{}_{}.json", created_at, kind_trimmed));

    Ok((
        ProtocolCheckpointRecord {
            checkpoint_id,
            phase,
            kind: kind_trimmed.to_string(),
            created_at,
            payload_path: payload_path.display().to_string(),
        },
        payload_json,
    ))
}

fn write_json_pretty<T: Serialize>(path: &Path, value: &T) -> Result<(), String> {
    write_json_file_atomic(path, value)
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

fn commit_atomic_writes(writes: &[PendingAtomicWrite]) -> Result<(), String> {
    commit_atomic_writes_with_failpoint(writes, AtomicCommitFailpoint::None)
}

fn commit_atomic_writes_with_failpoint(
    writes: &[PendingAtomicWrite],
    failpoint: AtomicCommitFailpoint,
) -> Result<(), String> {
    if writes.is_empty() {
        return Ok(());
    }

    let transaction_id = format!(
        "{}_{}",
        std::process::id(),
        Utc::now().timestamp_nanos_opt().unwrap_or_default()
    );
    let mut prepared = Vec::with_capacity(writes.len());
    for (index, write) in writes.iter().enumerate() {
        let parent = write
            .target_path
            .parent()
            .ok_or_else(|| format!("target path has no parent: {}", write.target_path.display()))?;
        fs::create_dir_all(parent).map_err(|error| {
            format!(
                "failed to create parent directory {}: {error}",
                parent.display()
            )
        })?;
        let temp_path =
            unique_sibling_path(&write.target_path, &format!("tmp_{transaction_id}_{index}"));
        fs::write(&temp_path, &write.contents)
            .map_err(|error| format!("failed to stage {}: {error}", temp_path.display()))?;
        prepared.push(PreparedAtomicWrite {
            target_path: write.target_path.clone(),
            temp_path,
            backup_path: None,
        });
    }

    let result = commit_prepared_writes(&mut prepared, failpoint);
    if result.is_err() {
        cleanup_prepared_writes(&prepared);
    }
    result
}

fn commit_prepared_writes(
    prepared: &mut [PreparedAtomicWrite],
    _failpoint: AtomicCommitFailpoint,
) -> Result<(), String> {
    let mut committed_count = 0usize;
    let total = prepared.len();

    while committed_count < total {
        let index = committed_count;
        let target_path = prepared[index].target_path.clone();
        let temp_path = prepared[index].temp_path.clone();

        let backup_path = unique_sibling_path(
            &target_path,
            &format!(
                "backup_{}_{}",
                index,
                Utc::now().timestamp_nanos_opt().unwrap_or_default()
            ),
        );
        match fs::rename(&target_path, &backup_path) {
            Ok(()) => {
                prepared[index].backup_path = Some(backup_path);
            }
            Err(error) if error.kind() == std::io::ErrorKind::NotFound => {}
            Err(error) => {
                return Err(format!(
                    "failed to stage backup {} -> {}: {error}",
                    target_path.display(),
                    backup_path.display()
                ));
            }
        }

        if let Err(error) = fs::rename(&temp_path, &target_path) {
            rollback_prepared_writes(&prepared[..committed_count]);
            if let Some(backup_path) = &prepared[index].backup_path {
                let _ = fs::rename(backup_path, &target_path);
            }
            return Err(format!(
                "failed to commit {}: {error}",
                target_path.display()
            ));
        }

        committed_count += 1;
        #[cfg(test)]
        if matches!(_failpoint, AtomicCommitFailpoint::AfterCommit(step) if step == committed_count)
        {
            rollback_prepared_writes(&prepared[..committed_count]);
            return Err("simulated atomic commit failure".to_string());
        }
    }

    for write in prepared {
        if let Some(backup_path) = &write.backup_path {
            remove_path_any(backup_path)?;
        }
    }

    Ok(())
}

fn rollback_prepared_writes(committed: &[PreparedAtomicWrite]) {
    for write in committed.iter().rev() {
        if write.target_path.exists() {
            let _ = remove_path_any(&write.target_path);
        }
        if let Some(backup_path) = &write.backup_path {
            let _ = fs::rename(backup_path, &write.target_path);
        }
    }
}

fn cleanup_prepared_writes(prepared: &[PreparedAtomicWrite]) {
    for write in prepared {
        if write.temp_path.exists() {
            let _ = remove_path_any(&write.temp_path);
        }
        if let Some(backup_path) = &write.backup_path {
            if backup_path.exists() {
                let _ = remove_path_any(backup_path);
            }
        }
    }
}

fn unique_sibling_path(path: &Path, suffix: &str) -> PathBuf {
    let file_name = path
        .file_name()
        .and_then(|name| name.to_str())
        .unwrap_or("protocol_file");
    path.with_file_name(format!("{file_name}.{suffix}"))
}

fn remove_path_any(path: &Path) -> Result<(), String> {
    match fs::metadata(path) {
        Ok(metadata) if metadata.is_dir() => fs::remove_dir_all(path)
            .map_err(|error| format!("failed to remove directory {}: {error}", path.display())),
        Ok(_) => fs::remove_file(path)
            .map_err(|error| format!("failed to remove file {}: {error}", path.display())),
        Err(error) if error.kind() == std::io::ErrorKind::NotFound => Ok(()),
        Err(error) => Err(format!("failed to inspect {}: {error}", path.display())),
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    fn test_root(name: &str) -> PathBuf {
        let path = std::env::temp_dir().join(format!(
            "cozmio_memory_protocol_{}_{}_{}",
            name,
            std::process::id(),
            Utc::now().timestamp_nanos_opt().unwrap_or_default()
        ));
        let _ = fs::remove_dir_all(&path);
        fs::create_dir_all(&path).unwrap();
        path
    }

    #[test]
    fn load_stable_guide_for_prompt_reports_missing_file() {
        let root = test_root("missing");
        let value = load_stable_guide_for_prompt_from_path(&root.join(HUMAN_CONTEXT_FILE_NAME));
        assert!(value.starts_with("[hot_context_unavailable: human_context.md not found at "));
    }

    #[test]
    fn write_stable_guide_persists_metadata_and_status() {
        let root = test_root("stable_guide");
        let content_path = root.join(HUMAN_CONTEXT_FILE_NAME);
        let metadata_path = root.join(HUMAN_CONTEXT_METADATA_FILE_NAME);
        let metadata = write_stable_guide_at_paths(
            &content_path,
            &metadata_path,
            &StableGuideWriteRequest {
                content: "Long-term guide text".to_string(),
                update_source: "proposal_memory".to_string(),
                source_kind: Some("hot_context_proposal_promotion".to_string()),
                source_ref: Some("memory:42".to_string()),
                source_memory_id: Some("42".to_string()),
                source_refs: vec!["source-b".to_string(), "source-a".to_string()],
                promoted_from_memory_id: Some("42".to_string()),
                producer: Some("memory_inspector".to_string()),
            },
        )
        .unwrap();

        assert_eq!(metadata.semantics, STABLE_GUIDE_SEMANTICS);
        assert_eq!(metadata.source_memory_id.as_deref(), Some("42"));
        assert_eq!(
            metadata.source_kind.as_deref(),
            Some("hot_context_proposal_promotion")
        );
        assert_eq!(metadata.source_ref.as_deref(), Some("memory:42"));
        assert_eq!(metadata.promoted_from_memory_id.as_deref(), Some("42"));
        assert_eq!(metadata.producer.as_deref(), Some("memory_inspector"));
        assert_eq!(
            metadata.source_refs,
            vec!["source-a".to_string(), "source-b".to_string()]
        );
        assert_eq!(
            fs::read_to_string(&content_path).unwrap(),
            "Long-term guide text"
        );

        let metadata_json = fs::read_to_string(&metadata_path).unwrap();
        assert!(metadata_json.contains("proposal_memory"));
        assert!(metadata_json.contains(STABLE_GUIDE_SEMANTICS));

        let synthesis_status =
            fs::read_to_string(status_file_path(&root, MemoryProtocolPhase::Synthesis)).unwrap();
        assert!(synthesis_status.contains("stable guide updated"));

        let self_iteration_status =
            fs::read_to_string(status_file_path(&root, MemoryProtocolPhase::SelfIteration))
                .unwrap();
        assert!(self_iteration_status.contains("future iteration"));
    }

    #[test]
    fn write_protocol_checkpoint_persists_payload_file() {
        let root = test_root("checkpoint");
        let checkpoint = write_protocol_checkpoint_at_root(
            &root,
            MemoryProtocolPhase::Compaction,
            "packet_preview",
            &serde_json::json!({"packet_id": "packet_1"}),
        )
        .unwrap();

        assert_eq!(checkpoint.phase, MemoryProtocolPhase::Compaction);
        assert!(Path::new(&checkpoint.payload_path).exists());
        let payload = fs::read_to_string(checkpoint.payload_path).unwrap();
        assert!(payload.contains("packet_1"));
    }

    #[test]
    fn atomic_commit_rolls_back_partial_updates() {
        let root = test_root("atomic_rollback");
        let first_path = root.join("first.txt");
        let second_path = root.join("second.txt");
        fs::write(&first_path, "old-first").unwrap();
        fs::write(&second_path, "old-second").unwrap();

        let error = commit_atomic_writes_with_failpoint(
            &[
                PendingAtomicWrite::new(first_path.clone(), b"new-first".to_vec()),
                PendingAtomicWrite::new(second_path.clone(), b"new-second".to_vec()),
            ],
            AtomicCommitFailpoint::AfterCommit(1),
        )
        .unwrap_err();

        assert!(error.contains("simulated atomic commit failure"));
        assert_eq!(fs::read_to_string(&first_path).unwrap(), "old-first");
        assert_eq!(fs::read_to_string(&second_path).unwrap(), "old-second");
    }
}
