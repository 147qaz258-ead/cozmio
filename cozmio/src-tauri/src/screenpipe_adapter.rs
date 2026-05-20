use chrono::Utc;
use cozmio_memory::{MemoryEvent, MemoryEventsStore};
use serde::{Deserialize, Serialize};
use serde_json::Value;

const MAX_SCREENPIPE_LIMIT: usize = 50;
const MAX_SCREENPIPE_TEXT_CHARS: usize = 1200;
const SCREENPIPE_HEALTH_TIMEOUT_SECS: u64 = 2;

#[derive(Debug, Clone, Serialize, Deserialize, PartialEq, Eq)]
pub struct ScreenpipeImportResult {
    pub base_url: String,
    pub content_type: String,
    pub query: Option<String>,
    pub app_name: Option<String>,
    pub window_name: Option<String>,
    pub start_time: Option<String>,
    pub end_time: Option<String>,
    pub requested_limit: usize,
    pub fetched: usize,
    pub imported: usize,
    pub skipped: usize,
    pub errors: Vec<String>,
}

#[derive(Debug, Clone, Serialize, Deserialize, PartialEq, Eq)]
pub struct ScreenpipeHealthResult {
    pub base_url: String,
    pub enabled: bool,
    pub available: bool,
    pub status_code: Option<u16>,
    pub error: Option<String>,
    pub checked_at: i64,
}

#[derive(Debug, Clone, Serialize, Deserialize, PartialEq, Eq)]
pub struct ScreenpipeIntegrationStatus {
    pub enabled: bool,
    pub base_url: String,
    pub default_content_type: String,
    pub default_import_limit: usize,
    pub max_import_limit: usize,
    pub api_key_configured: bool,
}

#[derive(Debug, Clone, Serialize, Deserialize, Default, PartialEq, Eq)]
pub struct ScreenpipeImportInput {
    pub base_url: Option<String>,
    pub query: Option<String>,
    pub content_type: Option<String>,
    pub limit: Option<usize>,
    pub app_name: Option<String>,
    pub window_name: Option<String>,
    pub start_time: Option<String>,
    pub end_time: Option<String>,
}

#[derive(Debug, Clone)]
struct ScreenpipeFactCandidate {
    content_type: String,
    timestamp: String,
    app_name: Option<String>,
    window_name: Option<String>,
    browser_url: Option<String>,
    text: String,
    raw_ref: Option<String>,
}

#[tauri::command]
pub fn import_screenpipe_search_to_memory(
    query: Option<String>,
    limit: Option<usize>,
    app_name: Option<String>,
    window_name: Option<String>,
    start_time: Option<String>,
    end_time: Option<String>,
    content_type: Option<String>,
    base_url: Option<String>,
) -> Result<ScreenpipeImportResult, String> {
    let db = crate::memory_consolidation::open_memory_db()
        .map_err(|error| format!("failed to open memory DB: {error}"))?;
    let input = ScreenpipeImportInput {
        base_url,
        query,
        content_type,
        limit,
        app_name,
        window_name,
        start_time,
        end_time,
    };
    import_screenpipe_search_to_memory_with_db(&db, input)
}

#[tauri::command]
pub fn check_screenpipe_health(base_url: Option<String>) -> ScreenpipeHealthResult {
    let settings = screenpipe_settings();
    let base_url = normalize_base_url(base_url.as_deref().unwrap_or(&settings.base_url));
    if !settings.enabled {
        return build_screenpipe_health_result(
            &base_url,
            false,
            None,
            Some("screenpipe_disabled_in_config".to_string()),
            Utc::now().timestamp(),
        );
    }
    check_screenpipe_health_with_base_url(&base_url, settings.enabled)
}

#[tauri::command]
pub fn get_screenpipe_integration_status() -> ScreenpipeIntegrationStatus {
    screenpipe_settings()
}

fn check_screenpipe_health_with_base_url(base_url: &str, enabled: bool) -> ScreenpipeHealthResult {
    let checked_at = Utc::now().timestamp();
    let client = match reqwest::blocking::Client::builder()
        .timeout(std::time::Duration::from_secs(
            SCREENPIPE_HEALTH_TIMEOUT_SECS,
        ))
        .build()
    {
        Ok(client) => client,
        Err(error) => {
            return build_screenpipe_health_result(
                base_url,
                enabled,
                None,
                Some(format!("screenpipe_health_client_build_failed:{error}")),
                checked_at,
            );
        }
    };

    let mut request = client.get(format!("{}/health", base_url.trim_end_matches('/')));
    if let Ok(token) = std::env::var("SCREENPIPE_API_KEY") {
        let token = token.trim();
        if !token.is_empty() {
            request = request.bearer_auth(token);
        }
    }

    match request.send() {
        Ok(response) => {
            let status_code = response.status().as_u16();
            let error = if response.status().is_success() {
                None
            } else {
                Some(format!("screenpipe_health_http_status:{status_code}"))
            };
            build_screenpipe_health_result(base_url, enabled, Some(status_code), error, checked_at)
        }
        Err(error) => build_screenpipe_health_result(
            base_url,
            enabled,
            None,
            Some(format!("screenpipe_health_request_failed:{error}")),
            checked_at,
        ),
    }
}

fn build_screenpipe_health_result(
    base_url: &str,
    enabled: bool,
    status_code: Option<u16>,
    error: Option<String>,
    checked_at: i64,
) -> ScreenpipeHealthResult {
    let available = enabled
        && error.is_none()
        && status_code
            .map(|status| (200..300).contains(&status))
            .unwrap_or(false);
    ScreenpipeHealthResult {
        base_url: normalize_base_url(base_url),
        enabled,
        available,
        status_code,
        error,
        checked_at,
    }
}

fn import_screenpipe_search_to_memory_with_db(
    db: &cozmio_memory::Database,
    input: ScreenpipeImportInput,
) -> Result<ScreenpipeImportResult, String> {
    let settings = screenpipe_settings();
    if !settings.enabled {
        return Err("screenpipe is disabled in config".to_string());
    }
    let limit = input
        .limit
        .unwrap_or(settings.default_import_limit)
        .clamp(1, MAX_SCREENPIPE_LIMIT);
    let base_url = normalize_base_url(input.base_url.as_deref().unwrap_or(&settings.base_url));
    let content_type = normalize_content_type(
        input
            .content_type
            .as_deref()
            .unwrap_or(&settings.default_content_type),
    );
    let request = normalize_import_input(ScreenpipeImportInput {
        base_url: Some(base_url.clone()),
        content_type: Some(content_type.clone()),
        limit: Some(limit),
        ..input
    });
    let value = fetch_screenpipe_search(&request)?;
    let candidates = extract_screenpipe_candidates(&value);
    let store = MemoryEventsStore::new(db);
    let mut imported = 0;
    let mut skipped = 0;
    let mut errors = Vec::new();

    for candidate in candidates.iter().take(limit) {
        if candidate.text.trim().is_empty() {
            skipped += 1;
            continue;
        }
        let event = screenpipe_candidate_to_memory_event(candidate);
        if screenpipe_event_already_imported(db, event.raw_ref.as_deref(), &event.content)? {
            skipped += 1;
            continue;
        }
        match store.insert(&event) {
            Ok(_) => imported += 1,
            Err(error) => errors.push(format!("insert_failed:{error}")),
        }
    }

    Ok(ScreenpipeImportResult {
        base_url,
        content_type,
        query: request.query,
        app_name: request.app_name,
        window_name: request.window_name,
        start_time: request.start_time,
        end_time: request.end_time,
        requested_limit: limit,
        fetched: candidates.len(),
        imported,
        skipped,
        errors,
    })
}

fn fetch_screenpipe_search(request_input: &ScreenpipeImportInput) -> Result<Value, String> {
    let base_url = normalize_base_url(request_input.base_url.as_deref().unwrap_or(""));
    let content_type =
        normalize_content_type(request_input.content_type.as_deref().unwrap_or("all"));
    let limit = request_input
        .limit
        .unwrap_or(20)
        .clamp(1, MAX_SCREENPIPE_LIMIT);
    let client = reqwest::blocking::Client::builder()
        .timeout(std::time::Duration::from_secs(8))
        .build()
        .map_err(|error| format!("screenpipe client build failed: {error}"))?;
    let mut request = client
        .get(format!("{}/search", base_url.trim_end_matches('/')))
        .query(&[("content_type", content_type), ("limit", limit.to_string())]);
    if let Some(query) = request_input
        .query
        .as_deref()
        .and_then(|value| non_empty(Some(value)))
    {
        request = request.query(&[("q", query.to_string())]);
    }
    if let Some(app_name) = request_input
        .app_name
        .as_deref()
        .and_then(|value| non_empty(Some(value)))
    {
        request = request.query(&[("app_name", app_name.to_string())]);
    }
    if let Some(window_name) = request_input
        .window_name
        .as_deref()
        .and_then(|value| non_empty(Some(value)))
    {
        request = request.query(&[("window_name", window_name.to_string())]);
    }
    if let Some(start_time) = request_input
        .start_time
        .as_deref()
        .and_then(|value| non_empty(Some(value)))
    {
        request = request.query(&[("start_time", start_time.to_string())]);
    }
    if let Some(end_time) = request_input
        .end_time
        .as_deref()
        .and_then(|value| non_empty(Some(value)))
    {
        request = request.query(&[("end_time", end_time.to_string())]);
    }
    if let Ok(token) = std::env::var("SCREENPIPE_API_KEY") {
        let token = token.trim();
        if !token.is_empty() {
            request = request.bearer_auth(token);
        }
    }
    let response = request
        .send()
        .map_err(|error| format!("screenpipe request failed: {error}"))?;
    let status = response.status();
    if !status.is_success() {
        return Err(format!("screenpipe returned HTTP {status}"));
    }
    response
        .json::<Value>()
        .map_err(|error| format!("screenpipe response JSON parse failed: {error}"))
}

fn screenpipe_settings() -> ScreenpipeIntegrationStatus {
    let config = crate::config::Config::load().unwrap_or_default();
    ScreenpipeIntegrationStatus {
        enabled: config.screenpipe_enabled,
        base_url: std::env::var("COZMIO_SCREENPIPE_BASE_URL")
            .ok()
            .map(|value| normalize_base_url(&value))
            .filter(|value| !value.is_empty())
            .unwrap_or_else(|| normalize_base_url(&config.screenpipe_base_url)),
        default_content_type: normalize_content_type(&config.screenpipe_content_type),
        default_import_limit: config
            .screenpipe_import_limit
            .clamp(1, MAX_SCREENPIPE_LIMIT),
        max_import_limit: MAX_SCREENPIPE_LIMIT,
        api_key_configured: std::env::var("SCREENPIPE_API_KEY")
            .ok()
            .map(|value| !value.trim().is_empty())
            .unwrap_or(false),
    }
}

fn normalize_base_url(value: &str) -> String {
    value.trim().trim_end_matches('/').to_string()
}

fn normalize_content_type(value: &str) -> String {
    non_empty(Some(value)).unwrap_or("all").to_string()
}

fn normalize_import_input(input: ScreenpipeImportInput) -> ScreenpipeImportInput {
    ScreenpipeImportInput {
        base_url: input.base_url.map(|value| normalize_base_url(&value)),
        query: clean_optional_string(input.query),
        content_type: input
            .content_type
            .map(|value| normalize_content_type(&value)),
        limit: input
            .limit
            .map(|limit| limit.clamp(1, MAX_SCREENPIPE_LIMIT)),
        app_name: clean_optional_string(input.app_name),
        window_name: clean_optional_string(input.window_name),
        start_time: clean_optional_string(input.start_time),
        end_time: clean_optional_string(input.end_time),
    }
}

fn clean_optional_string(value: Option<String>) -> Option<String> {
    value
        .map(|value| value.trim().to_string())
        .filter(|value| !value.is_empty())
}

fn _screenpipe_base_url_from_env_for_compat() -> String {
    std::env::var("COZMIO_SCREENPIPE_BASE_URL")
        .ok()
        .map(|value| value.trim().trim_end_matches('/').to_string())
        .filter(|value| !value.is_empty())
        .unwrap_or_else(|| "http://localhost:3030".to_string())
}

fn screenpipe_candidate_to_memory_event(candidate: &ScreenpipeFactCandidate) -> MemoryEvent {
    MemoryEvent {
        id: None,
        timestamp: candidate.timestamp.clone(),
        source: "screenpipe".to_string(),
        window_title: candidate
            .window_name
            .clone()
            .or_else(|| candidate.app_name.clone()),
        content: format_screenpipe_fact(candidate),
        raw_ref: candidate.raw_ref.clone(),
        embedding: None,
        thread_id: None,
        evidence_source: "screenpipe_adapter".to_string(),
    }
}

fn screenpipe_event_already_imported(
    db: &cozmio_memory::Database,
    raw_ref: Option<&str>,
    content: &str,
) -> Result<bool, String> {
    let conn = db.conn.lock().unwrap();
    if let Some(raw_ref) = raw_ref.and_then(|value| non_empty(Some(value))) {
        let count: i64 = conn
            .query_row(
                "SELECT COUNT(*) FROM memory_events WHERE source = 'screenpipe' AND raw_ref = ?1",
                rusqlite::params![raw_ref],
                |row| row.get(0),
            )
            .map_err(|error| format!("screenpipe duplicate raw_ref check failed: {error}"))?;
        if count > 0 {
            return Ok(true);
        }
    }
    let count: i64 = conn
        .query_row(
            "SELECT COUNT(*) FROM memory_events WHERE source = 'screenpipe' AND content = ?1",
            rusqlite::params![content],
            |row| row.get(0),
        )
        .map_err(|error| format!("screenpipe duplicate content check failed: {error}"))?;
    Ok(count > 0)
}

fn format_screenpipe_fact(candidate: &ScreenpipeFactCandidate) -> String {
    let mut parts = vec![
        format!("content_type={}", candidate.content_type),
        format!("timestamp={}", candidate.timestamp),
    ];
    if let Some(app_name) = non_empty(candidate.app_name.as_deref()) {
        parts.push(format!("app_name=\"{}\"", clip(app_name, 120)));
    }
    if let Some(window_name) = non_empty(candidate.window_name.as_deref()) {
        parts.push(format!("window_name=\"{}\"", clip(window_name, 160)));
    }
    if let Some(browser_url) = non_empty(candidate.browser_url.as_deref()) {
        parts.push(format!("browser_url=\"{}\"", clip(browser_url, 220)));
    }
    parts.push(format!(
        "text=\"{}\"",
        clip(&candidate.text, MAX_SCREENPIPE_TEXT_CHARS)
    ));
    format!("screenpipe_capture: {}", parts.join(", "))
}

fn extract_screenpipe_candidates(value: &Value) -> Vec<ScreenpipeFactCandidate> {
    let rows = if let Some(data) = value.get("data").and_then(Value::as_array) {
        data.clone()
    } else if let Some(data) = value.get("results").and_then(Value::as_array) {
        data.clone()
    } else if let Some(data) = value.as_array() {
        data.clone()
    } else {
        vec![value.clone()]
    };

    rows.iter()
        .filter_map(screenpipe_value_to_candidate)
        .collect::<Vec<_>>()
}

fn screenpipe_value_to_candidate(value: &Value) -> Option<ScreenpipeFactCandidate> {
    let content = value.get("content").unwrap_or(value);
    let text = first_string_by_keys(
        content,
        &["text", "transcription", "transcript", "ocr_text"],
    )
    .or_else(|| first_string_by_keys(value, &["text", "transcription", "transcript", "ocr_text"]))
    .unwrap_or_default();
    if text.trim().is_empty() {
        return None;
    }
    Some(ScreenpipeFactCandidate {
        content_type: first_string_by_keys(value, &["type", "content_type"])
            .unwrap_or_else(|| "unknown".to_string()),
        timestamp: first_string_by_keys(content, &["timestamp", "created_at", "start_time"])
            .or_else(|| first_string_by_keys(value, &["timestamp", "created_at", "start_time"]))
            .unwrap_or_else(|| Utc::now().to_rfc3339()),
        app_name: first_string_by_keys(content, &["app_name", "app", "application"])
            .or_else(|| first_string_by_keys(value, &["app_name", "app", "application"])),
        window_name: first_string_by_keys(content, &["window_name", "window", "title"])
            .or_else(|| first_string_by_keys(value, &["window_name", "window", "title"])),
        browser_url: first_string_by_keys(content, &["browser_url", "url"])
            .or_else(|| first_string_by_keys(value, &["browser_url", "url"])),
        raw_ref: first_string_by_keys(value, &["id", "frame_id", "file_path"])
            .or_else(|| first_string_by_keys(content, &["id", "frame_id", "file_path"]))
            .map(|id| format!("screenpipe:{id}")),
        text,
    })
}

fn first_string_by_keys(value: &Value, keys: &[&str]) -> Option<String> {
    for key in keys {
        if let Some(text) = value.get(*key).and_then(Value::as_str) {
            if let Some(text) = non_empty(Some(text)) {
                return Some(text.to_string());
            }
        }
    }
    None
}

fn non_empty(value: Option<&str>) -> Option<&str> {
    value.map(str::trim).filter(|value| !value.is_empty())
}

fn clip(value: &str, max_chars: usize) -> String {
    let mut clipped: String = value.chars().take(max_chars).collect();
    if value.chars().count() > max_chars {
        clipped.push_str("...");
    }
    clipped.replace('\n', " ")
}

#[cfg(test)]
mod tests {
    use super::*;
    use cozmio_memory::{run_migrations, Database};

    #[test]
    fn extracts_screenpipe_search_results_as_factual_candidates() {
        let value = serde_json::json!({
            "data": [
                {
                    "type": "OCR",
                    "content": {
                        "text": "terminal output says tests passed",
                        "app_name": "WindowsTerminal.exe",
                        "window_name": "cargo test",
                        "timestamp": "2026-05-20T00:00:00Z",
                        "browser_url": "https://example.test"
                    },
                    "id": "frame-1"
                }
            ]
        });

        let candidates = extract_screenpipe_candidates(&value);

        assert_eq!(candidates.len(), 1);
        assert_eq!(candidates[0].content_type, "OCR");
        assert_eq!(
            candidates[0].app_name.as_deref(),
            Some("WindowsTerminal.exe")
        );
        assert_eq!(candidates[0].raw_ref.as_deref(), Some("screenpipe:frame-1"));
        assert!(format_screenpipe_fact(&candidates[0]).contains("screenpipe_capture:"));
    }

    #[test]
    fn imported_screenpipe_candidate_enters_memory_events_as_source_fact() {
        let path = std::env::temp_dir().join(format!(
            "cozmio_screenpipe_adapter_{}.db",
            std::process::id()
        ));
        let _ = std::fs::remove_file(&path);
        let db = Database::new(&path).unwrap();
        run_migrations(&db).unwrap();
        let store = MemoryEventsStore::new(&db);
        let event = screenpipe_candidate_to_memory_event(&ScreenpipeFactCandidate {
            content_type: "OCR".to_string(),
            timestamp: "2026-05-20T00:00:00Z".to_string(),
            app_name: Some("Code.exe".to_string()),
            window_name: Some("main.rs".to_string()),
            browser_url: None,
            text: "screenpipe factual text".to_string(),
            raw_ref: Some("screenpipe:frame-2".to_string()),
        });

        let id = store.insert(&event).unwrap();
        let saved = store.get_by_id(id).unwrap().unwrap();

        assert_eq!(saved.source, "screenpipe");
        assert_eq!(saved.evidence_source, "screenpipe_adapter");
        assert!(saved.content.contains("screenpipe factual text"));
    }

    #[test]
    fn duplicate_screenpipe_raw_ref_is_detected_before_insert() {
        let path = std::env::temp_dir().join(format!(
            "cozmio_screenpipe_adapter_dedupe_{}.db",
            std::process::id()
        ));
        let _ = std::fs::remove_file(&path);
        let db = Database::new(&path).unwrap();
        run_migrations(&db).unwrap();
        let event = screenpipe_candidate_to_memory_event(&ScreenpipeFactCandidate {
            content_type: "OCR".to_string(),
            timestamp: "2026-05-20T00:00:00Z".to_string(),
            app_name: Some("Code.exe".to_string()),
            window_name: Some("main.rs".to_string()),
            browser_url: None,
            text: "screenpipe factual text".to_string(),
            raw_ref: Some("screenpipe:dedupe-frame".to_string()),
        });
        let store = MemoryEventsStore::new(&db);
        store.insert(&event).unwrap();

        let exists =
            screenpipe_event_already_imported(&db, event.raw_ref.as_deref(), &event.content)
                .unwrap();

        assert!(exists);
    }

    #[test]
    fn health_result_marks_success_status_available() {
        let result = build_screenpipe_health_result(
            "http://localhost:3030/",
            true,
            Some(200),
            None,
            1_768_867_200,
        );

        assert_eq!(result.base_url, "http://localhost:3030");
        assert!(result.enabled);
        assert!(result.available);
        assert_eq!(result.status_code, Some(200));
        assert_eq!(result.error, None);
        assert_eq!(result.checked_at, 1_768_867_200);
    }

    #[test]
    fn health_result_marks_non_success_status_unavailable() {
        let result = build_screenpipe_health_result(
            "http://localhost:3030",
            true,
            Some(503),
            Some("screenpipe_health_http_status:503".to_string()),
            1_768_867_201,
        );

        assert!(!result.available);
        assert_eq!(result.status_code, Some(503));
        assert_eq!(
            result.error.as_deref(),
            Some("screenpipe_health_http_status:503")
        );
    }

    #[test]
    fn health_result_marks_request_error_unavailable_without_status() {
        let result = build_screenpipe_health_result(
            "http://localhost:3030",
            true,
            None,
            Some("screenpipe_health_request_failed:timeout".to_string()),
            1_768_867_202,
        );

        assert!(!result.available);
        assert_eq!(result.status_code, None);
        assert_eq!(
            result.error.as_deref(),
            Some("screenpipe_health_request_failed:timeout")
        );
    }

    #[test]
    fn normalizes_screenpipe_import_filters_without_semantic_labels() {
        let input = normalize_import_input(ScreenpipeImportInput {
            base_url: Some(" http://localhost:3030/ ".to_string()),
            query: Some(" tests ".to_string()),
            content_type: Some(" ocr ".to_string()),
            limit: Some(999),
            app_name: Some(" Code.exe ".to_string()),
            window_name: Some(" main.rs ".to_string()),
            start_time: Some(" 2026-05-20T00:00:00Z ".to_string()),
            end_time: Some(" 2026-05-20T01:00:00Z ".to_string()),
        });

        assert_eq!(input.base_url.as_deref(), Some("http://localhost:3030"));
        assert_eq!(input.query.as_deref(), Some("tests"));
        assert_eq!(input.content_type.as_deref(), Some("ocr"));
        assert_eq!(input.limit, Some(MAX_SCREENPIPE_LIMIT));
        assert_eq!(input.app_name.as_deref(), Some("Code.exe"));
        assert_eq!(input.window_name.as_deref(), Some("main.rs"));
        assert_eq!(input.start_time.as_deref(), Some("2026-05-20T00:00:00Z"));
        assert_eq!(input.end_time.as_deref(), Some("2026-05-20T01:00:00Z"));
    }
}
