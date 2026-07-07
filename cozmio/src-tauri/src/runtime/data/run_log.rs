use std::collections::BTreeMap;
use std::io::Write;
use std::path::{Path, PathBuf};

use super::sessions::{RunId, SessionId, SessionPaths};
use sha2::Digest;

#[derive(Debug, Clone, serde::Serialize, serde::Deserialize)]
pub struct RunEvent {
    pub timestamp: String,
    pub timestamp_ms: i64,
    pub thread_id: String,
    pub run_id: String,
    pub turn_id: String,
    pub seq: u64,
    pub actor: String,
    pub kind: String,
    pub status: String,
    pub payload_ref: Option<serde_json::Value>,
    pub source_ref: Option<serde_json::Value>,
    #[serde(flatten)]
    pub extra: BTreeMap<String, serde_json::Value>,
}

#[derive(Debug)]
pub enum RunLogError {
    Io(std::io::Error),
    Json(serde_json::Error),
}

impl std::fmt::Display for RunLogError {
    fn fmt(&self, f: &mut std::fmt::Formatter<'_>) -> std::fmt::Result {
        match self {
            RunLogError::Io(e) => write!(f, "RunLog IO error: {}", e),
            RunLogError::Json(e) => write!(f, "RunLog JSON error: {}", e),
        }
    }
}

impl std::error::Error for RunLogError {}

impl From<std::io::Error> for RunLogError {
    fn from(e: std::io::Error) -> Self {
        RunLogError::Io(e)
    }
}

impl From<serde_json::Error> for RunLogError {
    fn from(e: serde_json::Error) -> Self {
        RunLogError::Json(e)
    }
}

pub struct RunLogWriter {
    file: std::fs::File,
    artifact_dir: PathBuf,
    root: PathBuf,
    thread_id: String,
    run_id: String,
    turn_id: String,
    next_seq: u64,
}

impl RunLogWriter {
    /// Open a new run log file and write the initial `run_start` event.
    pub fn open(
        paths: &SessionPaths,
        run_id: &RunId,
        session_id: &SessionId,
        actor: &str,
    ) -> Result<Self, RunLogError> {
        Self::open_with_turn(paths, run_id, session_id, &run_id.0, actor)
    }

    /// Open a new canonical run log file and write the initial `run_start` event.
    pub fn open_with_turn(
        paths: &SessionPaths,
        run_id: &RunId,
        thread_id: &SessionId,
        turn_id: &str,
        actor: &str,
    ) -> Result<Self, RunLogError> {
        paths.ensure_session_record(thread_id, actor)?;
        std::fs::create_dir_all(&paths.runs_dir)?;

        let file_path = paths.run_jsonl_path(run_id);
        let artifact_dir = paths.runs_dir.join(format!("{}.artifacts", run_id.0));
        std::fs::create_dir_all(&artifact_dir)?;
        let mut file = std::fs::OpenOptions::new()
            .create(true)
            .append(true)
            .open(&file_path)?;

        let (timestamp_ms, timestamp) = now_pair();
        let start_event = RunEvent {
            timestamp,
            timestamp_ms,
            thread_id: thread_id.0.clone(),
            run_id: run_id.0.clone(),
            turn_id: turn_id.to_string(),
            seq: 0,
            actor: actor.to_string(),
            kind: "run_start".to_string(),
            status: "started".to_string(),
            payload_ref: None,
            source_ref: None,
            extra: BTreeMap::new(),
        };

        let line = serde_json::to_string(&start_event)?;
        writeln!(file, "{}", line)?;
        file.flush()?;

        Ok(Self {
            file,
            artifact_dir,
            root: paths.root.clone(),
            thread_id: thread_id.0.clone(),
            run_id: run_id.0.clone(),
            turn_id: turn_id.to_string(),
            next_seq: 1,
        })
    }

    /// Append a new event to the run log.
    pub fn append(
        &mut self,
        event_name: &str,
        actor: &str,
        extra: BTreeMap<String, serde_json::Value>,
    ) -> Result<(), RunLogError> {
        self.append_with_refs(
            event_name,
            actor,
            "ok",
            Some(inline_payload(&extra)),
            None,
            extra,
        )
    }

    pub fn append_with_status(
        &mut self,
        event_name: &str,
        actor: &str,
        status: &str,
        extra: BTreeMap<String, serde_json::Value>,
    ) -> Result<(), RunLogError> {
        self.append_with_refs(
            event_name,
            actor,
            status,
            Some(inline_payload(&extra)),
            None,
            extra,
        )
    }

    pub fn append_with_refs(
        &mut self,
        event_name: &str,
        actor: &str,
        status: &str,
        payload_ref: Option<serde_json::Value>,
        source_ref: Option<serde_json::Value>,
        extra: BTreeMap<String, serde_json::Value>,
    ) -> Result<(), RunLogError> {
        let (timestamp_ms, timestamp) = now_pair();
        let event = RunEvent {
            timestamp,
            timestamp_ms,
            thread_id: self.thread_id.clone(),
            run_id: self.run_id.clone(),
            turn_id: self.turn_id.clone(),
            seq: self.next_seq,
            actor: actor.to_string(),
            kind: event_name.to_string(),
            status: status.to_string(),
            payload_ref,
            source_ref,
            extra,
        };

        self.next_seq += 1;

        let line = serde_json::to_string(&event)?;
        writeln!(self.file, "{}", line)?;
        self.file.flush()?;

        Ok(())
    }

    /// Write a JSON payload next to the run JSONL and return a durable ref.
    ///
    /// The ref uses a repo-stable relative path under the Cozmio data root,
    /// plus bytes and sha256 so replay audits can verify it without trusting
    /// the envelope line alone.
    pub fn durable_json_ref(
        &mut self,
        event_name: &str,
        payload: &serde_json::Value,
    ) -> Result<serde_json::Value, RunLogError> {
        std::fs::create_dir_all(&self.artifact_dir)?;
        let safe_event = event_name
            .chars()
            .map(|ch| {
                if ch.is_ascii_alphanumeric() || ch == '_' || ch == '-' {
                    ch
                } else {
                    '_'
                }
            })
            .collect::<String>();
        let file_path = self
            .artifact_dir
            .join(format!("{:06}_{}.json", self.next_seq, safe_event));
        let bytes = serde_json::to_vec_pretty(payload)?;
        std::fs::write(&file_path, &bytes)?;
        let sha256 = sha256_hex(&bytes);
        Ok(serde_json::json!({
            "kind": "json_file",
            "path": relative_display(&self.root, &file_path),
            "sha256": sha256,
            "bytes": bytes.len() as u64,
        }))
    }

    /// Write a `run_end` event and flush/close the file.
    pub fn finish(mut self, status: &str) -> Result<(), RunLogError> {
        let mut extra = BTreeMap::new();
        extra.insert("terminal".to_string(), serde_json::Value::Bool(true));
        let (timestamp_ms, timestamp) = now_pair();
        let end_event = RunEvent {
            timestamp,
            timestamp_ms,
            thread_id: self.thread_id.clone(),
            run_id: self.run_id.clone(),
            turn_id: self.turn_id.clone(),
            seq: self.next_seq,
            actor: "system".to_string(),
            kind: "run_end".to_string(),
            status: status.to_string(),
            payload_ref: None,
            source_ref: None,
            extra,
        };

        let line = serde_json::to_string(&end_event)?;
        writeln!(self.file, "{}", line)?;
        self.file.flush()?;

        Ok(())
    }

    /// Return the next sequence number that will be assigned.
    pub fn next_seq(&self) -> u64 {
        self.next_seq
    }
}

fn now_pair() -> (i64, String) {
    let now = chrono::Utc::now();
    (now.timestamp_millis(), now.to_rfc3339())
}

fn inline_payload(extra: &BTreeMap<String, serde_json::Value>) -> serde_json::Value {
    serde_json::json!({
        "kind": "inline",
        "data": extra,
    })
}

fn sha256_hex(bytes: &[u8]) -> String {
    let mut hasher = sha2::Sha256::new();
    hasher.update(bytes);
    format!("{:x}", hasher.finalize())
}

fn relative_display(root: &Path, path: &Path) -> String {
    path.strip_prefix(root)
        .unwrap_or(path)
        .to_string_lossy()
        .replace('\\', "/")
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn run_log_writes_canonical_envelope_and_session_file() {
        let tmp = tempfile::tempdir().unwrap();
        let thread_id = SessionId("thread_test".to_string());
        let run_id = RunId("run_test".to_string());
        let paths = SessionPaths::from_data_dir(tmp.path(), &thread_id);

        let mut writer =
            RunLogWriter::open_with_turn(&paths, &run_id, &thread_id, "turn_test", "recall_agent")
                .unwrap();
        let mut extra = BTreeMap::new();
        extra.insert("tool_name".to_string(), serde_json::json!("read"));
        writer
            .append_with_status("tool_call", "recall_agent", "started", extra)
            .unwrap();
        writer.finish("complete").unwrap();

        assert!(paths.session_json.exists());
        let session_json: serde_json::Value =
            serde_json::from_str(&std::fs::read_to_string(&paths.session_json).unwrap()).unwrap();
        assert_eq!(session_json["thread_id"], "thread_test");

        let lines: Vec<String> = std::fs::read_to_string(paths.run_jsonl_path(&run_id))
            .unwrap()
            .lines()
            .map(|line| line.to_string())
            .collect();
        assert_eq!(lines.len(), 3);
        let first: serde_json::Value = serde_json::from_str(&lines[0]).unwrap();
        assert_eq!(first["thread_id"], "thread_test");
        assert_eq!(first["run_id"], "run_test");
        assert_eq!(first["turn_id"], "turn_test");
        assert_eq!(first["seq"], 0);
        assert_eq!(first["kind"], "run_start");
        assert_eq!(first["status"], "started");
        assert!(first.get("payload_ref").is_some());
        assert!(first.get("source_ref").is_some());

        let terminal: serde_json::Value = serde_json::from_str(&lines[2]).unwrap();
        assert_eq!(terminal["kind"], "run_end");
        assert_eq!(terminal["status"], "complete");
    }

    #[test]
    fn durable_json_ref_writes_payload_with_hash_and_relative_path() {
        let tmp = tempfile::tempdir().unwrap();
        let thread_id = SessionId("thread_test".to_string());
        let run_id = RunId("run_test".to_string());
        let paths = SessionPaths::from_data_dir(tmp.path(), &thread_id);

        let mut writer =
            RunLogWriter::open_with_turn(&paths, &run_id, &thread_id, "turn_test", "recall_agent")
                .unwrap();
        let payload = serde_json::json!({"tool_name": "write", "ok": true});
        let payload_ref = writer.durable_json_ref("tool_result", &payload).unwrap();
        assert_eq!(payload_ref["kind"], "json_file");
        let rel_path = payload_ref["path"].as_str().unwrap();
        assert!(rel_path.starts_with("sessions/thread_test/runs/run_test.artifacts/"));
        assert!(rel_path.ends_with("_tool_result.json"));
        let artifact_path = tmp.path().join(rel_path);
        assert!(artifact_path.exists());
        let bytes = std::fs::read(&artifact_path).unwrap();
        assert_eq!(payload_ref["sha256"], sha256_hex(&bytes));
    }
}
