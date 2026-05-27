use cozmio_memory::AgentMemoryStore;
use serde::{Deserialize, Serialize};
use std::path::{Path, PathBuf};

const MAX_DAILY_DREAM_SOURCES: usize = 120;
const MAX_SOURCE_BODY_CHARS: usize = 4_000;

#[derive(Debug, Clone, Serialize, Deserialize, PartialEq, Eq)]
pub struct DailyDreamSourceEntry {
    pub source_ref: String,
    pub source_kind: DailyDreamSourceKind,
    pub created_at: i64,
    pub updated_at: Option<i64>,
    pub title: String,
    pub body: String,
    pub source_refs: Vec<String>,
    pub line_count: usize,
    pub char_count: usize,
}

#[derive(Debug, Clone, Serialize, Deserialize, PartialEq, Eq)]
#[serde(rename_all = "snake_case")]
pub enum DailyDreamSourceKind {
    ExecutorSession,
    FeedbackRecord,
    ExperienceFact,
}

#[derive(Debug, Clone, Serialize, Deserialize, PartialEq, Eq)]
pub struct DailyDreamPacket {
    pub packet_id: String,
    pub date: String,
    pub created_at: i64,
    pub source_refs: Vec<String>,
    pub entries: Vec<DailyDreamSourceEntry>,
    pub total_line_count: usize,
    pub total_char_count: usize,
}

#[derive(Debug, Clone, Serialize, Deserialize, PartialEq, Eq)]
pub struct DailyDreamArtifact {
    pub artifact_id: String,
    pub date: String,
    pub body: String,
    pub source_refs: Vec<String>,
    pub lifecycle: DailyDreamLifecycle,
    pub created_at: i64,
}

#[derive(Debug, Clone, Serialize, Deserialize, PartialEq, Eq)]
#[serde(rename_all = "snake_case")]
pub enum DailyDreamLifecycle {
    PendingReview,
    Rejected,
}

#[derive(Debug, Clone, Serialize, Deserialize, PartialEq, Eq)]
pub struct DailyDreamMeta {
    pub artifact_id: String,
    pub packet_id: String,
    pub date: String,
    pub lifecycle: DailyDreamLifecycle,
    pub source_refs: Vec<String>,
    pub packet_path: String,
    pub prompt_path: String,
    pub artifact_path: String,
    pub meta_path: String,
    pub model_name: Option<String>,
    pub call_duration_ms: Option<u64>,
    pub created_at: i64,
}

#[derive(Debug, Clone, Serialize, Deserialize, PartialEq, Eq)]
pub struct DailyDreamGenerationResult {
    pub packet: DailyDreamPacket,
    pub artifact: DailyDreamArtifact,
    pub meta: DailyDreamMeta,
}

#[tauri::command]
pub fn generate_daily_dream(
    state: tauri::State<'_, crate::commands::AppState>,
    date: Option<String>,
) -> Result<DailyDreamGenerationResult, String> {
    let date = date.unwrap_or_else(today_local_date);
    let entries = collect_daily_dream_sources(state, &date)?;
    let config = crate::config::Config::load()?;
    let created_at = now_unix();
    let packet = build_daily_dream_packet(&date, entries, created_at);
    let prompt = build_daily_dream_prompt(&packet);
    let paths = DailyDreamPaths::for_date(&date);

    std::fs::create_dir_all(&paths.dir).map_err(|error| error.to_string())?;
    write_json(&paths.packet, &packet)?;
    write_text(&paths.prompt, &prompt)?;

    let model_client = crate::model_client::ModelClient::new(config);
    let (raw_text, model_name, call_duration_ms) =
        model_client.call_consolidation_model_from(&prompt, "daily_dream")?;

    write_daily_dream_artifacts_with_raw_text(
        &paths,
        packet,
        raw_text,
        Some(model_name),
        Some(call_duration_ms),
        created_at,
    )
}

pub fn build_daily_dream_packet(
    date: &str,
    mut entries: Vec<DailyDreamSourceEntry>,
    created_at: i64,
) -> DailyDreamPacket {
    entries.sort_by(|a, b| {
        a.created_at
            .cmp(&b.created_at)
            .then(a.source_ref.cmp(&b.source_ref))
    });
    entries.truncate(MAX_DAILY_DREAM_SOURCES);

    let mut source_refs = Vec::new();
    let mut total_line_count = 0;
    let mut total_char_count = 0;
    for entry in &mut entries {
        entry.body = take_char_prefix(&entry.body, MAX_SOURCE_BODY_CHARS);
        entry.line_count = entry.body.lines().count();
        entry.char_count = entry.body.chars().count();
        total_line_count += entry.line_count;
        total_char_count += entry.char_count;
        push_ref(&mut source_refs, entry.source_ref.clone());
        for source_ref in &entry.source_refs {
            push_ref(&mut source_refs, source_ref.clone());
        }
    }

    DailyDreamPacket {
        packet_id: format!("daily_dream_packet_{}_{}", date, created_at),
        date: date.to_string(),
        created_at,
        source_refs,
        entries,
        total_line_count,
        total_char_count,
    }
}

pub fn build_daily_dream_prompt(packet: &DailyDreamPacket) -> String {
    let source_refs_json =
        serde_json::to_string_pretty(&packet.source_refs).unwrap_or_else(|_| "[]".to_string());
    let entries = packet
        .entries
        .iter()
        .map(|entry| {
            format!(
                "SOURCE_REF: {}\nSOURCE_KIND: {:?}\nCREATED_AT: {}\nUPDATED_AT: {}\nTITLE: {}\nSOURCE_REFS: {}\nBODY:\n{}\n",
                entry.source_ref,
                entry.source_kind,
                entry.created_at,
                entry
                    .updated_at
                    .map(|value| value.to_string())
                    .unwrap_or_else(|| "none".to_string()),
                entry.title,
                serde_json::to_string(&entry.source_refs).unwrap_or_else(|_| "[]".to_string()),
                entry.body
            )
        })
        .collect::<Vec<_>>()
        .join("\n---\n");

    format!(
        r#"You are writing Cozmio's Daily Dream for {date}.

This role is daily reflection only. You are not the observer/runtime agent, not the consolidation agent, and not the compaction agent.
You do not directly modify stable guides or compact guides. Your output is a review artifact for later reference.

Use only the source facts below. Write a natural-language daily review in Markdown.

Rules:
- Cite source refs inline where they matter.
- Keep uncertainty visible when a source fact is thin or missing.
- Do not create backend JSON, schemas, lifecycle fields, memory writes, embedding instructions, or run-guide updates.
- Do not claim that this artifact has been reviewed or promoted by the user.
- The artifact will be stored as pending_review for later user review.

Packet facts:
- packet_id: {packet_id}
- created_at: {created_at}
- source_count: {source_count}
- total_line_count: {total_line_count}
- total_char_count: {total_char_count}

Available source refs:
{source_refs_json}

Source facts:
{entries}
"#,
        date = packet.date,
        packet_id = packet.packet_id,
        created_at = packet.created_at,
        source_count = packet.entries.len(),
        total_line_count = packet.total_line_count,
        total_char_count = packet.total_char_count,
    )
}

pub fn write_daily_dream_artifacts_with_raw_text(
    paths: &DailyDreamPaths,
    packet: DailyDreamPacket,
    raw_text: String,
    model_name: Option<String>,
    call_duration_ms: Option<u64>,
    created_at: i64,
) -> Result<DailyDreamGenerationResult, String> {
    std::fs::create_dir_all(&paths.dir).map_err(|error| error.to_string())?;
    write_json(&paths.packet, &packet)?;
    write_text(&paths.prompt, &build_daily_dream_prompt(&packet))?;

    let artifact = DailyDreamArtifact {
        artifact_id: format!("daily_dream_{}_{}", packet.date, created_at),
        date: packet.date.clone(),
        body: raw_text,
        source_refs: packet.source_refs.clone(),
        lifecycle: DailyDreamLifecycle::PendingReview,
        created_at,
    };
    write_text(&paths.artifact, &artifact.body)?;

    let meta = DailyDreamMeta {
        artifact_id: artifact.artifact_id.clone(),
        packet_id: packet.packet_id.clone(),
        date: packet.date.clone(),
        lifecycle: DailyDreamLifecycle::PendingReview,
        source_refs: packet.source_refs.clone(),
        packet_path: paths.packet.display().to_string(),
        prompt_path: paths.prompt.display().to_string(),
        artifact_path: paths.artifact.display().to_string(),
        meta_path: paths.meta.display().to_string(),
        model_name,
        call_duration_ms,
        created_at,
    };
    write_json(&paths.meta, &meta)?;

    Ok(DailyDreamGenerationResult {
        packet,
        artifact,
        meta,
    })
}

#[derive(Debug, Clone, PartialEq, Eq)]
pub struct DailyDreamPaths {
    pub dir: PathBuf,
    pub packet: PathBuf,
    pub prompt: PathBuf,
    pub artifact: PathBuf,
    pub meta: PathBuf,
}

impl DailyDreamPaths {
    pub fn for_date(date: &str) -> Self {
        Self::from_base_dir(daily_dream_dir().join(date))
    }

    pub fn from_base_dir(dir: PathBuf) -> Self {
        Self {
            packet: dir.join("dream_packet.json"),
            prompt: dir.join("dream_prompt.md"),
            artifact: dir.join("dream.md"),
            meta: dir.join("dream.meta.json"),
            dir,
        }
    }
}

fn collect_daily_dream_sources(
    state: tauri::State<'_, crate::commands::AppState>,
    date: &str,
) -> Result<Vec<DailyDreamSourceEntry>, String> {
    let (start_at, end_at) = local_date_bounds(date)?;
    let mut entries = Vec::new();

    for session in crate::commands::list_executor_sessions(state.clone(), Some(100))? {
        let updated_at = session
            .updated_at
            .or(session.started_at)
            .unwrap_or_default();
        if updated_at < start_at || updated_at >= end_at {
            continue;
        }
        let events =
            crate::commands::list_executor_events(state.clone(), session.cozmio_session_id.clone())
                .unwrap_or_default();
        let episode = crate::archive::legacy_executor_layer::session_episode::build_session_episode(
            &session, &events,
        );
        let mut body = vec![
            episode.evidence_summary.clone(),
            episode.actions_summary.clone(),
        ];
        if let Some(result) = &episode.result_summary {
            body.push(result.clone());
        }
        if let Some(failure) = &episode.failure_summary {
            body.push(failure.clone());
        }
        entries.push(DailyDreamSourceEntry {
            source_ref: format!("daily_dream:executor_session:{}", session.cozmio_session_id),
            source_kind: DailyDreamSourceKind::ExecutorSession,
            created_at: session.started_at.unwrap_or(updated_at),
            updated_at: Some(updated_at),
            title: episode.title,
            body: body.join("\n"),
            source_refs: episode.source_refs,
            line_count: 0,
            char_count: 0,
        });
    }

    entries.extend(collect_feedback_sources(start_at, end_at)?);
    Ok(entries)
}

fn collect_feedback_sources(
    start_at: i64,
    end_at: i64,
) -> Result<Vec<DailyDreamSourceEntry>, String> {
    let db = crate::memory_consolidation::open_memory_db()?;
    let store = AgentMemoryStore::new(&db);
    let sources = store
        .recent_experience_sources(100)
        .map_err(|error| error.to_string())?;
    let mut entries = Vec::new();
    for source in sources {
        let created_at = parse_timestamp_or_zero(source.timestamp.as_deref());
        if created_at < start_at || created_at >= end_at {
            continue;
        }
        if !source.event_kind.contains("feedback") {
            continue;
        }
        let mut refs = vec![source.source_ref.clone()];
        if let Some(trace_id) = &source.trace_id {
            push_ref(&mut refs, format!("trace:{trace_id}"));
        }
        if let Some(session_id) = &source.session_id {
            push_ref(&mut refs, format!("session:{session_id}"));
        }
        if let Some(raw_ref) = &source.raw_ref {
            push_ref(&mut refs, raw_ref.clone());
        }
        for artifact_ref in parse_string_array(&source.artifact_refs_json) {
            push_ref(&mut refs, artifact_ref);
        }
        entries.push(DailyDreamSourceEntry {
            source_ref: format!("daily_dream:experience:{}", source.source_ref),
            source_kind: DailyDreamSourceKind::FeedbackRecord,
            created_at,
            updated_at: None,
            title: format!("experience event {}", source.event_kind),
            body: source.factual_text,
            source_refs: refs,
            line_count: 0,
            char_count: 0,
        });
    }
    Ok(entries)
}

fn daily_dream_dir() -> PathBuf {
    dirs::data_local_dir()
        .unwrap_or_else(|| PathBuf::from("."))
        .join("cozmio")
        .join("daily_dream")
}

fn write_json<T: Serialize>(path: &Path, value: &T) -> Result<(), String> {
    let body = serde_json::to_string_pretty(value).map_err(|error| error.to_string())?;
    write_text(path, &body)
}

fn write_text(path: &Path, body: &str) -> Result<(), String> {
    if let Some(parent) = path.parent() {
        std::fs::create_dir_all(parent).map_err(|error| error.to_string())?;
    }
    std::fs::write(path, body).map_err(|error| error.to_string())
}

fn parse_string_array(value: &str) -> Vec<String> {
    serde_json::from_str::<Vec<String>>(value).unwrap_or_default()
}

fn push_ref(refs: &mut Vec<String>, value: String) {
    let value = value.trim().to_string();
    if value.is_empty() || refs.contains(&value) {
        return;
    }
    refs.push(value);
}

fn take_char_prefix(value: &str, max_chars: usize) -> String {
    value.chars().take(max_chars).collect()
}

fn today_local_date() -> String {
    chrono::Local::now().format("%Y-%m-%d").to_string()
}

fn now_unix() -> i64 {
    chrono::Utc::now().timestamp()
}

fn local_date_bounds(date: &str) -> Result<(i64, i64), String> {
    let date = chrono::NaiveDate::parse_from_str(date, "%Y-%m-%d")
        .map_err(|error| format!("invalid date {date}: {error}"))?;
    let start = date
        .and_hms_opt(0, 0, 0)
        .ok_or_else(|| format!("invalid date start {date}"))?
        .and_local_timezone(chrono::Local)
        .single()
        .ok_or_else(|| format!("ambiguous local date start {date}"))?;
    let end = start + chrono::Duration::days(1);
    Ok((start.timestamp(), end.timestamp()))
}

fn parse_timestamp_or_zero(value: Option<&str>) -> i64 {
    let Some(value) = value else {
        return 0;
    };
    chrono::DateTime::parse_from_rfc3339(value)
        .map(|timestamp| timestamp.timestamp())
        .unwrap_or_default()
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn daily_dream_packet_sorts_counts_and_cites_fact_sources() {
        let packet = build_daily_dream_packet(
            "2026-05-11",
            vec![
                source_entry("source:b", 20, "Second body", vec!["trace:2"]),
                source_entry("source:a", 10, "First\nbody", vec!["trace:1"]),
            ],
            30,
        );

        assert_eq!(packet.entries[0].source_ref, "source:a");
        assert_eq!(packet.entries[1].source_ref, "source:b");
        assert_eq!(packet.total_line_count, 3);
        assert_eq!(
            packet.source_refs,
            vec!["source:a", "trace:1", "source:b", "trace:2"]
        );
    }

    #[test]
    fn daily_dream_prompt_asks_for_natural_markdown_not_backend_schema() {
        let packet = build_daily_dream_packet(
            "2026-05-11",
            vec![source_entry("source:a", 10, "Fact body", vec!["trace:1"])],
            30,
        );
        let prompt = build_daily_dream_prompt(&packet);

        assert!(prompt.contains("natural-language daily review in Markdown"));
        assert!(prompt.contains("Cite source refs"));
        assert!(prompt.contains("Do not create backend JSON"));
        assert!(prompt.contains("pending_review"));
        assert!(!prompt.contains("Return JSON"));
    }

    #[test]
    fn daily_dream_writer_preserves_raw_text_as_pending_review() {
        let temp = tempfile::tempdir().unwrap();
        let paths = DailyDreamPaths::from_base_dir(temp.path().join("2026-05-11"));
        let packet = build_daily_dream_packet(
            "2026-05-11",
            vec![source_entry("source:a", 10, "Fact body", vec!["trace:1"])],
            30,
        );
        let raw_text = "# Daily review\n\nModel wrote this freely.".to_string();

        let result = write_daily_dream_artifacts_with_raw_text(
            &paths,
            packet,
            raw_text.clone(),
            Some("text-model".to_string()),
            Some(42),
            40,
        )
        .unwrap();

        assert_eq!(std::fs::read_to_string(&paths.artifact).unwrap(), raw_text);
        assert_eq!(
            result.artifact.lifecycle,
            DailyDreamLifecycle::PendingReview
        );
        assert_eq!(result.meta.lifecycle, DailyDreamLifecycle::PendingReview);
        assert!(paths.packet.exists());
        assert!(paths.prompt.exists());
        assert!(paths.meta.exists());
    }

    fn source_entry(
        source_ref: &str,
        created_at: i64,
        body: &str,
        source_refs: Vec<&str>,
    ) -> DailyDreamSourceEntry {
        DailyDreamSourceEntry {
            source_ref: source_ref.to_string(),
            source_kind: DailyDreamSourceKind::ExperienceFact,
            created_at,
            updated_at: None,
            title: source_ref.to_string(),
            body: body.to_string(),
            source_refs: source_refs.into_iter().map(str::to_string).collect(),
            line_count: 0,
            char_count: 0,
        }
    }
}
