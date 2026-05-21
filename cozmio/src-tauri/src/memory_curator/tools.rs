//! In-process dispatch of the 5 Curator tools.
//!
//! Spec §6 describes these as HTTP endpoints; in practice the Curator reactor
//! lives in the same Tauri process and calls dispatch() directly. The HTTP
//! surface (RP-10) only exposes the read-only subset (read_memory / grep_memory
//! / read_trace) for cross-agent sharing; write_memory / supersede_memory are
//! kept in-process to enforce the Recall-vs-Curator privilege boundary without
//! introducing a second auth token. See plan §"一个关键的鉴权决策".

use crate::memory_curator::paths::CuratorPaths;
use crate::memory_curator::storage::{
    self, GrepHit, StorageError, WriteOp,
};
use crate::recall_agent::paths::RecallAgentPaths;
use crate::recall_agent::trace::{read_trace_file, TraceEventOwned};

// ---------- Tool whitelist ----------

pub const CURATOR_ALLOWED_TOOLS: &[&str] = &[
    "read_trace",
    "read_memory",
    "grep_memory",
    "write_memory",
    "supersede_memory",
];

// ---------- Error type ----------

#[derive(Debug, Clone)]
pub enum ToolError {
    UnknownTool(String),
    InvalidArguments(String),
    Storage(StorageError),
    Io(String),
}

impl std::fmt::Display for ToolError {
    fn fmt(&self, f: &mut std::fmt::Formatter<'_>) -> std::fmt::Result {
        match self {
            ToolError::UnknownTool(name) => write!(
                f,
                "unknown tool '{}': must be one of {}",
                name,
                CURATOR_ALLOWED_TOOLS.join(" / ")
            ),
            ToolError::InvalidArguments(reason) => {
                write!(f, "invalid arguments: {}", reason)
            }
            ToolError::Storage(e) => write!(f, "storage error: {}", e),
            ToolError::Io(reason) => write!(f, "io error: {}", reason),
        }
    }
}

impl std::error::Error for ToolError {}

impl From<StorageError> for ToolError {
    fn from(e: StorageError) -> Self {
        ToolError::Storage(e)
    }
}

// ---------- Tool argument structs ----------

#[derive(Debug, serde::Deserialize)]
pub struct ReadTraceArgs {
    pub session_id: String,
    #[serde(default)]
    pub from_event_idx: usize,
    #[serde(default = "default_read_trace_limit")]
    pub limit: usize,
}
fn default_read_trace_limit() -> usize {
    100
}

#[derive(Debug, serde::Deserialize)]
pub struct ReadMemoryArgs {
    pub path: String,
}

#[derive(Debug, serde::Deserialize)]
pub struct GrepMemoryArgs {
    pub query: String,
    #[serde(default)]
    pub type_filter: Option<String>,
    #[serde(default = "default_grep_limit")]
    pub limit: usize,
}
fn default_grep_limit() -> usize {
    50
}

#[derive(Debug, serde::Deserialize)]
pub struct WriteMemoryArgs {
    pub path: String,
    pub content: String,
    pub operation: String, // "create" | "update"
}

#[derive(Debug, serde::Deserialize)]
pub struct SupersedeArgs {
    pub old_path: String,
    pub new_path: String,
    pub new_content: String,
    pub reason: String,
}

// ---------- Dispatch entrypoint ----------

/// Main dispatch entrypoint. tool_name must be in CURATOR_ALLOWED_TOOLS.
/// Returns Ok(result_json) on success, Err(ToolError) on failure.
/// Caller (reactor) feeds either branch back as a ToolMessage to the model.
pub async fn dispatch(
    tool_name: &str,
    args: &serde_json::Value,
    paths: &CuratorPaths,
    recall_paths: &RecallAgentPaths,
) -> Result<serde_json::Value, ToolError> {
    if !CURATOR_ALLOWED_TOOLS.contains(&tool_name) {
        return Err(ToolError::UnknownTool(tool_name.to_string()));
    }

    match tool_name {
        "read_trace" => {
            let a: ReadTraceArgs = serde_json::from_value(args.clone())
                .map_err(|e| ToolError::InvalidArguments(e.to_string()))?;
            handle_read_trace(a, recall_paths)
        }
        "read_memory" => {
            let a: ReadMemoryArgs = serde_json::from_value(args.clone())
                .map_err(|e| ToolError::InvalidArguments(e.to_string()))?;
            let content = storage::read_md(paths, &a.path)?;
            Ok(serde_json::json!({
                "path": a.path,
                "content": content,
            }))
        }
        "grep_memory" => {
            let a: GrepMemoryArgs = serde_json::from_value(args.clone())
                .map_err(|e| ToolError::InvalidArguments(e.to_string()))?;
            let hits: Vec<GrepHit> = storage::grep_md(
                paths,
                &a.query,
                a.type_filter.as_deref(),
                a.limit,
            )?;
            let count = hits.len();
            Ok(serde_json::json!({
                "hits": hits,
                "count": count,
            }))
        }
        "write_memory" => {
            let a: WriteMemoryArgs = serde_json::from_value(args.clone())
                .map_err(|e| ToolError::InvalidArguments(e.to_string()))?;
            let op = parse_write_op(&a.operation)?;
            storage::write_md(paths, &a.path, &a.content, op)?;
            let evidence_refs_count =
                crate::memory_curator::evidence_ref::count_evidence_refs(&a.content);
            Ok(serde_json::json!({
                "ok": true,
                "path": a.path,
                "operation": a.operation,
                "evidence_refs_count": evidence_refs_count,
            }))
        }
        "supersede_memory" => {
            let a: SupersedeArgs = serde_json::from_value(args.clone())
                .map_err(|e| ToolError::InvalidArguments(e.to_string()))?;
            storage::supersede(
                paths,
                &a.old_path,
                &a.new_path,
                &a.new_content,
                &a.reason,
            )?;
            Ok(serde_json::json!({
                "ok": true,
                "old_path": a.old_path,
                "new_path": a.new_path,
                "reason": a.reason,
            }))
        }
        // Unreachable due to the whitelist guard above, but kept exhaustive
        // so the compiler protects future tool additions.
        other => Err(ToolError::UnknownTool(other.to_string())),
    }
}

fn parse_write_op(s: &str) -> Result<WriteOp, ToolError> {
    match s {
        "create" => Ok(WriteOp::Create),
        "update" => Ok(WriteOp::Update),
        other => Err(ToolError::InvalidArguments(format!(
            "operation must be 'create' or 'update', got '{}'",
            other
        ))),
    }
}

// ---------- read_trace helper ----------

fn handle_read_trace(
    args: ReadTraceArgs,
    recall_paths: &RecallAgentPaths,
) -> Result<serde_json::Value, ToolError> {
    let file_path = match find_session_trace_path(&recall_paths.traces_dir, &args.session_id) {
        Some(p) => p,
        None => {
            // No file found: return empty result rather than error so the
            // Curator can decide what to do (most likely abstain).
            return Ok(serde_json::json!({
                "session_id": args.session_id,
                "events": [],
                "next_idx": args.from_event_idx,
                "truncated": false,
                "found": false,
            }));
        }
    };

    let (events, next_idx, truncated) =
        read_trace_file(&file_path, args.from_event_idx, args.limit)
            .map_err(|e| ToolError::Io(e.to_string()))?;

    let events_json: Vec<serde_json::Value> = events
        .iter()
        .map(|e| serde_json::to_value(e).unwrap_or(serde_json::Value::Null))
        .collect();

    Ok(serde_json::json!({
        "session_id": args.session_id,
        "events": events_json,
        "next_idx": next_idx,
        "truncated": truncated,
        "found": true,
    }))
}

/// Find the trace file for a given session_id by scanning the dated subdirs
/// of `traces_dir`. Returns the first match. Scans by date descending so the
/// most recent session wins if a session_id ever collides across dates
/// (shouldn't happen with ULID, but we don't want to depend on it).
fn find_session_trace_path(
    traces_dir: &std::path::Path,
    session_id: &str,
) -> Option<std::path::PathBuf> {
    if !traces_dir.exists() {
        return None;
    }

    // Collect date subdirs.
    let mut date_dirs: Vec<std::path::PathBuf> = Vec::new();
    let entries = match std::fs::read_dir(traces_dir) {
        Ok(it) => it,
        Err(_) => return None,
    };
    for ent in entries.flatten() {
        let p = ent.path();
        if p.is_dir() {
            date_dirs.push(p);
        }
    }

    // Sort descending by directory name (YYYY-MM-DD sorts chronologically).
    date_dirs.sort_by(|a, b| {
        b.file_name()
            .and_then(|s| s.to_str())
            .unwrap_or("")
            .cmp(a.file_name().and_then(|s| s.to_str()).unwrap_or(""))
    });

    let target_file_name = format!("{}.jsonl", session_id);
    for d in date_dirs {
        let candidate = d.join(&target_file_name);
        if candidate.exists() {
            return Some(candidate);
        }
    }
    None
}

// ---------- OpenAI-style tool specs ----------

/// JSON specs passed to ollama /api/chat tools field. Same shape as
/// recall_agent::provider::recall_tool_specs().
pub fn curator_tool_specs() -> Vec<serde_json::Value> {
    vec![
        serde_json::json!({
            "type": "function",
            "function": {
                "name": "read_trace",
                "description": "读取 Recall Agent 某次会话的事件序列（jsonl 反序列化后的 owned 结构）。用于了解用户问了什么、Agent 调了哪些工具、得到什么回应、用户反馈如何。session_id 必填；from_event_idx 默认 0（从头读），limit 默认 100（上限 500）。返回 events / next_idx / truncated / found。",
                "parameters": {
                    "type": "object",
                    "properties": {
                        "session_id": {"type": "string"},
                        "from_event_idx": {"type": "integer"},
                        "limit": {"type": "integer"}
                    },
                    "required": ["session_id"]
                }
            }
        }),
        serde_json::json!({
            "type": "function",
            "function": {
                "name": "read_memory",
                "description": "读取一个 md 记忆文件的完整内容。path 必须是 6 类目录之一下的相对路径（decisions / lessons / preferences / procedures / facts / open_questions）。返回 path 和 content。",
                "parameters": {
                    "type": "object",
                    "properties": {
                        "path": {"type": "string"}
                    },
                    "required": ["path"]
                }
            }
        }),
        serde_json::json!({
            "type": "function",
            "function": {
                "name": "grep_memory",
                "description": "按子串（大小写不敏感）搜索 memory 下所有 md 文件。可选 type_filter 限定单个类别（必须是 6 类之一：decisions / lessons / preferences / procedures / facts / open_questions）。limit ∈ 1..=200，默认 50。返回 hits 数组（path / matched_lines / evidence_refs_count / status / modified_at）和 count。",
                "parameters": {
                    "type": "object",
                    "properties": {
                        "query": {"type": "string"},
                        "type_filter": {"type": "string"},
                        "limit": {"type": "integer"}
                    },
                    "required": ["query"]
                }
            }
        }),
        serde_json::json!({
            "type": "function",
            "function": {
                "name": "write_memory",
                "description": "原子写入一个 md 记忆文件。path 必须落在 6 类目录之一下；operation 必须是 'create'（文件不能已存在）或 'update'（文件必须已存在）；content 必须至少含一个 [frame_id:<ULID>] 或 [segment_id:<ULID>] 证据引用（硬规则，否则拒写）。返回 ok / path / operation / evidence_refs_count。",
                "parameters": {
                    "type": "object",
                    "properties": {
                        "path": {"type": "string"},
                        "content": {"type": "string"},
                        "operation": {"type": "string"}
                    },
                    "required": ["path", "content", "operation"]
                }
            }
        }),
        serde_json::json!({
            "type": "function",
            "function": {
                "name": "supersede_memory",
                "description": "用一条新记忆取代一条旧记忆（不删除旧文件，仅在旧文件末尾追加 superseded_by 标记保留审计轨）。old_path 必须存在，new_path 必须不存在，new_content 必须至少含一个 [frame_id:<ULID>] 或 [segment_id:<ULID>] 证据引用，reason 写明被替换的原因。返回 ok / old_path / new_path / reason。",
                "parameters": {
                    "type": "object",
                    "properties": {
                        "old_path": {"type": "string"},
                        "new_path": {"type": "string"},
                        "new_content": {"type": "string"},
                        "reason": {"type": "string"}
                    },
                    "required": ["old_path", "new_path", "new_content", "reason"]
                }
            }
        }),
    ]
}

// ---------- Tests ----------

#[cfg(test)]
mod tests {
    use super::*;
    use crate::recall_agent::trace::{TraceEvent, TraceWriter};

    const SAMPLE_BODY: &str =
        "decision body [frame_id:01HX7Z3K9P6V8N2Q4R5T6Y7U8W]\nsecond line\n";

    fn setup() -> (tempfile::TempDir, CuratorPaths, RecallAgentPaths) {
        let tmp = tempfile::tempdir().expect("tempdir");
        let cp = CuratorPaths::from_data_dir(tmp.path());
        cp.ensure_dirs().expect("ensure_dirs");
        let rp = RecallAgentPaths::from_data_dir(tmp.path());
        rp.ensure_dirs().expect("ensure_dirs rp");
        (tmp, cp, rp)
    }

    // 1
    #[tokio::test]
    async fn dispatch_rejects_unknown_tool() {
        let (_t, cp, rp) = setup();
        let err = dispatch("not_a_tool", &serde_json::json!({}), &cp, &rp)
            .await
            .unwrap_err();
        match err {
            ToolError::UnknownTool(name) => assert_eq!(name, "not_a_tool"),
            other => panic!("expected UnknownTool, got {:?}", other),
        }
    }

    // 2
    #[test]
    fn curator_tool_specs_contains_5_tools() {
        let specs = curator_tool_specs();
        assert_eq!(specs.len(), 5);
        let names: Vec<&str> = specs
            .iter()
            .map(|s| s["function"]["name"].as_str().expect("name"))
            .collect();
        for n in &names {
            assert!(
                CURATOR_ALLOWED_TOOLS.contains(n),
                "spec name {} not in whitelist",
                n
            );
        }
        for s in &specs {
            assert_eq!(s["type"], "function");
        }
        // Whitelist coverage: every allowed tool must have a spec.
        for t in CURATOR_ALLOWED_TOOLS {
            assert!(
                names.contains(t),
                "missing spec for whitelisted tool {}",
                t
            );
        }
    }

    // 3
    #[tokio::test]
    async fn read_memory_returns_content() {
        let (_t, cp, rp) = setup();
        storage::write_md(&cp, "decisions/foo.md", SAMPLE_BODY, WriteOp::Create).unwrap();

        let out = dispatch(
            "read_memory",
            &serde_json::json!({"path": "decisions/foo.md"}),
            &cp,
            &rp,
        )
        .await
        .unwrap();
        assert_eq!(out["path"], "decisions/foo.md");
        assert_eq!(out["content"].as_str().unwrap(), SAMPLE_BODY);
    }

    // 4
    #[tokio::test]
    async fn read_memory_returns_error_for_missing() {
        let (_t, cp, rp) = setup();
        let err = dispatch(
            "read_memory",
            &serde_json::json!({"path": "decisions/missing.md"}),
            &cp,
            &rp,
        )
        .await
        .unwrap_err();
        match err {
            ToolError::Storage(StorageError::FileNotFound { rel_path }) => {
                assert_eq!(rel_path, "decisions/missing.md");
            }
            other => panic!("expected Storage(FileNotFound), got {:?}", other),
        }
    }

    // 5
    #[tokio::test]
    async fn grep_memory_returns_hits() {
        let (_t, cp, rp) = setup();
        storage::write_md(
            &cp,
            "decisions/a.md",
            "alpha keyword [frame_id:01HX7Z3K9P6V8N2Q4R5T6Y7U8W]",
            WriteOp::Create,
        )
        .unwrap();
        let out = dispatch(
            "grep_memory",
            &serde_json::json!({"query": "alpha"}),
            &cp,
            &rp,
        )
        .await
        .unwrap();
        assert_eq!(out["count"], 1);
        let hits = out["hits"].as_array().unwrap();
        assert_eq!(hits.len(), 1);
        assert_eq!(hits[0]["path"], "decisions/a.md");
    }

    // 6
    #[tokio::test]
    async fn grep_memory_rejects_unknown_type_filter() {
        let (_t, cp, rp) = setup();
        let err = dispatch(
            "grep_memory",
            &serde_json::json!({"query": "x", "type_filter": "nope"}),
            &cp,
            &rp,
        )
        .await
        .unwrap_err();
        match err {
            ToolError::Storage(StorageError::PathOutsideMemoryDirs { rel_path }) => {
                assert_eq!(rel_path, "nope");
            }
            other => panic!("expected Storage(PathOutsideMemoryDirs), got {:?}", other),
        }
    }

    // 7
    #[tokio::test]
    async fn write_memory_create_succeeds_with_evidence() {
        let (_t, cp, rp) = setup();
        let out = dispatch(
            "write_memory",
            &serde_json::json!({
                "path": "decisions/new.md",
                "content": SAMPLE_BODY,
                "operation": "create"
            }),
            &cp,
            &rp,
        )
        .await
        .unwrap();
        assert_eq!(out["ok"], true);
        assert_eq!(out["path"], "decisions/new.md");
        assert_eq!(out["operation"], "create");
        assert_eq!(out["evidence_refs_count"], 1);

        // Verify the file actually got written.
        assert!(cp.memory_root.join("decisions/new.md").exists());
    }

    // 8
    #[tokio::test]
    async fn write_memory_rejects_no_evidence() {
        let (_t, cp, rp) = setup();
        let err = dispatch(
            "write_memory",
            &serde_json::json!({
                "path": "decisions/bad.md",
                "content": "no refs here",
                "operation": "create"
            }),
            &cp,
            &rp,
        )
        .await
        .unwrap_err();
        match err {
            ToolError::Storage(StorageError::EvidenceRefMissing(reason)) => {
                assert!(reason.contains("at least one"));
            }
            other => panic!("expected Storage(EvidenceRefMissing), got {:?}", other),
        }
    }

    // 9
    #[tokio::test]
    async fn write_memory_rejects_invalid_operation() {
        let (_t, cp, rp) = setup();
        let err = dispatch(
            "write_memory",
            &serde_json::json!({
                "path": "decisions/x.md",
                "content": SAMPLE_BODY,
                "operation": "overwrite"
            }),
            &cp,
            &rp,
        )
        .await
        .unwrap_err();
        match err {
            ToolError::InvalidArguments(reason) => {
                assert!(reason.contains("operation"));
                assert!(reason.contains("overwrite"));
            }
            other => panic!("expected InvalidArguments, got {:?}", other),
        }
    }

    // 10
    #[tokio::test]
    async fn supersede_succeeds() {
        let (_t, cp, rp) = setup();
        storage::write_md(&cp, "decisions/old.md", SAMPLE_BODY, WriteOp::Create).unwrap();

        let new_body = "new body [frame_id:01HX7Z3K9P6V8N2Q4R5T6Y7U8X]\n";
        let out = dispatch(
            "supersede_memory",
            &serde_json::json!({
                "old_path": "decisions/old.md",
                "new_path": "decisions/new.md",
                "new_content": new_body,
                "reason": "outdated"
            }),
            &cp,
            &rp,
        )
        .await
        .unwrap();
        assert_eq!(out["ok"], true);
        assert_eq!(out["old_path"], "decisions/old.md");
        assert_eq!(out["new_path"], "decisions/new.md");
        assert_eq!(out["reason"], "outdated");

        let new_on_disk = storage::read_md(&cp, "decisions/new.md").unwrap();
        assert_eq!(new_on_disk, new_body);
        let old_on_disk = storage::read_md(&cp, "decisions/old.md").unwrap();
        assert!(old_on_disk.contains("superseded_by"));
    }

    // 11
    #[tokio::test]
    async fn read_trace_returns_empty_when_session_not_found() {
        let (_t, cp, rp) = setup();
        let out = dispatch(
            "read_trace",
            &serde_json::json!({"session_id": "does-not-exist"}),
            &cp,
            &rp,
        )
        .await
        .unwrap();
        assert_eq!(out["session_id"], "does-not-exist");
        assert_eq!(out["found"], false);
        let events = out["events"].as_array().unwrap();
        assert!(events.is_empty());
    }

    // 12
    #[tokio::test]
    async fn read_trace_finds_session_in_dated_subdir() {
        let (_t, cp, rp) = setup();
        // Hand-construct trace file under <traces>/2026-05-22/s1.jsonl
        let session_id = "s1";
        let dated_dir = rp.traces_dir.join("2026-05-22");
        std::fs::create_dir_all(&dated_dir).unwrap();
        let trace_path = dated_dir.join(format!("{}.jsonl", session_id));

        let mut w = TraceWriter::open(trace_path.clone()).unwrap();
        w.append(&TraceEvent::SessionStart {
            ts_ms: 1,
            session_id,
            model: "m",
            provider: "ollama",
            cozmio_version: "0.1.0",
        })
        .unwrap();
        w.append(&TraceEvent::UserMessage {
            ts_ms: 2,
            text: "hello",
        })
        .unwrap();
        w.append(&TraceEvent::SessionEnd {
            ts_ms: 3,
            end_reason: "user_close",
        })
        .unwrap();

        let out = dispatch(
            "read_trace",
            &serde_json::json!({
                "session_id": session_id,
                "from_event_idx": 0,
                "limit": 100
            }),
            &cp,
            &rp,
        )
        .await
        .unwrap();
        assert_eq!(out["session_id"], session_id);
        assert_eq!(out["found"], true);
        assert_eq!(out["truncated"], false);
        assert_eq!(out["next_idx"], 3);
        let events = out["events"].as_array().unwrap();
        assert_eq!(events.len(), 3);
        assert_eq!(events[0]["event"], "SessionStart");
        assert_eq!(events[1]["event"], "UserMessage");
        assert_eq!(events[2]["event"], "SessionEnd");
    }

    // 13 — bonus: round-trip TraceEventOwned via dispatch matches owned variant shape
    #[tokio::test]
    async fn read_trace_owned_events_deserialize_correctly() {
        let (_t, cp, rp) = setup();
        let session_id = "s2";
        let dated_dir = rp.traces_dir.join("2026-05-22");
        std::fs::create_dir_all(&dated_dir).unwrap();
        let trace_path = dated_dir.join(format!("{}.jsonl", session_id));

        let mut w = TraceWriter::open(trace_path).unwrap();
        let args = serde_json::json!({"query": "x"});
        w.append(&TraceEvent::ToolCall {
            ts_ms: 1,
            step: 0,
            tool_name: "search_ocr",
            arguments: &args,
        })
        .unwrap();

        let out = dispatch(
            "read_trace",
            &serde_json::json!({"session_id": session_id}),
            &cp,
            &rp,
        )
        .await
        .unwrap();
        let events = out["events"].as_array().unwrap();
        assert_eq!(events.len(), 1);
        assert_eq!(events[0]["event"], "ToolCall");
        assert_eq!(events[0]["tool_name"], "search_ocr");
        assert_eq!(events[0]["arguments"]["query"], "x");

        // Also assert the in-memory owned variant materialised.
        let _: Vec<TraceEventOwned> = events
            .iter()
            .map(|e| serde_json::from_value(e.clone()).expect("owned parse"))
            .collect();
    }
}
