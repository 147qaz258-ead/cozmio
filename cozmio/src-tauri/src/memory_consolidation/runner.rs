use chrono::{Duration as ChronoDuration, Utc};
use cozmio_memory::{
    run_migrations, AgentMemory, AgentMemoryStore, ConsolidationRun, Database, ExperienceSource,
    MemoryWrite,
};
use sha256::digest;
use std::collections::BTreeSet;
use std::path::{Path, PathBuf};
use std::sync::atomic::{AtomicI64, Ordering};

use super::output_parser::parse_consolidation_model_output;
use super::types::*;

static LAST_IDLE_CONSOLIDATION_AT: AtomicI64 = AtomicI64::new(0);

fn memory_db_path() -> PathBuf {
    Database::memory_dir().join("cozmio.db")
}

pub(crate) fn runtime_recall_admission_path() -> PathBuf {
    Database::memory_dir().join("latest_runtime_recall_admission.json")
}

pub fn load_latest_runtime_recall_admission() -> Option<RuntimeRecallAdmissionSnapshot> {
    let path = runtime_recall_admission_path();
    let content = std::fs::read_to_string(path).ok()?;
    serde_json::from_str(&content).ok()
}

pub fn open_memory_db() -> Result<Database, String> {
    let path = memory_db_path();
    if let Some(parent) = path.parent() {
        std::fs::create_dir_all(parent).map_err(|e| e.to_string())?;
    }

    let db = Database::new(&path).map_err(|e| e.to_string())?;
    run_migrations(&db).map_err(|e| e.to_string())?;
    Ok(db)
}

pub(super) fn now_unix() -> i64 {
    Utc::now().timestamp()
}

pub(super) fn stable_id(prefix: &str, created_at: i64, material: &str) -> String {
    let hash = digest(format!("{prefix}:{created_at}:{material}"));
    format!("{prefix}_{}", &hash[..16])
}

pub(super) fn normalize_source_refs(refs: &[String]) -> Vec<String> {
    refs.iter()
        .map(|source_ref| source_ref.trim())
        .filter(|source_ref| !source_ref.is_empty())
        .map(str::to_string)
        .collect::<BTreeSet<_>>()
        .into_iter()
        .collect()
}

pub(super) fn create_memory(
    store: &AgentMemoryStore<'_>,
    body: String,
    layer: String,
    source_refs: Vec<String>,
    producer: String,
) -> Result<AgentMemoryDto, String> {
    if let Some(existing) = find_exact_active_memory(store, &layer, &body, &source_refs)? {
        return Ok(existing);
    }

    let id = store
        .remember_memory(MemoryWrite {
            body,
            layer,
            lifecycle: "draft".to_string(),
            source_refs,
            supersedes_id: None,
            producer,
            expires_at: None,
        })
        .map_err(|e| e.to_string())?;
    memory_by_id(store, id)
}

fn find_exact_active_memory(
    store: &AgentMemoryStore<'_>,
    layer: &str,
    body: &str,
    source_refs: &[String],
) -> Result<Option<AgentMemoryDto>, String> {
    let normalized_source_refs = normalize_source_refs(source_refs);
    for memory in store.list_non_rejected().map_err(|e| e.to_string())? {
        if memory.layer != layer || memory.body != body {
            continue;
        }
        let stored_refs: Vec<String> = serde_json::from_str(&memory.source_refs_json)
            .map_err(|e| format!("failed to decode memory source refs: {e}"))?;
        if normalize_source_refs(&stored_refs) == normalized_source_refs {
            return Ok(Some(agent_memory_to_dto(memory)));
        }
    }
    Ok(None)
}

pub(super) fn supersede_memory(
    store: &AgentMemoryStore<'_>,
    old_id: i64,
    body: String,
    layer: String,
    source_refs: Vec<String>,
    producer: String,
) -> Result<AgentMemoryDto, String> {
    let id = store
        .supersede_memory(
            old_id,
            MemoryWrite {
                body,
                layer,
                lifecycle: "draft".to_string(),
                source_refs,
                supersedes_id: Some(old_id),
                producer,
                expires_at: None,
            },
        )
        .map_err(|e| e.to_string())?;
    memory_by_id(store, id)
}

fn memory_by_id(store: &AgentMemoryStore<'_>, id: i64) -> Result<AgentMemoryDto, String> {
    let stored = store
        .get(id)
        .map_err(|e| e.to_string())?
        .ok_or_else(|| format!("Inserted memory was not found: {id}"))?;
    Ok(agent_memory_to_dto(stored))
}

pub(super) fn agent_memory_to_dto(memory: AgentMemory) -> AgentMemoryDto {
    let created_at = parse_sqlite_time(memory.created_at.as_deref()).unwrap_or_default();
    let updated_at = parse_sqlite_time(memory.updated_at.as_deref()).unwrap_or(created_at);
    AgentMemoryDto {
        memory_id: memory.id.unwrap_or_default().to_string(),
        created_at,
        updated_at,
        layer: memory.layer,
        lifecycle: memory.lifecycle,
        body: memory.body,
        source_refs: serde_json::from_str(&memory.source_refs_json).unwrap_or_default(),
        supersedes: memory.supersedes_id.map(|id| id.to_string()),
        last_used_at: parse_sqlite_time(memory.last_used_at.as_deref()),
        use_count: memory.used_count,
        producer: memory.producer,
    }
}

pub(super) fn parse_sqlite_time(value: Option<&str>) -> Option<i64> {
    value.and_then(|value| {
        chrono::NaiveDateTime::parse_from_str(value, "%Y-%m-%d %H:%M:%S")
            .ok()
            .map(|dt| dt.and_utc().timestamp())
    })
}

pub fn prepare_memory_consolidation_impl(
    sources: Vec<ConsolidationSourceInput>,
) -> Result<ConsolidationPacket, String> {
    if sources.is_empty() {
        return Err("sources must be non-empty".to_string());
    }

    let created_at = now_unix();
    let mut prepared = Vec::with_capacity(sources.len());
    for (idx, source) in sources.into_iter().enumerate() {
        let source_text = source.source_text.trim();
        if source_text.is_empty() {
            return Err(format!("source_text is empty at index {idx}"));
        }

        let source_kind = source.source_kind.trim();
        if source_kind.is_empty() {
            return Err(format!("source_kind is empty at index {idx}"));
        }

        let source_ref = source.source_ref.unwrap_or_else(|| {
            let hash = digest(format!("{created_at}:{idx}:{source_kind}:{source_text}"));
            format!("source_{}", &hash[..16])
        });

        prepared.push(ConsolidationSource {
            source_ref,
            source_kind: source_kind.to_string(),
            source_text: source_text.to_string(),
            timestamp: source.timestamp.unwrap_or_else(|| Utc::now().to_rfc3339()),
        });
    }

    let material = serde_json::to_string(&prepared).map_err(|e| e.to_string())?;
    Ok(ConsolidationPacket {
        packet_id: stable_id("packet", created_at, &material),
        created_at,
        sources: prepared,
        related_memories: Vec::new(),
        current_hot_context: String::new(),
    })
}

pub fn build_consolidation_packet_from_store(
    store: &AgentMemoryStore<'_>,
    limit: usize,
    current_hot_context: String,
) -> Result<ConsolidationPacket, String> {
    let sources = store
        .recent_experience_sources(limit)
        .map_err(|e| e.to_string())?
        .into_iter()
        .rev()
        .map(source_to_packet_input)
        .collect::<Vec<_>>();
    let mut packet = prepare_memory_consolidation_impl(sources)?;
    packet.current_hot_context = current_hot_context;
    packet.related_memories = related_memories_for_packet(store, &packet, 8)?;
    Ok(packet)
}

pub(super) fn source_to_packet_input(source: ExperienceSource) -> ConsolidationSourceInput {
    let source_ref = source.source_ref.clone();
    let timestamp = source.timestamp.clone();
    let event_kind = source.event_kind.clone();
    ConsolidationSourceInput {
        source_kind: event_kind.clone(),
        source_text: format!(
            "source_ref={} timestamp={} trace_id={} session_id={} event_kind={} window_title={} process_name={} factual_text={} raw_ref={} artifact_refs={}",
            source_ref,
            timestamp.clone().unwrap_or_default(),
            source.trace_id.unwrap_or_default(),
            source.session_id.unwrap_or_default(),
            event_kind,
            source.window_title.unwrap_or_default(),
            source.process_name.unwrap_or_default(),
            source.factual_text,
            source.raw_ref.unwrap_or_default(),
            source.artifact_refs_json
        ),
        source_ref: Some(source_ref),
        timestamp,
    }
}

pub(super) fn related_memories_for_packet(
    store: &AgentMemoryStore<'_>,
    packet: &ConsolidationPacket,
    limit: usize,
) -> Result<Vec<RelatedMemory>, String> {
    let query = packet
        .sources
        .iter()
        .map(|source| source.source_text.as_str())
        .collect::<Vec<_>>()
        .join("\n");
    let recalled_memories = store
        .recall_active_by_text(&query, limit)
        .map_err(|e| e.to_string())?;

    // Increment use_count for procedure memories and collect results
    let mut memories = Vec::with_capacity(recalled_memories.len());
    for memory in recalled_memories {
        if !crate::memory_consolidation::is_consolidation_related_memory_layer(&memory.layer) {
            continue;
        }
        let memory_id = memory.id.unwrap_or_default();
        let is_procedure = memory.layer == crate::memory_consolidation::PROCEDURE_LAYER;

        // Increment use_count for procedure memories when recalled
        if is_procedure && memory_id > 0 {
            let _ = store.mark_used(memory_id);
            // TODO: insert_usage_event not available on AgentMemoryStore
            // let _ = store.insert_usage_event(memory_id, None, None, "procedure_recall", None);
        }

        let last_used_at = parse_sqlite_time(memory.last_used_at.as_deref());
        memories.push(RelatedMemory {
            memory_id: memory_id.to_string(),
            layer: memory.layer,
            body: memory.body,
            source_refs: serde_json::from_str(&memory.source_refs_json).unwrap_or_default(),
            use_count: if is_procedure {
                Some(memory.used_count)
            } else {
                None
            },
            last_used_at,
        });
    }
    memories.sort_by(|left, right| left.memory_id.cmp(&right.memory_id));
    Ok(memories)
}

pub(super) fn load_current_hot_context_from_path(path: &Path) -> String {
    match std::fs::read_to_string(path) {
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

pub fn hot_context_path() -> Option<PathBuf> {
    dirs::data_local_dir().map(|base| base.join("cozmio").join("human_context.md"))
}

pub(super) fn load_current_hot_context_for_consolidation() -> String {
    if let Some(path) = hot_context_path() {
        load_current_hot_context_from_path(&path)
    } else {
        "[hot_context_unavailable: failed to resolve local data directory]".to_string()
    }
}

/// Read the current hot context file content (human_context.md).
/// Returns empty string if file does not exist.
pub fn get_hot_context() -> String {
    hot_context_path()
        .map(|p| std::fs::read_to_string(&p).unwrap_or_default())
        .unwrap_or_default()
}

fn resolve_hot_context_path() -> Result<PathBuf, String> {
    hot_context_path().ok_or_else(|| "failed to resolve local data directory".to_string())
}

/// Write new content to the hot context file (human_context.md).
/// Creates the file and parent directories if they do not exist.
#[allow(dead_code)]
fn write_hot_context_file(content: &str) -> Result<(), String> {
    let path = resolve_hot_context_path()?;
    write_hot_context_file_to_path(&path, content)
}

fn write_hot_context_file_to_path(path: &Path, content: &str) -> Result<(), String> {
    if let Some(parent) = path.parent() {
        std::fs::create_dir_all(parent)
            .map_err(|e| format!("failed to create directory: {}", e))?;
    }
    std::fs::write(path, content).map_err(|e| format!("failed to write hot context: {}", e))?;
    Ok(())
}

pub fn apply_hot_context_proposal_impl(
    db: &Database,
    hot_context_path: &Path,
    memory_id: &str,
) -> Result<(), String> {
    let store = AgentMemoryStore::new(db);
    let id = memory_id
        .trim()
        .parse::<i64>()
        .map_err(|error| format!("memory_id must be numeric: {error}"))?;
    let memory = store
        .get(id)
        .map_err(|error| error.to_string())?
        .ok_or_else(|| format!("memory not found: {memory_id}"))?;
    if !crate::memory_consolidation::is_hot_context_proposal_layer(&memory.layer) {
        return Err(format!(
            "memory_id {} is not a hot context proposal",
            memory_id.trim()
        ));
    }

    write_hot_context_file_to_path(hot_context_path, &memory.body)?;

    db.conn
        .lock()
        .map_err(|e| e.to_string())?
        .execute(
            "UPDATE agent_memories SET lifecycle = 'archived', updated_at = datetime('now') WHERE id = ?1",
            [id],
        )
        .map_err(|error| error.to_string())?;

    let mut artifact_refs =
        serde_json::from_str::<Vec<String>>(&memory.source_refs_json).unwrap_or_default();
    artifact_refs.push("human_context.md".to_string());
    crate::experience_recorder::record_memory_feedback_with_store(
        &store,
        "hot_context_proposal_applied",
        memory_id.trim(),
        &format!(
            "hot context proposal applied to human_context.md and archived memory_id={}",
            id
        ),
        artifact_refs,
    )?;
    Ok(())
}

pub fn apply_hot_context_proposal_command_path<F, P>(
    open_db: F,
    resolve_path: P,
    memory_id: &str,
) -> Result<(), String>
where
    F: FnOnce() -> Result<Database, String>,
    P: FnOnce() -> Result<PathBuf, String>,
{
    let db = open_db()?;
    let path = resolve_path()?;
    apply_hot_context_proposal_impl(&db, &path, memory_id)
}

pub fn apply_hot_context_proposal(memory_id: String) -> Result<(), String> {
    apply_hot_context_proposal_command_path(open_memory_db, resolve_hot_context_path, &memory_id)
}

pub fn build_consolidation_prompt(
    packet: &ConsolidationPacket,
) -> Result<ConsolidationPrompt, String> {
    let packet_json = serde_json::to_string_pretty(packet).map_err(|e| e.to_string())?;
    let prompt = format!(
        r#"You are Cozmio's long-term memory maintenance agent.

Your job is not to chat with the user. Your job is to maintain Cozmio's future behavior using only durable evidence from this packet.

MEMORY PROTOCOL:
- Treat this as self-maintenance. Do not wait for user confirmation before proposing memory writes.
- Separate transient facts from durable guidance.
- episode = what happened in this specific trace/thread and may matter briefly.
- reflection = what Cozmio learned about how it should judge or react next time.
- procedure = stable reusable operating pattern, policy, or workflow rule.
- update_hot_context = draft rewrite candidate for the stable guide file, not an append and not an auto-apply.
- remove_or_supersede = replace or retire stale memory when new evidence is stronger.
- abstain = choose this when the packet is too weak, too repetitive, or too local to deserve memory.

STABLE GUIDE REWRITE RULES:

What the stable guide is for:
- Durable user preferences (stable across sessions and devices).
- Repeated workflow constraints the user has stated more than once.
- Long-horizon operating rules about how Cozmio should behave.

What the stable guide is NOT for:
- Anything that starts with "刚刚 / 刚从 / 这一轮 / 当前可能 / 最近切换到 / 现在正在" — these are live observations, not durable preferences.
- Raw window-switch logs, screenshot dumps, error tails.
- Inferred intent ("可能在调试 X", "也许想验证 Y") — never promote inference into the stable guide.
- Short-term debugging state that will be irrelevant in a week.

How to organize the file (use these section headings, in this order, omit any section that has no durable content):

## 用户长期偏好
  Stable preferences the user has expressed and is unlikely to revise in the near term. One line per preference. Each line MUST end with a source_ref in the form [src: <source_ref_id>].

## 长期项目事实
  Stable facts about the user's projects, environments, tooling choices. Same source_ref rule.

## 长期工作模式
  Recurring patterns in how the user works (preferred order of operations, what they always check first, how they prefer to be interrupted). Same source_ref rule.

## 长期环境结构
  Stable structural facts (paths, hostnames, account names, hardware topology) that survive across sessions. Same source_ref rule.

Writing discipline:
- Never append a fragment. update_hot_context is a full rewrite of the section you are touching — rewrite for coherence, then hand back the whole rewritten guide.
- If the existing guide already contains short-term 叙述 or inferred intent (typical leakage from earlier rounds), rewrite the file to remove them. Self-cleaning is part of this role.
- If two lines in the same section say nearly the same thing, merge them into one cleaner line — that is your dedup channel. Do not ask code to do it.
- Every non-abstain line MUST cite at least one source_ref from FACTUAL_PACKET. No source_ref = do not write.
- If the packet does not contain durable evidence, choose abstain. Abstain is the default, not the fallback.

When to rewrite the whole file:
- Whenever the existing guide has more than a few lines that violate the rules above. Rewriting is cheaper than patching, and the stable guide has a hard character budget.

BOUNDARIES:
- This role is memory consolidation only, not observer/runtime judgment, not memory compaction, and not daily dream reflection.
- Use only factual material from the packet.
- Do not invent motives, intent, task phase, or hidden user state.
- Preserve uncertainty when evidence is ambiguous.
- Write only if future Cozmio behavior should change.
- Cite source_refs for every non-abstain operation.
- Prefer feedback-bearing experience such as confirm, cancel, dismiss, expiration, executor completed, executor failed, user correction, or memory rejection.
- Avoid stable conclusions from screenshot-only evidence.
- Local-only route: do not request cloud or external execution for consolidation.

TOOLS:
- remember_episode: create layer episode for what happened.
- remember_reflection: create layer reflection for what should change next time.
- remember_skill: create layer procedure for a reusable helping or handoff pattern.
- update_hot_context: create layer hot_context_proposal only; it is a draft for later review and must not be auto-applied by the observer/runtime path.
- remove_or_supersede: reject or supersede an existing memory; target_memory_id is required.
- abstain: record that no memory update is warranted.

Return JSON with shape:
{{"operations":[{{"operation_type":"remember_episode|remember_reflection|remember_skill|update_hot_context|remove_or_supersede|abstain","layer":"episode|reflection|procedure|hot_context_proposal","body":"natural language memory text","source_refs":["..."],"target_memory_id":"optional numeric id"}}]}}

FACTUAL_PACKET:
{packet_json}
"#
    );
    Ok(ConsolidationPrompt {
        packet_id: packet.packet_id.clone(),
        prompt,
    })
}

/// Retention days per layer
fn retention_days_for_layer(layer: &str) -> i64 {
    match layer {
        "episode" => 30,
        "reflection" => 90,
        "procedure" => 365,
        _ => 90, // default
    }
}

/// Expire stale memories based on layer retention policies.
/// Called during consolidation runs.
pub fn expire_stale_memories(db: &Database) -> Result<usize, String> {
    let conn = db.conn.lock().map_err(|e| e.to_string())?;

    // Get all active/draft memories that don't have an expires_at set
    let mut stmt = conn
        .prepare(
            "SELECT id, layer, created_at FROM agent_memories
             WHERE lifecycle IN ('active', 'draft') AND expires_at IS NULL",
        )
        .map_err(|e| e.to_string())?;

    let rows = stmt
        .query_map([], |row| {
            Ok((
                row.get::<_, i64>(0)?,
                row.get::<_, String>(1)?,
                row.get::<_, String>(2)?,
            ))
        })
        .map_err(|e| e.to_string())?;

    let now = Utc::now();
    let mut expired_count = 0;

    for row in rows {
        let (id, layer, created_at_str) = row.map_err(|e| e.to_string())?;
        let created_at =
            chrono::NaiveDateTime::parse_from_str(&created_at_str, "%Y-%m-%d %H:%M:%S")
                .or_else(|_| {
                    chrono::NaiveDateTime::parse_from_str(&created_at_str, "%Y-%m-%dT%H:%M:%S")
                })
                .unwrap_or_else(|_| now.naive_utc());
        let created_at_dt = chrono::DateTime::<Utc>::from_naive_utc_and_offset(created_at, Utc);
        let retention = retention_days_for_layer(&layer);

        if now.signed_duration_since(created_at_dt) > ChronoDuration::days(retention) {
            conn.execute(
                "UPDATE agent_memories SET lifecycle = 'expired', updated_at = datetime('now') WHERE id = ?1",
                [id],
            ).map_err(|e| e.to_string())?;
            expired_count += 1;
        }
    }

    Ok(expired_count)
}

pub fn run_manual_consolidation_impl(
    db: &Database,
    trigger_kind: &str,
    operations: Vec<MemoryOperationInput>,
) -> Result<ConsolidationRunDto, String> {
    if let Err(e) = expire_stale_memories(db) {
        log::warn!("[consolidation] expire_stale_memories failed: {}", e);
    }
    let store = AgentMemoryStore::new(db);
    let packet = build_consolidation_packet_from_store(
        &store,
        50,
        load_current_hot_context_for_consolidation(),
    )?;
    run_manual_consolidation_with_packet(db, trigger_kind, packet, operations)
}

pub fn run_manual_consolidation_with_packet(
    db: &Database,
    trigger_kind: &str,
    packet: ConsolidationPacket,
    operations: Vec<MemoryOperationInput>,
) -> Result<ConsolidationRunDto, String> {
    if operations.is_empty() {
        return Err("operations must be non-empty".to_string());
    }
    let store = AgentMemoryStore::new(db);
    let packet_json = serde_json::to_string(&packet).map_err(|e| e.to_string())?;
    let run_id = store
        .create_consolidation_run(trigger_kind, "local-manual", &packet_json, None)
        .map_err(|e| e.to_string())?;

    let mut applied = Vec::new();
    for input in operations {
        match super::apply_memory_operation_impl(db, &packet, input) {
            Ok(result) => applied.push(result),
            Err(error) => {
                let _ = store.fail_consolidation_run(run_id, &error);
                return Err(error);
            }
        }
    }

    // Promote newly created draft memories to active after successful consolidation.
    for applied_result in &applied {
        if let Some(ref mem) = applied_result.memory {
            if let Ok(id) = mem.memory_id.parse::<i64>() {
                if let Err(e) = store.promote_to_active(id) {
                    log::warn!(
                        "[consolidation] promote draft→active failed id={}: {}",
                        id,
                        e
                    );
                }
            }
        }
    }

    let output_text = serde_json::to_string(&applied).map_err(|e| e.to_string())?;
    store
        .complete_consolidation_run(run_id, &output_text)
        .map_err(|e| e.to_string())?;
    Ok(run_to_dto(
        store
            .get_consolidation_run(run_id)
            .map_err(|e| e.to_string())?
            .ok_or_else(|| format!("consolidation run not found: {run_id}"))?,
        packet,
        applied,
    ))
}

fn run_to_dto(
    run: ConsolidationRun,
    packet: ConsolidationPacket,
    operations: Vec<ApplyMemoryOperationResult>,
) -> ConsolidationRunDto {
    ConsolidationRunDto {
        run_id: run.id.unwrap_or_default().to_string(),
        trigger_kind: run.trigger_kind,
        route: run.route,
        status: run.status,
        output_text: run.output_text,
        error_text: run.error_text,
        operations,
        packet,
    }
}

pub fn schedule_consolidation_after_event(trigger_kind: &str) {
    if !crate::experience_recorder::is_enabled() {
        return;
    }
    let trigger_kind = trigger_kind.to_string();
    std::thread::spawn(move || {
        // Load config inside thread to get consolidation_model_name
        let config = match crate::config::Config::load() {
            Ok(c) => c,
            Err(e) => {
                log::warn!("Consolidation skipped: failed to load config: {}", e);
                return;
            }
        };

        // Constraint check: cloud/executor consolidation requires explicit allowed material
        if config.memory_maintenance_mode != "local" {
            log::warn!(
                "cloud/executor consolidation requires explicit allowed material: mode={}",
                config.memory_maintenance_mode
            );
            // Note: Does not block execution - full allowed material system not yet implemented
        }

        match open_memory_db().and_then(|db| {
            let store = AgentMemoryStore::new(&db);
            let packet = build_consolidation_packet_from_store(
                &store,
                50,
                load_current_hot_context_for_consolidation(),
            )?;
            let prompt = build_consolidation_prompt(&packet)?;
            let packet_json = serde_json::to_string(&packet).map_err(|e| e.to_string())?;
            let model_client = crate::model_client::ModelClient::new(config);
            let model_name = model_client.consolidation_model_name().to_string();
            let run_id = store
                .create_consolidation_run(
                    &trigger_kind,
                    "local-live",
                    &packet_json,
                    Some(&model_name),
                )
                .map_err(|e| e.to_string())?;
            let (response_text, used_model, _call_duration_ms) = model_client
                .call_consolidation_model_from(&prompt.prompt, "memory_consolidation")
                .map_err(|e| {
                    store
                        .fail_consolidation_run(run_id, &format!("model call failed: {}", e))
                        .ok();
                    e
                })?;
            if response_text.trim().is_empty() {
                store
                    .complete_consolidation_run(run_id, "abstain: empty model response")
                    .map_err(|e| e.to_string())?;
                return Ok(());
            }
            let operations = match parse_consolidation_model_output(&response_text) {
                Ok(ops) => ops,
                Err(e) => {
                    let preview: String = response_text.chars().take(200).collect();
                    log::warn!(
                        "[CONSOLIDATION] Parse failed (model returned non-JSON), treating as abstain. raw_preview: {}",
                        preview
                    );
                    store
                        .complete_consolidation_run(
                            run_id,
                            &format!("abstain: model returned non-JSON ({}). preview: {}", e, preview),
                        )
                        .map_err(|e| e.to_string())?;
                    return Ok(());
                }
            };
            let operations_count = operations.len();
            let mut created_draft_ids = Vec::new();
            for op_input in operations {
                let result = super::apply_memory_operation_impl(&db, &packet, op_input);
                match result {
                    Ok(applied) => {
                        if let Some(ref mem) = applied.memory {
                            if let Ok(id) = mem.memory_id.parse::<i64>() {
                                created_draft_ids.push(id);
                            }
                        }
                    }
                    Err(apply_err) => {
                        log::warn!("Consolidation op failed: {}", apply_err);
                    }
                }
            }
            // Promote newly created draft memories to active after successful consolidation.
            // The consolidation model's output is the validation step;
            // draft → active means "model decided this memory is worth keeping."
            for draft_id in &created_draft_ids {
                if let Err(e) = store.promote_to_active(*draft_id) {
                    log::warn!(
                        "[consolidation] promote draft→active failed id={}: {}",
                        draft_id, e
                    );
                }
            }
            store
                .complete_consolidation_run(
                    run_id,
                    &format!(
                        "model={} operations_applied={}\n{}",
                        used_model, operations_count, response_text
                    ),
                )
                .map_err(|e| e.to_string())
        }) {
            Ok(()) => log::debug!("Consolidation live run completed trigger={}", trigger_kind),
            Err(error) => log::warn!(
                "Consolidation live run failed trigger={} error={}",
                trigger_kind,
                error
            ),
        }
    });
}

pub fn schedule_idle_consolidation_if_due() {
    if !crate::experience_recorder::is_enabled() {
        return;
    }
    let now = now_unix();
    let previous = LAST_IDLE_CONSOLIDATION_AT.load(Ordering::Relaxed);
    if now - previous < IDLE_CONSOLIDATION_COOLDOWN_SECS {
        return;
    }
    if LAST_IDLE_CONSOLIDATION_AT
        .compare_exchange(previous, now, Ordering::Relaxed, Ordering::Relaxed)
        .is_err()
    {
        return;
    }

    match open_memory_db() {
        Ok(db) => {
            if let Err(error) = expire_stale_memories(&db) {
                log::warn!(
                    "[consolidation] idle expire_stale_memories failed: {}",
                    error
                );
            }
        }
        Err(error) => {
            log::warn!(
                "[consolidation] idle open_memory_db failed before expiration: {}",
                error
            );
        }
    }

    schedule_consolidation_after_event("idle_unconsolidated_events");
}
