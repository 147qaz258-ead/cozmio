use std::path::{Path, PathBuf};

#[derive(Debug, Clone, serde::Serialize, serde::Deserialize)]
pub struct SessionRecord {
    pub schema_version: u32,
    pub thread_id: String,
    pub created_at: String,
    pub actor: String,
    pub runs_dir: String,
}

#[derive(Debug, Clone, PartialEq, Eq, Hash, serde::Serialize, serde::Deserialize)]
pub struct SessionId(pub String);

#[derive(Debug, Clone, PartialEq, Eq, Hash, serde::Serialize, serde::Deserialize)]
pub struct RunId(pub String);

#[derive(Debug, Clone, PartialEq, Eq, Hash, serde::Serialize, serde::Deserialize)]
pub struct ModelCallId(pub String);

#[derive(Debug, Clone, PartialEq, Eq, Hash, serde::Serialize, serde::Deserialize)]
pub struct EventId(pub String);

#[derive(Debug, Clone, PartialEq, Eq, Hash, serde::Serialize, serde::Deserialize)]
pub struct JobId(pub String);

#[derive(Debug, Clone)]
pub struct SessionPaths {
    /// Data root (e.g. ~/.cozmio)
    pub root: PathBuf,
    /// root/sessions/<session_id>
    pub session_dir: PathBuf,
    /// root/sessions/<session_id>/session.json
    pub session_json: PathBuf,
    /// root/sessions/<session_id>/runs
    pub runs_dir: PathBuf,
}

impl SessionId {
    pub fn new() -> Self {
        Self(format!("session_{}", ulid::Ulid::new()))
    }
}

impl RunId {
    pub fn new() -> Self {
        Self(format!("run_{}", ulid::Ulid::new()))
    }
}

impl SessionPaths {
    pub fn from_app_paths(paths: &crate::utils::paths::AppPaths, session_id: &SessionId) -> Self {
        Self::from_data_dir(&paths.base, session_id)
    }

    pub fn from_data_dir(data_dir: &Path, session_id: &SessionId) -> Self {
        let session_dir = data_dir.join("sessions").join(&session_id.0);
        let session_json = session_dir.join("session.json");
        let runs_dir = session_dir.join("runs");
        Self {
            root: data_dir.to_path_buf(),
            session_dir,
            session_json,
            runs_dir,
        }
    }

    pub fn ensure_dirs(&self) -> std::io::Result<()> {
        std::fs::create_dir_all(&self.session_dir)?;
        std::fs::create_dir_all(&self.runs_dir)?;
        Ok(())
    }

    pub fn ensure_session_record(&self, thread_id: &SessionId, actor: &str) -> std::io::Result<()> {
        self.ensure_dirs()?;
        if self.session_json.exists() {
            return Ok(());
        }

        let record = SessionRecord {
            schema_version: 1,
            thread_id: thread_id.0.clone(),
            created_at: chrono::Utc::now().to_rfc3339(),
            actor: actor.to_string(),
            runs_dir: self
                .runs_dir
                .strip_prefix(&self.root)
                .unwrap_or(&self.runs_dir)
                .to_string_lossy()
                .replace('\\', "/"),
        };
        let bytes = serde_json::to_vec_pretty(&record)
            .map_err(|e| std::io::Error::new(std::io::ErrorKind::Other, e))?;
        std::fs::write(&self.session_json, bytes)?;
        Ok(())
    }

    pub fn run_jsonl_path(&self, run_id: &RunId) -> PathBuf {
        self.runs_dir.join(format!("{}.jsonl", run_id.0))
    }
}
