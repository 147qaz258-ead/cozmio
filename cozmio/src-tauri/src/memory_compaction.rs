#![allow(dead_code)]

use cozmio_memory::{AgentMemory, AgentMemoryStore};
use serde::{Deserialize, Serialize};
use std::path::{Path, PathBuf};
use std::sync::atomic::{AtomicBool, AtomicI64, Ordering};

const RUNTIME_COMPACTION_COOLDOWN_SECS: i64 = 300;
const RUNTIME_EXPERIENCE_SOURCE_LIMIT: usize = 80;
const RUNTIME_ACTIVE_MEMORY_LIMIT: usize = 40;
static LAST_RUNTIME_COMPACTION_AT: AtomicI64 = AtomicI64::new(0);
static MEMORY_COMPACTION_EXECUTION_IN_PROGRESS: AtomicBool = AtomicBool::new(false);

#[derive(Debug, Clone, Serialize, Deserialize, PartialEq, Eq)]
pub struct CompactionSourceRef {
    pub ref_id: String,
    pub source_kind: CompactionSourceKind,
    pub created_at: i64,
    pub path: Option<String>,
    pub memory_id: Option<String>,
    pub session_id: Option<String>,
    pub trace_id: Option<String>,
    pub line_count: usize,
    pub char_count: usize,
    pub feedback_record_count: usize,
    pub recovery_record_count: usize,
    pub file_change_count: usize,
    pub failure_count: usize,
    pub user_feedback_count: usize,
}

#[derive(Debug, Clone, Serialize, Deserialize, PartialEq, Eq)]
#[serde(rename_all = "snake_case")]
pub enum CompactionSourceKind {
    RunGuide,
    MemoryRecord,
    FeedbackRecord,
    RecoveryRecord,
    ExecutorSession,
    ManualRequest,
    OtherFact,
}

#[derive(Debug, Clone, Serialize, Deserialize, PartialEq, Eq)]
pub struct MemoryCompactionRun {
    pub run_id: String,
    pub trigger_fact_refs: Vec<String>,
    pub input_memory_refs: Vec<String>,
    pub input_session_refs: Vec<String>,
    pub old_run_guide_ref: Option<String>,
    pub output_compact_summary_ref: Option<String>,
    pub output_run_guide_ref: Option<String>,
    pub created_at: i64,
    pub status: MemoryCompactionRunStatus,
}

#[derive(Debug, Clone, Serialize, Deserialize, PartialEq, Eq)]
#[serde(rename_all = "snake_case")]
pub enum MemoryCompactionRunStatus {
    Proposed,
    PacketBuilt,
    ArtifactsGenerated,
    Applied,
    Rejected,
    Failed,
}

#[derive(Debug, Clone, Serialize, Deserialize, PartialEq, Eq)]
pub struct MemoryCompactionArtifact {
    pub artifact_id: String,
    pub artifact_kind: MemoryCompactionArtifactKind,
    pub body: String,
    pub source_refs: Vec<String>,
    pub supersedes_refs: Vec<String>,
    pub token_estimate: usize,
    pub created_at: i64,
}

#[derive(Debug, Clone, Serialize, Deserialize, PartialEq, Eq)]
#[serde(rename_all = "snake_case")]
pub enum MemoryCompactionArtifactKind {
    CompactSummary,
    RunGuide,
    TopicNote,
}

#[derive(Debug, Clone, Serialize, Deserialize, PartialEq, Eq)]
pub struct MemoryCompactionConfig {
    pub max_run_guide_lines: usize,
    pub max_run_guide_chars: usize,
    pub max_packet_chars: usize,
    pub min_new_feedback_records: usize,
    pub min_new_recovery_records: usize,
    pub min_ended_sessions_with_file_changes: usize,
    pub min_ended_sessions_with_failures: usize,
    pub min_ended_sessions_with_user_feedback: usize,
    pub min_manual_requests: usize,
}

impl Default for MemoryCompactionConfig {
    fn default() -> Self {
        Self {
            max_run_guide_lines: 200,
            max_run_guide_chars: 25_000,
            max_packet_chars: 60_000,
            min_new_feedback_records: 5,
            min_new_recovery_records: 3,
            min_ended_sessions_with_file_changes: 1,
            min_ended_sessions_with_failures: 1,
            min_ended_sessions_with_user_feedback: 1,
            min_manual_requests: 1,
        }
    }
}

#[derive(Debug, Clone, Serialize, Deserialize, PartialEq, Eq)]
pub struct CompactionTriggerEvaluation {
    pub should_compact: bool,
    pub trigger_fact_refs: Vec<String>,
    pub reasons: Vec<CompactionTriggerReason>,
}

#[derive(Debug, Clone, Serialize, Deserialize, PartialEq, Eq)]
#[serde(rename_all = "snake_case")]
pub enum CompactionTriggerReason {
    RunGuideLineBudgetExceeded {
        ref_id: String,
        line_count: usize,
        max_lines: usize,
    },
    RunGuideCharBudgetExceeded {
        ref_id: String,
        char_count: usize,
        max_chars: usize,
    },
    FeedbackRecordCountReached {
        count: usize,
        min_count: usize,
        refs: Vec<String>,
    },
    RecoveryRecordCountReached {
        count: usize,
        min_count: usize,
        refs: Vec<String>,
    },
    SessionFileChangeCountReached {
        count: usize,
        min_count: usize,
        refs: Vec<String>,
    },
    SessionFailureCountReached {
        count: usize,
        min_count: usize,
        refs: Vec<String>,
    },
    SessionUserFeedbackCountReached {
        count: usize,
        min_count: usize,
        refs: Vec<String>,
    },
    ManualRequestCountReached {
        count: usize,
        min_count: usize,
        refs: Vec<String>,
    },
}

#[derive(Debug, Clone, Serialize, Deserialize, PartialEq, Eq)]
pub struct MemoryCompactionSource {
    pub source_ref: CompactionSourceRef,
    pub body: String,
}

#[derive(Debug, Clone, Serialize, Deserialize, PartialEq, Eq)]
pub struct MemoryCompactionPacket {
    pub packet_id: String,
    pub created_at: i64,
    pub source_refs: Vec<String>,
    pub entries: Vec<MemoryCompactionPacketEntry>,
    pub total_line_count: usize,
    pub total_char_count: usize,
    pub token_estimate: usize,
}

#[derive(Debug, Clone, Serialize, Deserialize, PartialEq, Eq)]
pub struct MemoryCompactionPacketEntry {
    pub source_ref: CompactionSourceRef,
    pub body: String,
}

#[derive(Debug, Clone, Serialize, Deserialize, PartialEq, Eq)]
pub struct MemoryCompactionRuntimeEvaluation {
    pub evaluation: CompactionTriggerEvaluation,
    pub sources: Vec<MemoryCompactionSource>,
    pub human_context_path: Option<String>,
    pub compact_run_guide_path: String,
}

#[derive(Debug, Clone, Serialize, Deserialize, PartialEq, Eq)]
pub struct MemoryCompactionRuntimePreparation {
    pub evaluation: CompactionTriggerEvaluation,
    pub run: Option<MemoryCompactionRun>,
    pub packet: Option<MemoryCompactionPacket>,
    pub packet_path: Option<String>,
    pub run_path: Option<String>,
    pub prompt_path: Option<String>,
    pub compact_run_guide_path: String,
}

#[derive(Debug, Clone, Serialize, Deserialize, PartialEq, Eq)]
pub struct MemoryCompactionExecutionResult {
    pub status: MemoryCompactionExecutionStatus,
    pub failure_reason: Option<MemoryCompactionExecutionFailureReason>,
    pub prompt_path: String,
    pub packet_path: String,
    pub run_path: String,
    pub run_guide_path: String,
    pub meta_path: String,
    pub compact_summary_path: Option<String>,
    pub run_id: Option<String>,
    pub packet_id: Option<String>,
    pub source_refs: Vec<String>,
    pub model_name: Option<String>,
    pub call_duration_ms: Option<u64>,
    pub executed_at: i64,
}

#[derive(Debug, Clone, Serialize, Deserialize, PartialEq, Eq)]
#[serde(rename_all = "snake_case")]
pub enum MemoryCompactionExecutionStatus {
    Applied,
    Skipped,
    Failed,
}

#[derive(Debug, Clone, Serialize, Deserialize, PartialEq, Eq)]
#[serde(rename_all = "snake_case")]
pub enum MemoryCompactionExecutionFailureReason {
    MissingPrompt,
    MissingPacket,
    MissingRun,
    AlreadyApplied,
    ModelUnavailable,
    EmptyOutput,
    InvalidOutput,
    WriteFailed,
    ExecutionInProgress,
}

#[derive(Debug, Clone, Serialize, Deserialize, PartialEq, Eq)]
pub struct CompactRunGuideMeta {
    pub artifact_id: String,
    pub artifact_kind: MemoryCompactionArtifactKind,
    pub run_id: Option<String>,
    pub packet_id: Option<String>,
    pub source_refs: Vec<String>,
    pub supersedes_refs: Vec<String>,
    pub prompt_path: String,
    pub packet_path: String,
    pub run_path: String,
    pub run_guide_path: String,
    pub compact_summary_path: Option<String>,
    pub model_name: String,
    pub call_duration_ms: u64,
    pub created_at: i64,
    pub token_estimate: usize,
}

#[derive(Debug, Deserialize)]
struct RunGuideModelOutput {
    compact_summary: Option<String>,
    run_guide: Option<String>,
    source_refs: Option<Vec<String>>,
}

pub fn compact_run_guide_path() -> PathBuf {
    compaction_dir().join("run_guide.md")
}

pub fn compact_run_guide_meta_path() -> PathBuf {
    compaction_dir().join("run_guide.meta.json")
}

pub fn read_existing_compact_run_guide() -> Option<String> {
    let content = std::fs::read_to_string(compact_run_guide_path()).ok()?;
    let trimmed = content.trim();
    if trimmed.is_empty() {
        None
    } else {
        Some(trimmed.to_string())
    }
}

pub fn evaluate_runtime_compaction(
    config: &MemoryCompactionConfig,
) -> Result<MemoryCompactionRuntimeEvaluation, String> {
    let sources = collect_runtime_compaction_sources()?;
    let evaluation = evaluate_compaction_triggers(&sources, config);
    Ok(MemoryCompactionRuntimeEvaluation {
        evaluation,
        sources,
        human_context_path: crate::memory_consolidation::hot_context_path()
            .map(|path| path.display().to_string()),
        compact_run_guide_path: compact_run_guide_path().display().to_string(),
    })
}

pub fn prepare_runtime_compaction_if_needed(
    config: &MemoryCompactionConfig,
    created_at: i64,
) -> Result<MemoryCompactionRuntimePreparation, String> {
    let runtime = evaluate_runtime_compaction(config)?;
    if !runtime.evaluation.should_compact {
        return Ok(MemoryCompactionRuntimePreparation {
            evaluation: runtime.evaluation,
            run: None,
            packet: None,
            packet_path: None,
            run_path: None,
            prompt_path: None,
            compact_run_guide_path: runtime.compact_run_guide_path,
        });
    }

    let packet = build_compaction_packet(&runtime.sources, config, created_at);
    let old_run_guide_ref = packet
        .entries
        .iter()
        .find(|entry| entry.source_ref.ref_id == "run_guide:compact_current")
        .map(|entry| entry.source_ref.ref_id.clone());
    let run = new_compaction_run(&runtime.evaluation, &packet, old_run_guide_ref, created_at);
    let prompt = build_run_guide_prompt(&packet);
    let dir = compaction_dir();
    std::fs::create_dir_all(&dir).map_err(|error| error.to_string())?;

    let packet_path = dir.join("latest_packet.json");
    let run_path = dir.join("latest_run.json");
    let prompt_path = dir.join("latest_run_guide_prompt.md");
    write_json(&packet_path, &packet)?;
    write_json(&run_path, &run)?;
    std::fs::write(&prompt_path, prompt).map_err(|error| error.to_string())?;

    Ok(MemoryCompactionRuntimePreparation {
        evaluation: runtime.evaluation,
        run: Some(run),
        packet: Some(packet),
        packet_path: Some(packet_path.display().to_string()),
        run_path: Some(run_path.display().to_string()),
        prompt_path: Some(prompt_path.display().to_string()),
        compact_run_guide_path: runtime.compact_run_guide_path,
    })
}

pub fn execute_pending_memory_compaction() -> Result<MemoryCompactionExecutionResult, String> {
    let config = crate::config::Config::load()?;
    execute_pending_memory_compaction_with_config(config)
}

pub fn execute_pending_memory_compaction_with_config(
    config: crate::config::Config,
) -> Result<MemoryCompactionExecutionResult, String> {
    if MEMORY_COMPACTION_EXECUTION_IN_PROGRESS
        .compare_exchange(false, true, Ordering::Relaxed, Ordering::Relaxed)
        .is_err()
    {
        let result = failed_execution_result(
            MemoryCompactionExecutionFailureReason::ExecutionInProgress,
            chrono::Utc::now().timestamp(),
            None,
            None,
            Vec::new(),
        );
        write_latest_execution_result(&result).ok();
        return Ok(result);
    }

    let result = execute_pending_memory_compaction_inner(config);
    MEMORY_COMPACTION_EXECUTION_IN_PROGRESS.store(false, Ordering::Relaxed);
    result
}

fn execute_pending_memory_compaction_inner(
    config: crate::config::Config,
) -> Result<MemoryCompactionExecutionResult, String> {
    let executed_at = chrono::Utc::now().timestamp();
    let prompt_path = latest_run_guide_prompt_path();
    let packet_path = latest_packet_path();
    let run_path = latest_run_path();

    if !prompt_path.exists() {
        let result = failed_execution_result(
            MemoryCompactionExecutionFailureReason::MissingPrompt,
            executed_at,
            None,
            None,
            Vec::new(),
        );
        write_latest_execution_result(&result).ok();
        return Ok(result);
    }
    if !packet_path.exists() {
        let result = failed_execution_result(
            MemoryCompactionExecutionFailureReason::MissingPacket,
            executed_at,
            None,
            None,
            Vec::new(),
        );
        write_latest_execution_result(&result).ok();
        return Ok(result);
    }
    if !run_path.exists() {
        let result = failed_execution_result(
            MemoryCompactionExecutionFailureReason::MissingRun,
            executed_at,
            None,
            None,
            Vec::new(),
        );
        write_latest_execution_result(&result).ok();
        return Ok(result);
    }

    let prompt = std::fs::read_to_string(&prompt_path).map_err(|error| error.to_string())?;
    if prompt.trim().is_empty() {
        let result = failed_execution_result(
            MemoryCompactionExecutionFailureReason::MissingPrompt,
            executed_at,
            None,
            None,
            Vec::new(),
        );
        write_latest_execution_result(&result).ok();
        return Ok(result);
    }

    let packet: MemoryCompactionPacket = read_json(&packet_path).map_err(|_| {
        let result = failed_execution_result(
            MemoryCompactionExecutionFailureReason::MissingPacket,
            executed_at,
            None,
            None,
            Vec::new(),
        );
        write_latest_execution_result(&result).ok();
        "missing_packet".to_string()
    })?;
    let mut run: MemoryCompactionRun = read_json(&run_path).map_err(|_| {
        let result = failed_execution_result(
            MemoryCompactionExecutionFailureReason::MissingRun,
            executed_at,
            None,
            Some(packet.packet_id.clone()),
            packet.source_refs.clone(),
        );
        write_latest_execution_result(&result).ok();
        "missing_run".to_string()
    })?;

    if run.status == MemoryCompactionRunStatus::Applied && compact_run_guide_path().exists() {
        let result = failed_execution_result(
            MemoryCompactionExecutionFailureReason::AlreadyApplied,
            executed_at,
            Some(run.run_id),
            Some(packet.packet_id),
            packet.source_refs,
        );
        write_latest_execution_result(&result).ok();
        return Ok(MemoryCompactionExecutionResult {
            status: MemoryCompactionExecutionStatus::Skipped,
            ..result
        });
    }

    let model_client = crate::model_client::ModelClient::new(config);
    let (response_text, model_name, call_duration_ms) =
        match model_client.call_consolidation_model_from(&prompt, "memory_compaction") {
            Ok(result) => result,
            Err(error) => {
                log::warn!("Memory compaction model call failed: {}", error);
                let result = failed_execution_result(
                    MemoryCompactionExecutionFailureReason::ModelUnavailable,
                    executed_at,
                    Some(run.run_id),
                    Some(packet.packet_id),
                    packet.source_refs,
                );
                write_latest_execution_result(&result).ok();
                return Ok(result);
            }
        };

    if response_text.trim().is_empty() {
        let result = failed_execution_result(
            MemoryCompactionExecutionFailureReason::EmptyOutput,
            executed_at,
            Some(run.run_id),
            Some(packet.packet_id),
            packet.source_refs,
        );
        write_latest_execution_result(&result).ok();
        return Ok(result);
    }

    let parsed_output = parse_run_guide_model_output(&response_text).map_err(|error| {
        log::warn!(
            "Memory compaction model output could not be applied: {}",
            error
        );
        let result = failed_execution_result(
            MemoryCompactionExecutionFailureReason::InvalidOutput,
            executed_at,
            Some(run.run_id.clone()),
            Some(packet.packet_id.clone()),
            packet.source_refs.clone(),
        );
        write_latest_execution_result(&result).ok();
        error
    })?;
    let Some(run_guide_body) = parsed_output
        .run_guide
        .as_deref()
        .map(str::trim)
        .filter(|value| !value.is_empty())
    else {
        let result = failed_execution_result(
            MemoryCompactionExecutionFailureReason::EmptyOutput,
            executed_at,
            Some(run.run_id),
            Some(packet.packet_id),
            packet.source_refs,
        );
        write_latest_execution_result(&result).ok();
        return Ok(result);
    };

    let source_refs = parsed_output
        .source_refs
        .filter(|refs| !refs.is_empty())
        .unwrap_or_else(|| packet.source_refs.clone());
    let supersedes_refs = run.old_run_guide_ref.iter().cloned().collect::<Vec<_>>();
    let run_guide_artifact = build_artifact(
        MemoryCompactionArtifactKind::RunGuide,
        run_guide_body.to_string(),
        source_refs.clone(),
        supersedes_refs.clone(),
        executed_at,
    );
    let compact_summary_artifact = parsed_output
        .compact_summary
        .as_deref()
        .map(str::trim)
        .filter(|body| !body.is_empty())
        .map(|body| {
            build_artifact(
                MemoryCompactionArtifactKind::CompactSummary,
                body.to_string(),
                source_refs.clone(),
                Vec::new(),
                executed_at,
            )
        });

    run.status = MemoryCompactionRunStatus::Applied;
    run.output_run_guide_ref = Some(run_guide_artifact.artifact_id.clone());
    run.output_compact_summary_ref = compact_summary_artifact
        .as_ref()
        .map(|artifact| artifact.artifact_id.clone());

    let compact_summary_path = compact_summary_artifact
        .as_ref()
        .map(|artifact| compaction_dir().join(format!("{}.md", artifact.artifact_id)));
    let meta = CompactRunGuideMeta {
        artifact_id: run_guide_artifact.artifact_id.clone(),
        artifact_kind: MemoryCompactionArtifactKind::RunGuide,
        run_id: Some(run.run_id.clone()),
        packet_id: Some(packet.packet_id.clone()),
        source_refs: source_refs.clone(),
        supersedes_refs,
        prompt_path: prompt_path.display().to_string(),
        packet_path: packet_path.display().to_string(),
        run_path: run_path.display().to_string(),
        run_guide_path: compact_run_guide_path().display().to_string(),
        compact_summary_path: compact_summary_path
            .as_ref()
            .map(|path| path.display().to_string()),
        model_name: model_name.clone(),
        call_duration_ms,
        created_at: executed_at,
        token_estimate: run_guide_artifact.token_estimate,
    };

    let write_result = (|| -> Result<(), String> {
        std::fs::create_dir_all(compaction_dir()).map_err(|error| error.to_string())?;
        std::fs::write(
            compact_run_guide_path(),
            format_run_guide_file(&run_guide_artifact, &meta),
        )
        .map_err(|error| error.to_string())?;
        write_json(&compact_run_guide_meta_path(), &meta)?;
        if let (Some(artifact), Some(path)) = (&compact_summary_artifact, &compact_summary_path) {
            std::fs::write(path, format_compact_summary_file(artifact, &meta))
                .map_err(|error| error.to_string())?;
        }
        write_json(&run_path, &run)
    })();

    if let Err(error) = write_result {
        log::warn!("Memory compaction writeback failed: {}", error);
        let result = failed_execution_result(
            MemoryCompactionExecutionFailureReason::WriteFailed,
            executed_at,
            Some(run.run_id),
            Some(packet.packet_id),
            source_refs,
        );
        write_latest_execution_result(&result).ok();
        return Ok(result);
    }

    let result = MemoryCompactionExecutionResult {
        status: MemoryCompactionExecutionStatus::Applied,
        failure_reason: None,
        prompt_path: prompt_path.display().to_string(),
        packet_path: packet_path.display().to_string(),
        run_path: run_path.display().to_string(),
        run_guide_path: compact_run_guide_path().display().to_string(),
        meta_path: compact_run_guide_meta_path().display().to_string(),
        compact_summary_path: compact_summary_path.map(|path| path.display().to_string()),
        run_id: Some(run.run_id),
        packet_id: Some(packet.packet_id),
        source_refs,
        model_name: Some(model_name),
        call_duration_ms: Some(call_duration_ms),
        executed_at,
    };
    write_latest_execution_result(&result).ok();
    Ok(result)
}

pub fn schedule_runtime_compaction_if_due() {
    let now = chrono::Utc::now().timestamp();
    let previous = LAST_RUNTIME_COMPACTION_AT.load(Ordering::Relaxed);
    if now - previous < RUNTIME_COMPACTION_COOLDOWN_SECS {
        return;
    }
    if LAST_RUNTIME_COMPACTION_AT
        .compare_exchange(previous, now, Ordering::Relaxed, Ordering::Relaxed)
        .is_err()
    {
        return;
    }

    std::thread::spawn(move || {
        let config = match crate::config::Config::load() {
            Ok(config) => config,
            Err(error) => {
                log::warn!(
                    "Memory compaction skipped: failed to load config: {}",
                    error
                );
                return;
            }
        };
        match execute_pending_memory_compaction_with_config(config.clone()) {
            Ok(result) if result.status == MemoryCompactionExecutionStatus::Applied => {
                log::info!(
                    "Pending memory compaction applied: run_guide_path={}",
                    result.run_guide_path
                );
                return;
            }
            Ok(_) => {}
            Err(error) => log::warn!("Pending memory compaction execution failed: {}", error),
        }

        match prepare_runtime_compaction_if_needed(&MemoryCompactionConfig::default(), now) {
            Ok(preparation) if preparation.evaluation.should_compact => {
                log::info!(
                    "Memory compaction packet prepared: prompt_path={:?} packet_path={:?}",
                    preparation.prompt_path,
                    preparation.packet_path
                );
                match execute_pending_memory_compaction_with_config(config) {
                    Ok(result) if result.status == MemoryCompactionExecutionStatus::Applied => {
                        log::info!(
                            "Memory compaction run guide applied: run_guide_path={}",
                            result.run_guide_path
                        );
                    }
                    Ok(result) => {
                        log::warn!(
                            "Memory compaction execution did not apply: status={:?} reason={:?}",
                            result.status,
                            result.failure_reason
                        );
                    }
                    Err(error) => {
                        log::warn!("Memory compaction execution failed: {}", error);
                    }
                }
            }
            Ok(_) => {}
            Err(error) => {
                log::warn!("Memory compaction evaluation failed: {}", error);
            }
        }
    });
}

pub fn evaluate_compaction_triggers(
    sources: &[MemoryCompactionSource],
    config: &MemoryCompactionConfig,
) -> CompactionTriggerEvaluation {
    let mut reasons = Vec::new();
    let mut trigger_fact_refs = Vec::new();

    for source in sources {
        if source.source_ref.source_kind == CompactionSourceKind::RunGuide {
            if source.source_ref.line_count > config.max_run_guide_lines {
                push_trigger_ref(&mut trigger_fact_refs, &source.source_ref.ref_id);
                reasons.push(CompactionTriggerReason::RunGuideLineBudgetExceeded {
                    ref_id: source.source_ref.ref_id.clone(),
                    line_count: source.source_ref.line_count,
                    max_lines: config.max_run_guide_lines,
                });
            }
            if source.source_ref.char_count > config.max_run_guide_chars {
                push_trigger_ref(&mut trigger_fact_refs, &source.source_ref.ref_id);
                reasons.push(CompactionTriggerReason::RunGuideCharBudgetExceeded {
                    ref_id: source.source_ref.ref_id.clone(),
                    char_count: source.source_ref.char_count,
                    max_chars: config.max_run_guide_chars,
                });
            }
        }
    }

    push_count_trigger(
        sources,
        config.min_new_feedback_records,
        |source| source.source_ref.feedback_record_count,
        |count, min_count, refs| CompactionTriggerReason::FeedbackRecordCountReached {
            count,
            min_count,
            refs,
        },
        &mut trigger_fact_refs,
        &mut reasons,
    );
    push_count_trigger(
        sources,
        config.min_new_recovery_records,
        |source| source.source_ref.recovery_record_count,
        |count, min_count, refs| CompactionTriggerReason::RecoveryRecordCountReached {
            count,
            min_count,
            refs,
        },
        &mut trigger_fact_refs,
        &mut reasons,
    );
    push_count_trigger(
        sources,
        config.min_ended_sessions_with_file_changes,
        |source| usize::from(source.source_ref.file_change_count > 0),
        |count, min_count, refs| CompactionTriggerReason::SessionFileChangeCountReached {
            count,
            min_count,
            refs,
        },
        &mut trigger_fact_refs,
        &mut reasons,
    );
    push_count_trigger(
        sources,
        config.min_ended_sessions_with_failures,
        |source| usize::from(source.source_ref.failure_count > 0),
        |count, min_count, refs| CompactionTriggerReason::SessionFailureCountReached {
            count,
            min_count,
            refs,
        },
        &mut trigger_fact_refs,
        &mut reasons,
    );
    push_count_trigger(
        sources,
        config.min_ended_sessions_with_user_feedback,
        |source| usize::from(source.source_ref.user_feedback_count > 0),
        |count, min_count, refs| CompactionTriggerReason::SessionUserFeedbackCountReached {
            count,
            min_count,
            refs,
        },
        &mut trigger_fact_refs,
        &mut reasons,
    );
    push_count_trigger(
        sources,
        config.min_manual_requests,
        |source| usize::from(source.source_ref.source_kind == CompactionSourceKind::ManualRequest),
        |count, min_count, refs| CompactionTriggerReason::ManualRequestCountReached {
            count,
            min_count,
            refs,
        },
        &mut trigger_fact_refs,
        &mut reasons,
    );

    CompactionTriggerEvaluation {
        should_compact: !reasons.is_empty(),
        trigger_fact_refs,
        reasons,
    }
}

pub fn build_compaction_packet(
    sources: &[MemoryCompactionSource],
    config: &MemoryCompactionConfig,
    created_at: i64,
) -> MemoryCompactionPacket {
    let mut total_line_count = 0;
    let mut total_char_count = 0;
    let mut entries = Vec::new();

    for source in sources {
        if total_char_count >= config.max_packet_chars {
            break;
        }

        let remaining_chars = config.max_packet_chars - total_char_count;
        let body = take_char_prefix(&source.body, remaining_chars);
        let entry_char_count = body.chars().count();
        let entry_line_count = body.lines().count();

        total_char_count += entry_char_count;
        total_line_count += entry_line_count;
        entries.push(MemoryCompactionPacketEntry {
            source_ref: source.source_ref.clone(),
            body,
        });
    }

    let source_refs = entries
        .iter()
        .map(|entry| entry.source_ref.ref_id.clone())
        .collect::<Vec<_>>();

    MemoryCompactionPacket {
        packet_id: format!("memory_compaction_packet_{}", created_at),
        created_at,
        source_refs,
        entries,
        total_line_count,
        total_char_count,
        token_estimate: estimate_tokens_from_chars(total_char_count),
    }
}

pub fn build_run_guide_prompt(packet: &MemoryCompactionPacket) -> String {
    let source_refs_json =
        serde_json::to_string_pretty(&packet.source_refs).unwrap_or_else(|_| "[]".to_string());
    let entries = packet
        .entries
        .iter()
        .map(|entry| {
            format!(
                "SOURCE_REF: {}\nSOURCE_KIND: {:?}\nBODY:\n{}\n",
                entry.source_ref.ref_id, entry.source_ref.source_kind, entry.body
            )
        })
        .collect::<Vec<_>>()
        .join("\n---\n");

    format!(
        r#"You are Cozmio's stable-guide compaction agent.

This role is the official compression engine for long-term memory. You are not the observer/runtime agent, not the consolidation agent, and not the daily dream agent.

Your job is to rewrite long-term guidance from evidence, not to preserve every old sentence.

COMPACTION PROTOCOL:
- Read the packet as raw evidence for long-horizon memory maintenance.
- Produce two artifacts:
  1. compact_summary = what changed and why this compaction happened.
  2. run_guide = a rewritten stable guide that future Cozmio can directly read.
- The run_guide should be replacement-oriented: coherent, compact, and ready to supersede older wording.
- Keep durable constraints, repeated preferences, and reusable workflow guidance.
- Drop one-off trace noise, temporary chatter, and low-confidence speculation.
- Preserve provenance by citing source_refs where claims matter.
- Do not invent user intent beyond the evidence.
- Do not output backend lifecycle text, schemas, or implementation instructions.

EVIDENCE PRIORITY:
- Prefer explicit outcome-bearing evidence: user feedback, popup confirm/cancel/dismiss, executor completed/failed, memory rejection, proposal applied, or repeated stable memory records.
- Treat foreground observations, app switches, and raw model-output snippets as weak context only; they must not by themselves create durable rules or preferences.
- If the packet is dominated by weak context and lacks outcome-bearing evidence, keep the run_guide close to the prior stable guide and say so in compact_summary.
- Do not rewrite the stable guide around guesses about what the user was probably doing.

Return JSON with exactly these keys:
- compact_summary: string
- run_guide: string
- source_refs: array of strings

Required source_refs:
{source_refs_json}

Packet facts:
- packet_id: {packet_id}
- created_at: {created_at}
- total_line_count: {total_line_count}
- total_char_count: {total_char_count}
- token_estimate: {token_estimate}

Source entries:
{entries}
"#,
        packet_id = packet.packet_id,
        created_at = packet.created_at,
        total_line_count = packet.total_line_count,
        total_char_count = packet.total_char_count,
        token_estimate = packet.token_estimate,
    )
}

pub fn new_compaction_run(
    trigger_evaluation: &CompactionTriggerEvaluation,
    packet: &MemoryCompactionPacket,
    old_run_guide_ref: Option<String>,
    created_at: i64,
) -> MemoryCompactionRun {
    let input_memory_refs = packet
        .entries
        .iter()
        .filter(|entry| {
            matches!(
                entry.source_ref.source_kind,
                CompactionSourceKind::MemoryRecord
                    | CompactionSourceKind::FeedbackRecord
                    | CompactionSourceKind::RecoveryRecord
            )
        })
        .map(|entry| entry.source_ref.ref_id.clone())
        .collect();
    let input_session_refs = packet
        .entries
        .iter()
        .filter(|entry| entry.source_ref.source_kind == CompactionSourceKind::ExecutorSession)
        .map(|entry| entry.source_ref.ref_id.clone())
        .collect();

    MemoryCompactionRun {
        run_id: format!("memory_compaction_run_{}", created_at),
        trigger_fact_refs: trigger_evaluation.trigger_fact_refs.clone(),
        input_memory_refs,
        input_session_refs,
        old_run_guide_ref,
        output_compact_summary_ref: None,
        output_run_guide_ref: None,
        created_at,
        status: MemoryCompactionRunStatus::PacketBuilt,
    }
}

pub fn build_artifact(
    artifact_kind: MemoryCompactionArtifactKind,
    body: String,
    source_refs: Vec<String>,
    supersedes_refs: Vec<String>,
    created_at: i64,
) -> MemoryCompactionArtifact {
    let token_estimate = estimate_tokens_from_chars(body.chars().count());
    MemoryCompactionArtifact {
        artifact_id: format!("memory_compaction_{:?}_{}", artifact_kind, created_at).to_lowercase(),
        artifact_kind,
        body,
        source_refs,
        supersedes_refs,
        token_estimate,
        created_at,
    }
}

fn push_count_trigger<F, G>(
    sources: &[MemoryCompactionSource],
    min_count: usize,
    value: F,
    reason: G,
    trigger_fact_refs: &mut Vec<String>,
    reasons: &mut Vec<CompactionTriggerReason>,
) where
    F: Fn(&MemoryCompactionSource) -> usize,
    G: Fn(usize, usize, Vec<String>) -> CompactionTriggerReason,
{
    if min_count == 0 {
        return;
    }

    let mut count = 0;
    let mut refs = Vec::new();
    for source in sources {
        let source_count = value(source);
        if source_count > 0 {
            count += source_count;
            refs.push(source.source_ref.ref_id.clone());
        }
    }

    if count >= min_count {
        for ref_id in &refs {
            push_trigger_ref(trigger_fact_refs, ref_id);
        }
        reasons.push(reason(count, min_count, refs));
    }
}

fn push_trigger_ref(trigger_fact_refs: &mut Vec<String>, ref_id: &str) {
    if !trigger_fact_refs.iter().any(|existing| existing == ref_id) {
        trigger_fact_refs.push(ref_id.to_string());
    }
}

fn estimate_tokens_from_chars(char_count: usize) -> usize {
    char_count.div_ceil(4)
}

fn take_char_prefix(value: &str, max_chars: usize) -> String {
    value.chars().take(max_chars).collect()
}

fn collect_runtime_compaction_sources() -> Result<Vec<MemoryCompactionSource>, String> {
    let mut sources = Vec::new();

    // Unified guide source: prefer compact_run_guide (compressed + current),
    // fall back to human_context.md (stable free-form guide).
    // This avoids consuming overlapping content from both files.
    let compact_path = compact_run_guide_path();
    let guide_source = source_from_existing_path(
        "run_guide:stable_guide",
        CompactionSourceKind::RunGuide,
        &compact_path,
    )
    .or_else(|| {
        crate::memory_consolidation::hot_context_path().and_then(|path| {
            source_from_existing_path(
                "run_guide:stable_guide",
                CompactionSourceKind::RunGuide,
                &path,
            )
        })
    });
    if let Some(source) = guide_source {
        sources.push(source);
    }

    let db = crate::memory_consolidation::open_memory_db()?;
    let store = AgentMemoryStore::new(&db);
    for source in store
        .recent_experience_sources(RUNTIME_EXPERIENCE_SOURCE_LIMIT)
        .map_err(|error| error.to_string())?
    {
        sources.push(source_from_experience(source));
    }
    for memory in store
        .list_active()
        .map_err(|error| error.to_string())?
        .into_iter()
        .filter(|memory| crate::memory_consolidation::is_compaction_source_memory_layer(&memory.layer))
        .rev()
        .take(RUNTIME_ACTIVE_MEMORY_LIMIT)
    {
        sources.push(source_from_memory(memory));
    }

    Ok(sources)
}

fn source_from_existing_path(
    ref_id: &str,
    source_kind: CompactionSourceKind,
    path: &Path,
) -> Option<MemoryCompactionSource> {
    let body = std::fs::read_to_string(path).ok()?;
    let trimmed = body.trim();
    if trimmed.is_empty() {
        return None;
    }
    Some(MemoryCompactionSource {
        source_ref: CompactionSourceRef {
            ref_id: ref_id.to_string(),
            source_kind,
            created_at: file_modified_unix(path),
            path: Some(path.display().to_string()),
            memory_id: None,
            session_id: None,
            trace_id: None,
            line_count: trimmed.lines().count(),
            char_count: trimmed.chars().count(),
            feedback_record_count: 0,
            recovery_record_count: 0,
            file_change_count: 0,
            failure_count: 0,
            user_feedback_count: 0,
        },
        body: trimmed.to_string(),
    })
}

fn source_from_experience(source: cozmio_memory::ExperienceSource) -> MemoryCompactionSource {
    let event_kind = source.event_kind.to_lowercase();
    let source_ref_lower = source.source_ref.to_lowercase();
    let factual_lower = source.factual_text.to_lowercase();
    let artifact_lower = source.artifact_refs_json.to_lowercase();
    let source_kind = if contains_any(&event_kind, &["feedback", "confirmed"])
        || contains_any(&source_ref_lower, &["feedback"])
    {
        CompactionSourceKind::FeedbackRecord
    } else if contains_any(
        &event_kind,
        &["recovery", "failure", "failed", "error", "timeout"],
    ) || contains_any(
        &source_ref_lower,
        &["recovery", "failure", "failed", "error", "timeout"],
    ) {
        CompactionSourceKind::RecoveryRecord
    } else if source.session_id.is_some()
        || contains_any(
            &event_kind,
            &[
                "session",
                "executor",
                "file_changed",
                "artifact_created",
                "verification_result",
            ],
        )
    {
        CompactionSourceKind::ExecutorSession
    } else {
        CompactionSourceKind::OtherFact
    };
    let body = format!(
        "source_ref={} timestamp={} trace_id={} session_id={} event_kind={} window_title={} process_name={} factual_text={} raw_ref={} artifact_refs={}",
        source.source_ref,
        source.timestamp.clone().unwrap_or_default(),
        source.trace_id.clone().unwrap_or_default(),
        source.session_id.clone().unwrap_or_default(),
        source.event_kind,
        source.window_title.clone().unwrap_or_default(),
        source.process_name.clone().unwrap_or_default(),
        source.factual_text,
        source.raw_ref.clone().unwrap_or_default(),
        source.artifact_refs_json
    );
    let feedback_record_count = usize::from(source_kind == CompactionSourceKind::FeedbackRecord);
    let recovery_record_count = usize::from(source_kind == CompactionSourceKind::RecoveryRecord);
    let file_change_count = usize::from(
        contains_any(
            &event_kind,
            &["file_changed", "file_change", "artifact_created"],
        ) || contains_any(&artifact_lower, &["file", "artifact"]),
    );
    let failure_count = usize::from(
        contains_any(
            &event_kind,
            &["failure", "failed", "error", "timeout", "denied"],
        ) || contains_any(
            &factual_lower,
            &["failure", "failed", "error", "timeout", "denied"],
        ),
    );
    let user_feedback_count = usize::from(
        contains_any(&event_kind, &["feedback"]) || contains_any(&factual_lower, &["feedback"]),
    );
    let line_count = body.lines().count();
    let char_count = body.chars().count();

    MemoryCompactionSource {
        source_ref: CompactionSourceRef {
            ref_id: source.source_ref,
            source_kind,
            created_at: parse_timestamp_or_zero(source.timestamp.as_deref()),
            path: None,
            memory_id: None,
            session_id: source.session_id,
            trace_id: source.trace_id,
            line_count,
            char_count,
            feedback_record_count,
            recovery_record_count,
            file_change_count,
            failure_count,
            user_feedback_count,
        },
        body,
    }
}

fn source_from_memory(memory: AgentMemory) -> MemoryCompactionSource {
    let memory_id = memory.id.unwrap_or_default();
    let ref_id = format!("memory:{memory_id}");
    let source_refs_lower = memory.source_refs_json.to_lowercase();
    let producer_lower = memory.producer.to_lowercase();
    let body = format!(
        "memory_id={} layer={} lifecycle={} created_at={} updated_at={} source_refs={} producer={} body={}",
        memory_id,
        memory.layer,
        memory.lifecycle,
        memory.created_at.clone().unwrap_or_default(),
        memory.updated_at.clone().unwrap_or_default(),
        memory.source_refs_json,
        memory.producer,
        memory.body
    );
    let line_count = body.lines().count();
    let char_count = body.chars().count();
    let feedback_record_count = usize::from(
        contains_any(&source_refs_lower, &["feedback"])
            || contains_any(&producer_lower, &["feedback"]),
    );

    MemoryCompactionSource {
        source_ref: CompactionSourceRef {
            ref_id,
            source_kind: CompactionSourceKind::MemoryRecord,
            created_at: parse_timestamp_or_zero(memory.created_at.as_deref()),
            path: None,
            memory_id: Some(memory_id.to_string()),
            session_id: None,
            trace_id: None,
            line_count,
            char_count,
            feedback_record_count,
            recovery_record_count: usize::from(contains_any(&source_refs_lower, &["recovery"])),
            file_change_count: 0,
            failure_count: usize::from(contains_any(
                &source_refs_lower,
                &["failure", "failed", "error", "timeout"],
            )),
            user_feedback_count: feedback_record_count,
        },
        body,
    }
}

fn parse_run_guide_model_output(response_text: &str) -> Result<RunGuideModelOutput, String> {
    serde_json::from_str::<RunGuideModelOutput>(response_text).or_else(|first_error| {
        let Some(json_body) = extract_json_object(response_text) else {
            return Err(format!("invalid_output: {first_error}"));
        };
        serde_json::from_str::<RunGuideModelOutput>(json_body)
            .map_err(|second_error| format!("invalid_output: {second_error}"))
    })
}

fn extract_json_object(value: &str) -> Option<&str> {
    let start = value.find('{')?;
    let end = value.rfind('}')?;
    if end <= start {
        return None;
    }
    Some(&value[start..=end])
}

fn format_run_guide_file(
    artifact: &MemoryCompactionArtifact,
    meta: &CompactRunGuideMeta,
) -> String {
    let source_refs_json =
        serde_json::to_string(&meta.source_refs).unwrap_or_else(|_| "[]".to_string());
    format!(
        "# Cozmio Compact Run Guide\n\nsource_refs: {source_refs_json}\nrun_id: {run_id}\npacket_id: {packet_id}\nartifact_id: {artifact_id}\ncreated_at: {created_at}\n\n{body}\n",
        run_id = meta.run_id.clone().unwrap_or_default(),
        packet_id = meta.packet_id.clone().unwrap_or_default(),
        artifact_id = artifact.artifact_id,
        created_at = meta.created_at,
        body = artifact.body.trim()
    )
}

fn format_compact_summary_file(
    artifact: &MemoryCompactionArtifact,
    meta: &CompactRunGuideMeta,
) -> String {
    let source_refs_json =
        serde_json::to_string(&meta.source_refs).unwrap_or_else(|_| "[]".to_string());
    format!(
        "# Cozmio Memory Compact Summary\n\nsource_refs: {source_refs_json}\nrun_id: {run_id}\npacket_id: {packet_id}\nartifact_id: {artifact_id}\ncreated_at: {created_at}\n\n{body}\n",
        run_id = meta.run_id.clone().unwrap_or_default(),
        packet_id = meta.packet_id.clone().unwrap_or_default(),
        artifact_id = artifact.artifact_id,
        created_at = meta.created_at,
        body = artifact.body.trim()
    )
}

fn failed_execution_result(
    reason: MemoryCompactionExecutionFailureReason,
    executed_at: i64,
    run_id: Option<String>,
    packet_id: Option<String>,
    source_refs: Vec<String>,
) -> MemoryCompactionExecutionResult {
    MemoryCompactionExecutionResult {
        status: MemoryCompactionExecutionStatus::Failed,
        failure_reason: Some(reason),
        prompt_path: latest_run_guide_prompt_path().display().to_string(),
        packet_path: latest_packet_path().display().to_string(),
        run_path: latest_run_path().display().to_string(),
        run_guide_path: compact_run_guide_path().display().to_string(),
        meta_path: compact_run_guide_meta_path().display().to_string(),
        compact_summary_path: None,
        run_id,
        packet_id,
        source_refs,
        model_name: None,
        call_duration_ms: None,
        executed_at,
    }
}

fn write_latest_execution_result(result: &MemoryCompactionExecutionResult) -> Result<(), String> {
    std::fs::create_dir_all(compaction_dir()).map_err(|error| error.to_string())?;
    write_json(&latest_execution_path(), result)
}

fn latest_packet_path() -> PathBuf {
    compaction_dir().join("latest_packet.json")
}

fn latest_run_path() -> PathBuf {
    compaction_dir().join("latest_run.json")
}

fn latest_run_guide_prompt_path() -> PathBuf {
    compaction_dir().join("latest_run_guide_prompt.md")
}

fn latest_execution_path() -> PathBuf {
    compaction_dir().join("latest_execution.json")
}

fn read_json<T: for<'de> Deserialize<'de>>(path: &Path) -> Result<T, String> {
    let body = std::fs::read_to_string(path).map_err(|error| error.to_string())?;
    serde_json::from_str(&body).map_err(|error| error.to_string())
}

fn write_json<T: Serialize>(path: &Path, value: &T) -> Result<(), String> {
    let body = serde_json::to_string_pretty(value).map_err(|error| error.to_string())?;
    std::fs::write(path, body).map_err(|error| error.to_string())
}

fn compaction_dir() -> PathBuf {
    dirs::data_local_dir()
        .unwrap_or_else(|| PathBuf::from("."))
        .join("cozmio")
        .join("memory_compaction")
}

fn file_modified_unix(path: &Path) -> i64 {
    std::fs::metadata(path)
        .and_then(|metadata| metadata.modified())
        .ok()
        .and_then(|modified| modified.duration_since(std::time::UNIX_EPOCH).ok())
        .map(|duration| duration.as_secs() as i64)
        .unwrap_or_default()
}

fn parse_timestamp_or_zero(value: Option<&str>) -> i64 {
    let Some(value) = value else {
        return 0;
    };
    chrono::DateTime::parse_from_rfc3339(value)
        .map(|timestamp| timestamp.timestamp())
        .unwrap_or_default()
}

fn contains_any(value: &str, needles: &[&str]) -> bool {
    needles.iter().any(|needle| value.contains(needle))
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn trigger_evaluation_uses_only_fact_thresholds() {
        let sources = vec![
            source(
                "run_guide:current",
                CompactionSourceKind::RunGuide,
                201,
                25_001,
            ),
            MemoryCompactionSource {
                source_ref: CompactionSourceRef {
                    ref_id: "feedback:1".to_string(),
                    source_kind: CompactionSourceKind::FeedbackRecord,
                    created_at: 1,
                    path: None,
                    memory_id: Some("mem_1".to_string()),
                    session_id: None,
                    trace_id: None,
                    line_count: 1,
                    char_count: 10,
                    feedback_record_count: 5,
                    recovery_record_count: 0,
                    file_change_count: 0,
                    failure_count: 0,
                    user_feedback_count: 0,
                },
                body: "feedback fact".to_string(),
            },
        ];

        let evaluation = evaluate_compaction_triggers(&sources, &MemoryCompactionConfig::default());

        assert!(evaluation.should_compact);
        assert_eq!(
            evaluation.trigger_fact_refs,
            vec!["run_guide:current".to_string(), "feedback:1".to_string()]
        );
    }

    #[test]
    fn source_from_experience_classifies_all_events_fact_first() {
        let foreground = cozmio_memory::ExperienceSource {
            source_ref: "experience:test:foreground".to_string(),
            trace_id: None,
            session_id: None,
            event_kind: "foreground_observation".to_string(),
            window_title: Some("微信".to_string()),
            process_name: Some("Weixin.exe".to_string()),
            timestamp: Some("2026-05-14T11:13:44Z".to_string()),
            factual_text: "Foreground observation captured.".to_string(),
            raw_ref: None,
            artifact_refs_json: "[]".to_string(),
        };
        let model_output = cozmio_memory::ExperienceSource {
            source_ref: "experience:test:model-output".to_string(),
            trace_id: Some("trace-1".to_string()),
            session_id: None,
            event_kind: "popup_model_output".to_string(),
            window_title: Some("微信".to_string()),
            process_name: Some("Weixin.exe".to_string()),
            timestamp: Some("2026-05-14T11:13:45Z".to_string()),
            factual_text: "Popup model output captured.".to_string(),
            raw_ref: Some("action_log:trace:trace-1:model_output".to_string()),
            artifact_refs_json: "[]".to_string(),
        };

        // fact-first: all events are retained and classified
        assert_eq!(
            source_from_experience(foreground).source_ref.source_kind,
            CompactionSourceKind::OtherFact
        );
        assert_eq!(
            source_from_experience(model_output).source_ref.source_kind,
            CompactionSourceKind::OtherFact
        );
    }

    #[test]
    fn source_from_experience_keeps_feedback_and_executor_events() {
        let feedback = cozmio_memory::ExperienceSource {
            source_ref: "experience:test:popup-confirmed".to_string(),
            trace_id: Some("trace-2".to_string()),
            session_id: None,
            event_kind: "popup_confirmed".to_string(),
            window_title: Some("微信".to_string()),
            process_name: Some("Weixin.exe".to_string()),
            timestamp: Some("2026-05-14T11:13:46Z".to_string()),
            factual_text: "Popup action event_kind=popup_confirmed.".to_string(),
            raw_ref: None,
            artifact_refs_json: "[]".to_string(),
        };
        let executor = cozmio_memory::ExperienceSource {
            source_ref: "experience:test:executor-completed".to_string(),
            trace_id: Some("trace-3".to_string()),
            session_id: Some("session-1".to_string()),
            event_kind: "executor_completed".to_string(),
            window_title: Some("Cozmio 工位".to_string()),
            process_name: Some("cozmio.exe".to_string()),
            timestamp: Some("2026-05-14T11:13:47Z".to_string()),
            factual_text: "Relay event event_kind=executor_completed.".to_string(),
            raw_ref: None,
            artifact_refs_json: "[]".to_string(),
        };

        assert_eq!(
            source_from_experience(feedback).source_ref.source_kind,
            CompactionSourceKind::FeedbackRecord
        );
        assert_eq!(
            source_from_experience(executor).source_ref.source_kind,
            CompactionSourceKind::ExecutorSession
        );
    }

    fn source(
        ref_id: &str,
        source_kind: CompactionSourceKind,
        line_count: usize,
        char_count: usize,
    ) -> MemoryCompactionSource {
        MemoryCompactionSource {
            source_ref: CompactionSourceRef {
                ref_id: ref_id.to_string(),
                source_kind,
                created_at: 1,
                path: None,
                memory_id: None,
                session_id: None,
                trace_id: None,
                line_count,
                char_count,
                feedback_record_count: 0,
                recovery_record_count: 0,
                file_change_count: 0,
                failure_count: 0,
                user_feedback_count: 0,
            },
            body: "a\nb".to_string(),
        }
    }
}
