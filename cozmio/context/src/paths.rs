//! Minimal path types for the context crate.
//!
//! These are local copies of the path types from `memory/src/utils/paths.rs`
//! because `cozmio_memory` does not currently re-export `AppPaths` publicly.
//! When the paths module is properly exposed, these can be replaced with
//! cross-crate references.

use std::path::PathBuf;

/// Application paths -- root directory and all sub-path groups.
#[derive(Debug, Clone)]
pub struct AppPaths {
    pub base: PathBuf,
    pub context_compactor: ContextCompactorSubPaths,
    pub daily_summary: DailySummarySubPaths,
    pub state: StateSubPaths,
    pub output: OutputSubPaths,
    pub errors: ErrorSubPaths,
    pub cache: CacheSubPaths,
    pub config: ConfigSubPaths,
}

impl AppPaths {
    pub fn new(base: &std::path::Path) -> Self {
        let base = base.to_path_buf();
        Self {
            context_compactor: ContextCompactorSubPaths {
                compact_root: base.join("memory").join("compact"),
                handoff_root: base.join("memory").join("handoffs"),
            },
            daily_summary: DailySummarySubPaths {
                daily_root: base.join("memory").join("daily"),
            },
            state: StateSubPaths {
                world: base.join("state").join("world"),
                sessions_root: base.join("state").join("self").join("sessions"),
            },
            output: OutputSubPaths {
                root: base.join("output"),
                trace_dir: base.join("output").join("logs").join("trace"),
                trace_model_runs_dir: base.join("output").join("logs").join("trace").join("model_runs"),
            },
            errors: ErrorSubPaths {
                root: base.join("errors"),
            },
            cache: CacheSubPaths {
                root: base.join("cache"),
            },
            config: ConfigSubPaths {
                root: base.join("config"),
            },
            base,
        }
    }
}

#[derive(Debug, Clone)]
pub struct ContextCompactorSubPaths {
    pub compact_root: PathBuf,
    pub handoff_root: PathBuf,
}

#[derive(Debug, Clone)]
pub struct DailySummarySubPaths {
    pub daily_root: PathBuf,
}

#[derive(Debug, Clone)]
pub struct StateSubPaths {
    pub world: PathBuf,
    pub sessions_root: PathBuf,
}

#[derive(Debug, Clone)]
pub struct OutputSubPaths {
    pub root: PathBuf,
    pub trace_dir: PathBuf,
    pub trace_model_runs_dir: PathBuf,
}

impl OutputSubPaths {
    pub fn from_app_paths(paths: &AppPaths) -> Self {
        paths.output.clone()
    }

    pub fn ensure_dirs(&self) -> std::io::Result<()> {
        std::fs::create_dir_all(&self.root)?;
        std::fs::create_dir_all(&self.trace_dir)?;
        std::fs::create_dir_all(&self.trace_model_runs_dir)?;
        Ok(())
    }
}

#[derive(Debug, Clone)]
pub struct ErrorSubPaths {
    pub root: PathBuf,
}

#[derive(Debug, Clone)]
pub struct CacheSubPaths {
    pub root: PathBuf,
}

#[derive(Debug, Clone)]
pub struct ConfigSubPaths {
    pub root: PathBuf,
}
