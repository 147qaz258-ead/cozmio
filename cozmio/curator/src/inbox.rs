//! Mechanical memory candidate source queue.
//!
//! Inbox items are not durable memory. They are small source artifacts that
//! Curator may read before deciding to write or abstain.

use std::path::{Path, PathBuf};

use serde::{Deserialize, Serialize};

use crate::agent_contract::paths::CuratorPaths;

#[derive(Debug, Clone, Copy, PartialEq, Eq, Serialize, Deserialize)]
#[serde(rename_all = "snake_case")]
pub enum InboxSourceKind {
    UserExplicitMemoryRequest,
    UserCorrectionOrApproval,
    RecallRunCompleted,
    ToolFailure,
    VerificationResult,
    WorldSliceAvailable,
}

impl InboxSourceKind {
    pub fn as_str(self) -> &'static str {
        match self {
            InboxSourceKind::UserExplicitMemoryRequest => "user_explicit_memory_request",
            InboxSourceKind::UserCorrectionOrApproval => "user_correction_or_approval",
            InboxSourceKind::RecallRunCompleted => "recall_run_completed",
            InboxSourceKind::ToolFailure => "tool_failure",
            InboxSourceKind::VerificationResult => "verification_result",
            InboxSourceKind::WorldSliceAvailable => "world_slice_available",
        }
    }
}

#[derive(Debug, Clone, Serialize, Deserialize)]
pub struct InboxItem {
    pub timestamp: String,
    pub source_kind: InboxSourceKind,
    pub raw_text: String,
    pub session_id: Option<String>,
    pub run_id: Option<String>,
    pub source_display_path: Option<String>,
    pub related_audit_path: Option<String>,
}

#[derive(Debug, Clone, PartialEq, Eq)]
pub struct InboxWriteResult {
    pub display_path: String,
    pub physical_path: PathBuf,
}

#[derive(Debug, Clone, Default)]
pub struct InboxItemMeta {
    pub session_id: Option<String>,
    pub run_id: Option<String>,
    pub source_display_path: Option<String>,
    pub related_audit_path: Option<String>,
}

#[derive(Debug, Clone, Serialize, Deserialize)]
struct InboxEmitterState {
    content_hash: String,
    emitted_at_unix_secs: i64,
}

pub fn inbox_dir(paths: &CuratorPaths) -> PathBuf {
    paths.memory_root.join("inbox")
}

pub fn inbox_display_dir() -> &'static str {
    "memory/inbox"
}

pub fn ensure_inbox_dir(paths: &CuratorPaths) -> std::io::Result<PathBuf> {
    let dir = inbox_dir(paths);
    std::fs::create_dir_all(&dir)?;
    Ok(dir)
}

fn emitter_state_dir(paths: &CuratorPaths) -> PathBuf {
    inbox_dir(paths).join(".emitters")
}

fn ensure_emitter_state_dir(paths: &CuratorPaths) -> std::io::Result<PathBuf> {
    let dir = emitter_state_dir(paths);
    std::fs::create_dir_all(&dir)?;
    Ok(dir)
}

fn emitter_state_path(paths: &CuratorPaths, emitter_key: &str) -> PathBuf {
    ensure_emitter_key(emitter_key);
    emitter_state_dir(paths).join(format!("{emitter_key}.json"))
}

fn ensure_emitter_key(emitter_key: &str) {
    assert!(
        !emitter_key.is_empty()
            && emitter_key
                .chars()
                .all(|c| c.is_ascii_alphanumeric() || c == '_' || c == '-'),
        "emitter_key must use only [A-Za-z0-9_-]"
    );
}

fn read_emitter_state(paths: &CuratorPaths, emitter_key: &str) -> Option<InboxEmitterState> {
    let path = emitter_state_path(paths, emitter_key);
    let content = std::fs::read_to_string(path).ok()?;
    serde_json::from_str(&content).ok()
}

fn write_emitter_state(
    paths: &CuratorPaths,
    emitter_key: &str,
    state: &InboxEmitterState,
) -> Result<(), String> {
    let dir =
        ensure_emitter_state_dir(paths).map_err(|e| format!("ensure emitter state dir: {e}"))?;
    let path = dir.join(format!("{emitter_key}.json"));
    let json =
        serde_json::to_string_pretty(state).map_err(|e| format!("serialize emitter state: {e}"))?;
    std::fs::write(path, json).map_err(|e| format!("write emitter state: {e}"))
}

pub fn write_inbox_item(
    paths: &CuratorPaths,
    item: &InboxItem,
) -> Result<InboxWriteResult, String> {
    let dir = ensure_inbox_dir(paths).map_err(|e| format!("ensure inbox dir: {e}"))?;
    let filename = inbox_filename(item.source_kind);
    let physical_path = dir.join(&filename);
    let json =
        serde_json::to_string_pretty(item).map_err(|e| format!("serialize inbox item: {e}"))?;
    std::fs::write(&physical_path, json).map_err(|e| format!("write inbox item: {e}"))?;
    Ok(InboxWriteResult {
        display_path: format!("{}/{}", inbox_display_dir(), filename),
        physical_path,
    })
}

pub fn write_inbox_item_with_text(
    paths: &CuratorPaths,
    source_kind: InboxSourceKind,
    raw_text: impl Into<String>,
    meta: InboxItemMeta,
) -> Result<InboxWriteResult, String> {
    let item = InboxItem {
        timestamp: chrono::Utc::now().to_rfc3339_opts(chrono::SecondsFormat::Secs, true),
        source_kind,
        raw_text: raw_text.into(),
        session_id: meta.session_id,
        run_id: meta.run_id,
        source_display_path: meta.source_display_path,
        related_audit_path: meta.related_audit_path,
    };
    write_inbox_item(paths, &item)
}

pub fn write_inbox_item_from_data_dir(
    data_dir: &Path,
    source_kind: InboxSourceKind,
    raw_text: impl Into<String>,
    meta: InboxItemMeta,
) -> Result<InboxWriteResult, String> {
    let paths = crate::paths::from_app_paths(&cozmio_memory::utils::paths::AppPaths::new(data_dir));
    write_inbox_item_with_text(&paths, source_kind, raw_text, meta)
}

pub fn write_inbox_item_if_changed_from_data_dir(
    data_dir: &Path,
    emitter_key: &str,
    source_kind: InboxSourceKind,
    raw_text: impl Into<String>,
    meta: InboxItemMeta,
    min_emit_interval_secs: i64,
) -> Result<Option<InboxWriteResult>, String> {
    let paths = crate::paths::from_app_paths(&cozmio_memory::utils::paths::AppPaths::new(data_dir));
    let raw_text = raw_text.into();
    let content_hash = format!("sha256:{}", sha256::digest(raw_text.as_bytes()));
    let now_secs = chrono::Utc::now().timestamp();

    if let Some(state) = read_emitter_state(&paths, emitter_key) {
        let within_interval = min_emit_interval_secs > 0
            && now_secs - state.emitted_at_unix_secs < min_emit_interval_secs;
        if state.content_hash == content_hash || within_interval {
            return Ok(None);
        }
    }

    let result = write_inbox_item_with_text(&paths, source_kind, raw_text, meta)?;
    write_emitter_state(
        &paths,
        emitter_key,
        &InboxEmitterState {
            content_hash,
            emitted_at_unix_secs: now_secs,
        },
    )?;
    Ok(Some(result))
}

pub fn list_inbox_items(data_dir: &Path) -> Vec<(String, PathBuf)> {
    let dir = data_dir.join("memory").join("inbox");
    let mut items = Vec::new();
    let Ok(read_dir) = std::fs::read_dir(&dir) else {
        return items;
    };
    for entry in read_dir.flatten() {
        let path = entry.path();
        if !path.is_file() {
            continue;
        }
        let Some(name) = path.file_name().and_then(|n| n.to_str()) else {
            continue;
        };
        if !name.ends_with(".json") {
            continue;
        }
        items.push((format!("{}/{}", inbox_display_dir(), name), path));
    }
    items.sort_by(|a, b| a.0.cmp(&b.0));
    items
}

fn inbox_filename(kind: InboxSourceKind) -> String {
    let now = chrono::Utc::now();
    format!(
        "{}-{}-{}.json",
        now.format("%Y%m%dT%H%M%SZ"),
        ulid::Ulid::new(),
        kind.as_str()
    )
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn write_inbox_item_creates_display_path_and_json() {
        let tmp = tempfile::tempdir().unwrap();
        let paths =
            crate::paths::from_app_paths(&cozmio_memory::utils::paths::AppPaths::new(tmp.path()));
        let item = InboxItem {
            timestamp: "2026-06-09T00:00:00Z".to_string(),
            source_kind: InboxSourceKind::UserExplicitMemoryRequest,
            raw_text: "Remember that Cozmio is an environment layer.".to_string(),
            session_id: Some("s1".to_string()),
            run_id: None,
            source_display_path: None,
            related_audit_path: None,
        };

        let result = write_inbox_item(&paths, &item).unwrap();
        assert!(result.display_path.starts_with("memory/inbox/"));
        assert!(result.display_path.ends_with(".json"));
        assert!(result.physical_path.exists());

        let stored: InboxItem =
            serde_json::from_str(&std::fs::read_to_string(result.physical_path).unwrap()).unwrap();
        assert_eq!(stored.raw_text, item.raw_text);
        assert_eq!(stored.source_kind, item.source_kind);
    }

    #[test]
    fn list_inbox_items_returns_sorted_display_paths() {
        let tmp = tempfile::tempdir().unwrap();
        let paths =
            crate::paths::from_app_paths(&cozmio_memory::utils::paths::AppPaths::new(tmp.path()));
        let dir = ensure_inbox_dir(&paths).unwrap();
        std::fs::write(dir.join("b.json"), "{}").unwrap();
        std::fs::write(dir.join("a.json"), "{}").unwrap();
        std::fs::write(dir.join("skip.txt"), "{}").unwrap();

        let items = list_inbox_items(tmp.path());
        let display_paths: Vec<String> = items.into_iter().map(|(p, _)| p).collect();
        assert_eq!(
            display_paths,
            vec![
                "memory/inbox/a.json".to_string(),
                "memory/inbox/b.json".to_string()
            ]
        );
    }

    #[test]
    fn write_inbox_item_with_text_sets_meta_fields() {
        let tmp = tempfile::tempdir().unwrap();
        let paths =
            crate::paths::from_app_paths(&cozmio_memory::utils::paths::AppPaths::new(tmp.path()));
        let result = write_inbox_item_with_text(
            &paths,
            InboxSourceKind::RecallRunCompleted,
            "final answer length=42",
            InboxItemMeta {
                session_id: Some("sess-1".to_string()),
                run_id: Some("run-1".to_string()),
                source_display_path: Some("world/current.md".to_string()),
                related_audit_path: None,
            },
        )
        .unwrap();

        let stored: InboxItem =
            serde_json::from_str(&std::fs::read_to_string(result.physical_path).unwrap()).unwrap();
        assert_eq!(stored.source_kind, InboxSourceKind::RecallRunCompleted);
        assert_eq!(stored.session_id.as_deref(), Some("sess-1"));
        assert_eq!(stored.run_id.as_deref(), Some("run-1"));
        assert_eq!(
            stored.source_display_path.as_deref(),
            Some("world/current.md")
        );
    }

    #[test]
    fn write_if_changed_skips_duplicate_content() {
        let tmp = tempfile::tempdir().unwrap();
        let meta = InboxItemMeta {
            session_id: Some("sess-1".to_string()),
            run_id: None,
            source_display_path: Some("verification/stage1/report.json".to_string()),
            related_audit_path: None,
        };

        let first = write_inbox_item_if_changed_from_data_dir(
            tmp.path(),
            "stage1_report",
            InboxSourceKind::VerificationResult,
            "{\"status\":\"pass\"}",
            meta.clone(),
            0,
        )
        .unwrap();
        assert!(first.is_some());

        let second = write_inbox_item_if_changed_from_data_dir(
            tmp.path(),
            "stage1_report",
            InboxSourceKind::VerificationResult,
            "{\"status\":\"pass\"}",
            meta,
            0,
        )
        .unwrap();
        assert!(second.is_none(), "same content should not re-emit");

        let items = list_inbox_items(tmp.path());
        assert_eq!(items.len(), 1);
    }

    #[test]
    fn write_if_changed_respects_emit_interval() {
        let tmp = tempfile::tempdir().unwrap();
        let meta = InboxItemMeta {
            session_id: None,
            run_id: None,
            source_display_path: Some("world/current.md".to_string()),
            related_audit_path: None,
        };

        let first = write_inbox_item_if_changed_from_data_dir(
            tmp.path(),
            "world_current_md",
            InboxSourceKind::WorldSliceAvailable,
            "# Current\nfirst\n",
            meta.clone(),
            300,
        )
        .unwrap();
        assert!(first.is_some());

        let second = write_inbox_item_if_changed_from_data_dir(
            tmp.path(),
            "world_current_md",
            InboxSourceKind::WorldSliceAvailable,
            "# Current\nsecond\n",
            meta,
            300,
        )
        .unwrap();
        assert!(
            second.is_none(),
            "changed content inside interval should still be throttled"
        );
    }
}
