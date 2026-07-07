//! Path types for the world projector.
//!
//! `AppPaths` is the central path configuration struct. It is constructed
//! from a `data_dir` root and provides sub-paths for perception and state.

/// Central path configuration for the application.
///
/// Constructed from a `data_dir` root; sub-paths are derived mechanically.
#[derive(Debug, Clone)]
pub struct AppPaths {
    pub data_dir: std::path::PathBuf,
    pub perception: PerceptionPaths,
    pub state: StatePaths,
}

#[derive(Debug, Clone)]
pub struct PerceptionPaths {
    pub screen: ScreenPaths,
}

#[derive(Debug, Clone)]
pub struct ScreenPaths {
    pub db_path: std::path::PathBuf,
}

#[derive(Debug, Clone)]
pub struct StatePaths {
    pub world: std::path::PathBuf,
}

impl StatePaths {
    pub fn current_md_path(&self) -> std::path::PathBuf {
        self.world.join("current.md")
    }

    pub fn time_index_dir(&self) -> std::path::PathBuf {
        self.world.join("time_index")
    }
}

impl AppPaths {
    pub fn new(data_dir: &std::path::Path) -> Self {
        Self {
            data_dir: data_dir.to_path_buf(),
            perception: PerceptionPaths {
                screen: ScreenPaths {
                    db_path: data_dir.join("perception").join("db"),
                },
            },
            state: StatePaths {
                world: data_dir.join("state").join("world"),
            },
        }
    }
}

/// WorldProjectorPaths now delegates to StatePaths which owns the world/ path.
/// Use `paths.state.world` for the world root directory, and
/// `paths.state.day_md_path(date)` for day file paths.
#[derive(Debug, Clone)]
pub struct WorldProjectorPaths {
    pub world_root: std::path::PathBuf,
    pub current_md_path: std::path::PathBuf,
    pub days_dir: std::path::PathBuf,
    pub time_index_dir: std::path::PathBuf,
}

impl WorldProjectorPaths {
    pub fn from_app_paths(paths: &AppPaths) -> Self {
        Self {
            world_root: paths.state.world.clone(),
            current_md_path: paths.state.current_md_path(),
            days_dir: paths.state.world.join("days"),
            time_index_dir: paths.state.time_index_dir(),
        }
    }

    pub fn day_md_path(&self, date: chrono::NaiveDate) -> std::path::PathBuf {
        self.days_dir
            .join(format!("{}.md", date.format("%Y-%m-%d")))
    }

    pub fn ensure_dirs(&self) -> std::io::Result<()> {
        std::fs::create_dir_all(&self.world_root)?;
        std::fs::create_dir_all(&self.days_dir)?;
        std::fs::create_dir_all(&self.time_index_dir)?;
        Ok(())
    }
}
