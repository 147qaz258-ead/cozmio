use chrono::Utc;
use cozmio_memory::{EvidenceEnvelope, MemoryEvent, MemoryEventsStore, SourceType};
use serde::{Deserialize, Serialize};
use serde_json::Value;
use std::path::{Path, PathBuf};

const MAX_SOURCE_TEXT_CHARS: usize = 4000;

#[derive(Debug, Clone, Serialize, Deserialize, PartialEq, Eq)]
pub struct BuiltInSourceImportResult {
    pub source_type: String,
    pub source_ref: String,
    pub event_id: i64,
    pub raw_chars: usize,
    pub stored_chars: usize,
    pub content_hash: String,
}

#[derive(Debug, Clone, Serialize, Deserialize, PartialEq, Eq)]
pub struct LinkSourceInput {
    pub url: String,
    pub title: Option<String>,
    pub excerpt: Option<String>,
}

#[derive(Debug, Clone, Serialize, Deserialize, PartialEq, Eq)]
pub struct CommandOutputSourceInput {
    pub command: String,
    pub exit_code: Option<i32>,
    pub output: String,
    pub trace_id: Option<String>,
}

#[tauri::command]
pub fn import_file_path_to_memory(
    path: String,
    max_chars: Option<usize>,
) -> Result<BuiltInSourceImportResult, String> {
    let db = crate::memory_consolidation::open_memory_db()
        .map_err(|error| format!("failed to open memory DB: {error}"))?;
    import_file_path_to_memory_with_db(&db, &path, max_chars)
}

#[tauri::command]
pub fn import_agent_transcript_file_to_memory(
    path: String,
    max_chars: Option<usize>,
) -> Result<BuiltInSourceImportResult, String> {
    let db = crate::memory_consolidation::open_memory_db()
        .map_err(|error| format!("failed to open memory DB: {error}"))?;
    import_agent_transcript_file_to_memory_with_db(&db, &path, max_chars)
}

#[tauri::command]
pub fn record_link_to_memory(input: LinkSourceInput) -> Result<BuiltInSourceImportResult, String> {
    let db = crate::memory_consolidation::open_memory_db()
        .map_err(|error| format!("failed to open memory DB: {error}"))?;
    record_link_to_memory_with_db(&db, input)
}

#[tauri::command]
pub fn record_command_output_to_memory(
    input: CommandOutputSourceInput,
) -> Result<BuiltInSourceImportResult, String> {
    let db = crate::memory_consolidation::open_memory_db()
        .map_err(|error| format!("failed to open memory DB: {error}"))?;
    record_command_output_to_memory_with_db(&db, input)
}

#[tauri::command]
pub fn import_app_log_to_memory(
    path: Option<String>,
    limit: Option<usize>,
) -> Result<Vec<BuiltInSourceImportResult>, String> {
    let db = crate::memory_consolidation::open_memory_db()
        .map_err(|error| format!("failed to open memory DB: {error}"))?;
    import_app_log_to_memory_with_db(&db, path.as_deref(), limit.unwrap_or(100))
}

fn import_app_log_to_memory_with_db(
    db: &cozmio_memory::Database,
    path: Option<&str>,
    limit: usize,
) -> Result<Vec<BuiltInSourceImportResult>, String> {
    let path = match path.map(str::trim).filter(|value| !value.is_empty()) {
        Some(path) => normalize_existing_file_path(path)?,
        None => default_action_log_path(),
    };
    if !path.exists() {
        return Ok(Vec::new());
    }
    let raw = std::fs::read_to_string(&path)
        .map_err(|error| format!("failed to read app log {}: {error}", path.display()))?;
    let mut results = Vec::new();
    for (index, line) in raw.lines().enumerate().take(limit.clamp(1, 500)) {
        let line = line.trim();
        if line.is_empty() {
            continue;
        }
        let value: Value = serde_json::from_str(line)
            .map_err(|error| format!("app log line {} JSON parse failed: {error}", index + 1))?;
        let timestamp = timestamp_from_json(&value).unwrap_or_else(|| Utc::now().to_rfc3339());
        let source_ref = format!("app_log:{}#{}", path.display(), index + 1);
        let mut metadata = vec![
            ("file_path".to_string(), path.display().to_string()),
            ("line".to_string(), (index + 1).to_string()),
        ];
        for key in [
            "trace_id",
            "session_id",
            "request_source",
            "http_status",
            "model_name",
            "system_action",
            "status_label",
        ] {
            if let Some(value) = mechanical_json_value(&value, key) {
                metadata.push((key.to_string(), value));
            }
        }
        let result = import_raw_fact_with_db(
            db,
            SourceType::AppLog,
            source_ref,
            path.display().to_string(),
            line.to_string(),
            metadata,
            Some(MAX_SOURCE_TEXT_CHARS),
        )?;
        let event_id = result.event_id;
        override_event_timestamp(db, event_id, &timestamp)?;
        results.push(result);
    }
    Ok(results)
}

fn import_file_path_to_memory_with_db(
    db: &cozmio_memory::Database,
    path: &str,
    max_chars: Option<usize>,
) -> Result<BuiltInSourceImportResult, String> {
    let path = normalize_existing_file_path(path)?;
    let raw = std::fs::read_to_string(&path)
        .map_err(|error| format!("failed to read file {}: {error}", path.display()))?;
    let source_ref = format!("file:{}", path.display());
    import_raw_fact_with_db(
        db,
        SourceType::File,
        source_ref,
        path.display().to_string(),
        raw,
        vec![("file_path".to_string(), path.display().to_string())],
        max_chars,
    )
}

fn default_action_log_path() -> PathBuf {
    dirs::data_local_dir()
        .unwrap_or_else(|| PathBuf::from("."))
        .join("cozmio")
        .join("action_log.jsonl")
}

fn timestamp_from_json(value: &Value) -> Option<String> {
    if let Some(text) = value.get("timestamp").and_then(Value::as_str) {
        return Some(text.to_string());
    }
    if let Some(ts) = value.get("timestamp").and_then(Value::as_i64) {
        return chrono::DateTime::from_timestamp(ts, 0).map(|dt| dt.to_rfc3339());
    }
    None
}

fn mechanical_json_value(value: &Value, key: &str) -> Option<String> {
    value.get(key).and_then(|field| {
        if let Some(text) = field.as_str() {
            let text = text.trim();
            if text.is_empty() {
                None
            } else {
                Some(text.to_string())
            }
        } else if field.is_number() || field.is_boolean() {
            Some(field.to_string())
        } else {
            None
        }
    })
}

fn override_event_timestamp(
    db: &cozmio_memory::Database,
    event_id: i64,
    timestamp: &str,
) -> Result<(), String> {
    let conn = db.conn.lock().map_err(|error| error.to_string())?;
    conn.execute(
        "UPDATE memory_events SET timestamp = ?1 WHERE id = ?2",
        rusqlite::params![timestamp, event_id],
    )
    .map_err(|error| error.to_string())?;
    Ok(())
}

fn import_agent_transcript_file_to_memory_with_db(
    db: &cozmio_memory::Database,
    path: &str,
    max_chars: Option<usize>,
) -> Result<BuiltInSourceImportResult, String> {
    let path = normalize_existing_file_path(path)?;
    let raw = std::fs::read_to_string(&path).map_err(|error| {
        format!(
            "failed to read agent transcript file {}: {error}",
            path.display()
        )
    })?;
    let source_ref = format!("agent_transcript:{}", path.display());
    import_raw_fact_with_db(
        db,
        SourceType::AgentTranscript,
        source_ref,
        path.display().to_string(),
        raw,
        vec![("file_path".to_string(), path.display().to_string())],
        max_chars,
    )
}

fn record_link_to_memory_with_db(
    db: &cozmio_memory::Database,
    input: LinkSourceInput,
) -> Result<BuiltInSourceImportResult, String> {
    let url = input.url.trim();
    if url.is_empty() {
        return Err("url must be non-empty".to_string());
    }
    let mut raw = format!("url={url}");
    if let Some(title) = input
        .title
        .as_deref()
        .map(str::trim)
        .filter(|v| !v.is_empty())
    {
        raw.push_str(&format!("\ntitle={title}"));
    }
    if let Some(excerpt) = input
        .excerpt
        .as_deref()
        .map(str::trim)
        .filter(|v| !v.is_empty())
    {
        raw.push_str(&format!("\nexcerpt={excerpt}"));
    }
    import_raw_fact_with_db(
        db,
        SourceType::Link,
        format!("link:{url}"),
        url.to_string(),
        raw,
        vec![("url".to_string(), url.to_string())],
        None,
    )
}

fn record_command_output_to_memory_with_db(
    db: &cozmio_memory::Database,
    input: CommandOutputSourceInput,
) -> Result<BuiltInSourceImportResult, String> {
    let command = input.command.trim();
    if command.is_empty() {
        return Err("command must be non-empty".to_string());
    }
    let mut raw = format!("command={command}");
    if let Some(exit_code) = input.exit_code {
        raw.push_str(&format!("\nexit_code={exit_code}"));
    }
    raw.push_str(&format!("\noutput={}", input.output));
    let mut metadata = vec![("command".to_string(), command.to_string())];
    if let Some(exit_code) = input.exit_code {
        metadata.push(("exit_code".to_string(), exit_code.to_string()));
    }
    if let Some(trace_id) = input
        .trace_id
        .as_deref()
        .map(str::trim)
        .filter(|v| !v.is_empty())
    {
        metadata.push(("trace_id".to_string(), trace_id.to_string()));
    }
    import_raw_fact_with_db(
        db,
        SourceType::CommandOutput,
        format!("command_output:{}", sha256::digest(command)),
        String::new(),
        raw,
        metadata,
        None,
    )
}

fn import_raw_fact_with_db(
    db: &cozmio_memory::Database,
    source_type: SourceType,
    source_ref: String,
    storage_path: String,
    raw_text: String,
    metadata: Vec<(String, String)>,
    max_chars: Option<usize>,
) -> Result<BuiltInSourceImportResult, String> {
    let raw_chars = raw_text.chars().count();
    let limit = max_chars
        .unwrap_or(MAX_SOURCE_TEXT_CHARS)
        .clamp(1, MAX_SOURCE_TEXT_CHARS);
    let raw_excerpt = clip_chars(&raw_text, limit);
    let content_hash = format!("sha256:{}", sha256::digest(&raw_text));
    let captured_at = Utc::now().to_rfc3339();
    let evidence_id = format!(
        "{}:{}",
        source_type.as_str(),
        sha256::digest(format!("{source_ref}:{content_hash}"))
    );
    let mut envelope = EvidenceEnvelope::new(
        evidence_id,
        source_type,
        source_ref.clone(),
        raw_excerpt.clone(),
        storage_path,
        content_hash.clone(),
        "built_in_source_adapter",
    )
    .with_captured_at(captured_at.clone());
    for (key, value) in metadata {
        envelope
            .insert_metadata(key, value)
            .map_err(|error| error.to_string())?;
    }
    envelope.validate().map_err(|error| error.to_string())?;

    let event = evidence_envelope_to_memory_event(&envelope);
    let event_id = MemoryEventsStore::new(db)
        .insert(&event)
        .map_err(|error| error.to_string())?;
    Ok(BuiltInSourceImportResult {
        source_type: source_type.as_str().to_string(),
        source_ref,
        event_id,
        raw_chars,
        stored_chars: raw_excerpt.chars().count(),
        content_hash,
    })
}

fn evidence_envelope_to_memory_event(envelope: &EvidenceEnvelope) -> MemoryEvent {
    MemoryEvent {
        id: None,
        timestamp: envelope.captured_at.clone(),
        source: envelope.source_type.as_str().to_string(),
        window_title: None,
        content: format_evidence_fact(envelope),
        raw_ref: Some(envelope.source_ref.clone()),
        embedding: None,
        thread_id: None,
        evidence_source: envelope.provenance.clone(),
    }
}

fn format_evidence_fact(envelope: &EvidenceEnvelope) -> String {
    let metadata = if envelope.mechanical_metadata.is_empty() {
        String::new()
    } else {
        let joined = envelope
            .mechanical_metadata
            .iter()
            .map(|(key, value)| format!("{key}=\"{}\"", one_line(value)))
            .collect::<Vec<_>>()
            .join(", ");
        format!(", metadata=[{joined}]")
    };
    format!(
        "factual_source: source_type={}, source_ref=\"{}\", captured_at={}, content_hash={}, raw_excerpt=\"{}\"{}",
        envelope.source_type.as_str(),
        one_line(&envelope.source_ref),
        envelope.captured_at,
        envelope.content_hash,
        one_line(&envelope.raw_excerpt),
        metadata
    )
}

fn normalize_existing_file_path(path: &str) -> Result<PathBuf, String> {
    let path = Path::new(path.trim());
    if path.as_os_str().is_empty() {
        return Err("path must be non-empty".to_string());
    }
    let canonical = path
        .canonicalize()
        .map_err(|error| format!("failed to resolve path {}: {error}", path.display()))?;
    if !canonical.is_file() {
        return Err(format!("path is not a file: {}", canonical.display()));
    }
    Ok(canonical)
}

fn clip_chars(value: &str, max_chars: usize) -> String {
    let clipped = value.chars().take(max_chars).collect::<String>();
    if value.chars().count() > max_chars {
        format!("{clipped}...")
    } else {
        clipped
    }
}

fn one_line(value: &str) -> String {
    value.replace('\r', " ").replace('\n', " ")
}

#[cfg(test)]
mod tests {
    use super::*;
    use cozmio_memory::{run_migrations, Database, MemoryEventsStore};

    fn temp_db(name: &str) -> Database {
        let path = std::env::temp_dir().join(format!(
            "cozmio_builtin_source_adapter_{}_{}_{}.db",
            name,
            std::process::id(),
            Utc::now().timestamp_nanos_opt().unwrap_or_default()
        ));
        let _ = std::fs::remove_file(&path);
        let db = Database::new(&path).unwrap();
        run_migrations(&db).unwrap();
        db
    }

    #[test]
    fn records_command_output_as_factual_memory_event() {
        let db = temp_db("command");
        let result = record_command_output_to_memory_with_db(
            &db,
            CommandOutputSourceInput {
                command: "cargo test -p cozmio".to_string(),
                exit_code: Some(0),
                output: "test result: ok".to_string(),
                trace_id: Some("trace-1".to_string()),
            },
        )
        .unwrap();

        let saved = MemoryEventsStore::new(&db)
            .get_by_id(result.event_id)
            .unwrap()
            .unwrap();
        assert_eq!(saved.source, "command_output");
        assert_eq!(saved.evidence_source, "built_in_source_adapter");
        assert!(saved.content.contains("command=\"cargo test -p cozmio\""));
        assert!(saved.content.contains("exit_code=\"0\""));
        assert!(!saved.content.contains("relevant"));
    }

    #[test]
    fn records_link_as_factual_memory_event() {
        let db = temp_db("link");
        let result = record_link_to_memory_with_db(
            &db,
            LinkSourceInput {
                url: "https://example.test/doc".to_string(),
                title: Some("Reference".to_string()),
                excerpt: Some("factual excerpt".to_string()),
            },
        )
        .unwrap();

        let saved = MemoryEventsStore::new(&db)
            .get_by_id(result.event_id)
            .unwrap()
            .unwrap();
        assert_eq!(saved.source, "link");
        assert_eq!(
            saved.raw_ref.as_deref(),
            Some("link:https://example.test/doc")
        );
        assert!(saved.content.contains("factual excerpt"));
    }

    #[test]
    fn imports_file_as_factual_memory_event() {
        let db = temp_db("file");
        let path = std::env::temp_dir().join(format!(
            "cozmio_builtin_source_file_{}_{}.txt",
            std::process::id(),
            Utc::now().timestamp_nanos_opt().unwrap_or_default()
        ));
        std::fs::write(&path, "file factual content").unwrap();

        let result =
            import_file_path_to_memory_with_db(&db, path.to_str().unwrap(), Some(100)).unwrap();
        let saved = MemoryEventsStore::new(&db)
            .get_by_id(result.event_id)
            .unwrap()
            .unwrap();

        assert_eq!(saved.source, "file");
        assert!(saved.content.contains("file factual content"));
        assert!(saved.raw_ref.unwrap().starts_with("file:"));
    }

    #[test]
    fn imports_agent_transcript_as_factual_memory_event() {
        let db = temp_db("transcript");
        let path = std::env::temp_dir().join(format!(
            "cozmio_agent_transcript_{}_{}.jsonl",
            std::process::id(),
            Utc::now().timestamp_nanos_opt().unwrap_or_default()
        ));
        std::fs::write(
            &path,
            "{\"role\":\"assistant\",\"content\":\"transcript fact\"}\n",
        )
        .unwrap();

        let result =
            import_agent_transcript_file_to_memory_with_db(&db, path.to_str().unwrap(), Some(200))
                .unwrap();
        let saved = MemoryEventsStore::new(&db)
            .get_by_id(result.event_id)
            .unwrap()
            .unwrap();

        assert_eq!(saved.source, "agent_transcript");
        assert!(saved.content.contains("transcript fact"));
        assert!(saved.raw_ref.unwrap().starts_with("agent_transcript:"));
    }

    #[test]
    fn imports_app_log_jsonl_as_factual_memory_events() {
        let db = temp_db("app_log");
        let path = std::env::temp_dir().join(format!(
            "cozmio_action_log_{}_{}.jsonl",
            std::process::id(),
            Utc::now().timestamp_nanos_opt().unwrap_or_default()
        ));
        let line = serde_json::json!({
            "timestamp": 1770000000,
            "trace_id": "trace-app-log",
            "session_id": "session-1",
            "window_title": "Settings - cozmio",
            "system_action": "error",
            "request_source": "main_loop",
            "http_status": 500,
            "error_text": "transport failed"
        });
        std::fs::write(&path, format!("{line}\n")).unwrap();

        let results =
            import_app_log_to_memory_with_db(&db, Some(path.to_str().unwrap()), 10).unwrap();

        assert_eq!(results.len(), 1);
        let saved = MemoryEventsStore::new(&db)
            .get_by_id(results[0].event_id)
            .unwrap()
            .unwrap();
        assert_eq!(saved.source, "app_log");
        assert_eq!(saved.evidence_source, "built_in_source_adapter");
        assert!(saved.content.contains("trace_id=\"trace-app-log\""));
        assert!(saved.content.contains("http_status=\"500\""));
        assert!(!saved.content.contains("task_stage"));
    }
}
