use std::path::{Path, PathBuf};

#[derive(Debug, Clone)]
pub struct AppPaths {
    pub base: PathBuf,
    pub curator: CuratorSubPaths,
    pub memory_runtime: MemoryRuntimeSubPaths,
    pub context_compactor: ContextCompactorSubPaths,
    pub daily_summary: DailySummarySubPaths,
    pub perception: PerceptionSubPaths,
    pub state: StateSubPaths,
    pub errors: ErrorSubPaths,
    pub output: OutputSubPaths,
    pub cache: CacheSubPaths,
    pub config: ConfigSubPaths,
}

#[derive(Debug, Clone)]
pub struct CuratorSubPaths {
    pub memory_root: PathBuf,
    pub memory_curator_root: PathBuf,
    pub ledger_file: PathBuf,
    pub spool: CuratorSpoolSubPaths,
}

#[derive(Debug, Clone)]
pub struct CuratorSpoolSubPaths {
    pub root: PathBuf,
    pub state_path: PathBuf,
    pub status_path: PathBuf,
    pub runs_dir: PathBuf,
}

#[derive(Debug, Clone)]
pub struct MemoryRuntimeSubPaths {
    pub memory_root: PathBuf,
    pub spine_path: PathBuf,
    pub branches_dir: PathBuf,
    pub source_branches_dir: PathBuf,
    pub topic_branches_dir: PathBuf,
    pub daily_branches_dir: PathBuf,
    pub chunks_dir: PathBuf,
    pub tree_index_path: PathBuf,
    pub skill_candidates_dir: PathBuf,
    pub dreams_dir: PathBuf,
    pub runtime_audit_path: PathBuf,
    pub sleep_cursor_path: PathBuf,
    pub sleep_runs_dir: PathBuf,
    pub packets_dir: PathBuf,
    pub packet_buffers_dir: PathBuf,
    pub packet_cursors_dir: PathBuf,
    pub packet_backlog_dir: PathBuf,
    pub packet_backlog_consumed_dir: PathBuf,
    pub packet_backlog_failed_dir: PathBuf,
    pub legacy_buffers_dir: PathBuf,
    pub packets: PacketsSubPaths,
    pub vector_dir: PathBuf,
    pub vector_index_path: PathBuf,
    pub vector_model_status_path: PathBuf,
    pub vector: VectorSubPaths,
    pub runs_dir: PathBuf,
    pub digestion_runs_dir: PathBuf,
    pub digestion_jobs_dir: PathBuf,
    pub compaction_runs_dir: PathBuf,
    pub model_warmup_runs_dir: PathBuf,
    pub runs: RunsSubPaths,
    pub workspace_root: PathBuf,
    pub workspace: WorkspaceSubPaths,
    pub write_audit_dir: PathBuf,
    pub time_index_dir: PathBuf,
    pub recall: MemoryRecallSubPaths,
}

/// Recall agent paths under memory/recall/.
#[derive(Debug, Clone)]
pub struct MemoryRecallSubPaths {
    pub traces_dir: PathBuf,
    pub cache_dir: PathBuf,
}

#[derive(Debug, Clone)]
pub struct PacketsSubPaths {
    pub packets_dir: PathBuf,
    pub packet_buffers_dir: PathBuf,
    pub packet_cursors_dir: PathBuf,
    pub packet_backlog_dir: PathBuf,
    pub packet_backlog_consumed_dir: PathBuf,
    pub packet_backlog_failed_dir: PathBuf,
    pub legacy_buffers_dir: PathBuf,
}

#[derive(Debug, Clone)]
pub struct VectorSubPaths {
    pub vector_dir: PathBuf,
    pub vector_index_path: PathBuf,
    pub vector_model_status_path: PathBuf,
}

#[derive(Debug, Clone)]
pub struct RunsSubPaths {
    pub runs_dir: PathBuf,
    pub digestion_runs_dir: PathBuf,
    pub digestion_jobs_dir: PathBuf,
    pub compaction_runs_dir: PathBuf,
    pub model_warmup_runs_dir: PathBuf,
}

#[derive(Debug, Clone)]
pub struct WorkspaceSubPaths {
    pub workspace_root: PathBuf,
    pub write_audit_dir: PathBuf,
    pub time_index_dir: PathBuf,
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
pub struct SessionSubPaths {
    pub root: PathBuf,
    pub session_dir: PathBuf,
    pub session_json: PathBuf,
    pub runs_dir: PathBuf,
}

#[derive(Debug, Clone)]
pub struct CuratorRunArtifactSubPaths {
    pub run_dir: PathBuf,
    pub packet_path: PathBuf,
    pub source_slice_path: PathBuf,
    pub prompt_path: PathBuf,
    pub result_path: PathBuf,
}

// Agent-native perception layer - agent sees the world
#[derive(Debug, Clone)]
pub struct ScreenPerceptionSubPaths {
    pub root_dir: PathBuf,
    pub db_dir: PathBuf,
    pub db_path: PathBuf,
    pub videos_dir: PathBuf,
    pub ocr_lines_dir: PathBuf,
    pub window_activities_dir: PathBuf,
    pub daily_summaries_dir: PathBuf,
}

#[derive(Debug, Clone)]
pub struct EventsPerceptionSubPaths {
    pub fact_stream_dir: PathBuf,
    pub fact_stream_raw_dir: PathBuf,
    pub fact_stream_compressed_dir: PathBuf,
    pub observer_dir: PathBuf,
}

#[derive(Debug, Clone)]
pub struct PerceptionSubPaths {
    pub screen: ScreenPerceptionSubPaths,
    pub events: EventsPerceptionSubPaths,
    pub interaction: PathBuf,
}

// Agent-native state layer - agent's understanding of state
#[derive(Debug, Clone)]
pub struct StateSubPaths {
    pub world: PathBuf,
    pub self_state: PathBuf,
    pub sessions_root: PathBuf,
    pub user_state: PathBuf,
    pub hardware: PathBuf,
}

// Agent-native error recording
#[derive(Debug, Clone)]
pub struct ErrorSubPaths {
    pub ocr_dir: PathBuf,
    pub curator_dir: PathBuf,
    pub memory_dir: PathBuf,
    pub capture_dir: PathBuf,
    pub summary_path: PathBuf,
}

// Agent-native output layer
#[derive(Debug, Clone)]
pub struct OutputSubPaths {
    pub logs_dir: PathBuf,
    pub trace_dir: PathBuf,
    pub trace_model_runs_dir: PathBuf,
    pub executors_dir: PathBuf,
    pub audit_dir: PathBuf,
    pub artifacts_dir: PathBuf,
}

// Agent-native cache layer
#[derive(Debug, Clone)]
pub struct CacheSubPaths {
    pub ocr_dir: PathBuf,
    pub temp_dir: PathBuf,
}

// Agent-native config layer (file path references, not runtime_config)
#[derive(Debug, Clone)]
pub struct ConfigSubPaths {
    pub dir: PathBuf,
    pub roots_path: PathBuf,
    pub identity_path: PathBuf,
}

impl AppPaths {
    pub fn new(data_dir: impl AsRef<Path>) -> Self {
        let base = data_dir.as_ref().to_path_buf();
        let memory_root = base.join("memory");
        let memory_curator_root = base.join("memory_curator");
        let curator_spool_root = memory_root.join("curator_spool");
        let perception_screen_root = base.join("perception").join("screen");
        let perception_screen_db_dir = perception_screen_root.join("db");
        let state_world = base.join("state").join("world");
        let state_self = base.join("state").join("self");
        let packets_dir = memory_root.join("packets");
        let vector_dir = memory_root.join("vector");
        let runs_dir = memory_root.join("runs");
        let packet_buffers_dir = packets_dir.join("buffers");
        let packet_cursors_dir = packets_dir.join("cursors");
        let packet_backlog_dir = packets_dir.join("backlog");
        let packet_backlog_consumed_dir = packets_dir.join("backlog_consumed");
        let packet_backlog_failed_dir = packets_dir.join("backlog_failed");
        let legacy_buffers_dir = packets_dir.join("legacy_buffers");
        let vector_index_path = vector_dir.join("index.sqlite");
        let vector_model_status_path = vector_dir.join("model_status.json");
        let digestion_runs_dir = runs_dir.join("digestion");
        let digestion_jobs_dir = digestion_runs_dir.join("jobs");
        let compaction_runs_dir = runs_dir.join("compaction");
        let model_warmup_runs_dir = runs_dir.join("model_warmup");
        let write_audit_dir = memory_root.join("write_audit");
        let time_index_dir = state_world.join("time_index");
        let workspace_root = base.join("workspace");
        let output_logs_dir = base.join("output").join("logs");
        let output_trace_dir = output_logs_dir.join("trace");

        Self {
            base: base.clone(),
            curator: CuratorSubPaths {
                memory_root: memory_root.clone(),
                memory_curator_root: memory_curator_root.clone(),
                ledger_file: memory_curator_root.join("consumption.jsonl"),
                spool: CuratorSpoolSubPaths {
                    root: curator_spool_root.clone(),
                    state_path: curator_spool_root.join("state.json"),
                    status_path: curator_spool_root.join("status.json"),
                    runs_dir: curator_spool_root.join("runs"),
                },
            },
            memory_runtime: MemoryRuntimeSubPaths {
                spine_path: memory_root.join("spine.md"),
                branches_dir: memory_root.join("branches"),
                source_branches_dir: memory_root.join("branches").join("source"),
                topic_branches_dir: memory_root.join("branches").join("topic"),
                daily_branches_dir: memory_root.join("branches").join("daily"),
                chunks_dir: memory_root.join("chunks"),
                tree_index_path: memory_root.join("tree_index.json"),
                skill_candidates_dir: memory_root.join("skill_candidates"),
                dreams_dir: memory_root.join("dreams"),
                runtime_audit_path: memory_root.join("runtime_audit.json"),
                sleep_cursor_path: memory_root.join("sleep_cursor.json"),
                sleep_runs_dir: memory_root.join("sleep_runs"),
                packets: PacketsSubPaths {
                    packets_dir: packets_dir.clone(),
                    packet_buffers_dir: packet_buffers_dir.clone(),
                    packet_cursors_dir: packet_cursors_dir.clone(),
                    packet_backlog_dir: packet_backlog_dir.clone(),
                    packet_backlog_consumed_dir: packet_backlog_consumed_dir.clone(),
                    packet_backlog_failed_dir: packet_backlog_failed_dir.clone(),
                    legacy_buffers_dir: legacy_buffers_dir.clone(),
                },
                packet_buffers_dir: packet_buffers_dir.clone(),
                packet_cursors_dir: packet_cursors_dir.clone(),
                packet_backlog_dir: packet_backlog_dir.clone(),
                packet_backlog_consumed_dir: packet_backlog_consumed_dir.clone(),
                packet_backlog_failed_dir: packet_backlog_failed_dir.clone(),
                legacy_buffers_dir: legacy_buffers_dir.clone(),
                vector: VectorSubPaths {
                    vector_dir: vector_dir.clone(),
                    vector_index_path: vector_index_path.clone(),
                    vector_model_status_path: vector_model_status_path.clone(),
                },
                vector_index_path: vector_index_path.clone(),
                vector_model_status_path: vector_model_status_path.clone(),
                runs: RunsSubPaths {
                    runs_dir: runs_dir.clone(),
                    digestion_runs_dir: digestion_runs_dir.clone(),
                    digestion_jobs_dir: digestion_jobs_dir.clone(),
                    compaction_runs_dir: compaction_runs_dir.clone(),
                    model_warmup_runs_dir: model_warmup_runs_dir.clone(),
                },
                digestion_runs_dir: digestion_runs_dir.clone(),
                digestion_jobs_dir: digestion_jobs_dir.clone(),
                compaction_runs_dir: compaction_runs_dir.clone(),
                model_warmup_runs_dir: model_warmup_runs_dir.clone(),
                workspace: WorkspaceSubPaths {
                    workspace_root: workspace_root.clone(),
                    write_audit_dir: write_audit_dir.clone(),
                    time_index_dir: time_index_dir.clone(),
                },
                workspace_root,
                packets_dir,
                vector_dir,
                runs_dir,
                write_audit_dir,
                time_index_dir,
                memory_root,
                recall: MemoryRecallSubPaths {
                    traces_dir: base.join("memory").join("recall").join("traces"),
                    cache_dir: base.join("memory").join("recall").join("cache"),
                },
            },
            context_compactor: ContextCompactorSubPaths {
                compact_root: base.join("memory").join("compact"),
                handoff_root: base.join("memory").join("handoffs"),
            },
            daily_summary: DailySummarySubPaths {
                daily_root: base.join("memory").join("daily"),
            },
            perception: PerceptionSubPaths {
                screen: ScreenPerceptionSubPaths {
                    root_dir: perception_screen_root.clone(),
                    db_dir: perception_screen_db_dir.clone(),
                    db_path: perception_screen_db_dir.join("screen_memory.db"),
                    videos_dir: perception_screen_root.join("videos"),
                    ocr_lines_dir: perception_screen_root.join("ocr_lines"),
                    window_activities_dir: perception_screen_root.join("window_activities"),
                    daily_summaries_dir: perception_screen_root.join("daily_summaries"),
                },
                events: EventsPerceptionSubPaths {
                    fact_stream_dir: base.join("perception").join("events").join("fact_stream"),
                    fact_stream_raw_dir: base
                        .join("perception")
                        .join("events")
                        .join("fact_stream")
                        .join("raw"),
                    fact_stream_compressed_dir: base
                        .join("perception")
                        .join("events")
                        .join("fact_stream")
                        .join("compressed"),
                    observer_dir: base.join("perception").join("events").join("observer"),
                },
                interaction: base.join("perception").join("interaction"),
            },
            state: StateSubPaths {
                world: state_world.clone(),
                self_state: state_self.clone(),
                sessions_root: state_self.join("sessions"),
                user_state: base.join("state").join("user"),
                hardware: base.join("state").join("hardware"),
            },
            errors: ErrorSubPaths {
                ocr_dir: base.join("errors").join("ocr"),
                curator_dir: base.join("errors").join("curator"),
                memory_dir: base.join("errors").join("memory"),
                capture_dir: base.join("errors").join("capture"),
                summary_path: base.join("errors").join("summary.json"),
            },
            output: OutputSubPaths {
                logs_dir: output_logs_dir.clone(),
                trace_dir: output_trace_dir.clone(),
                trace_model_runs_dir: output_trace_dir.join("model_runs"),
                executors_dir: base.join("output").join("logs").join("executors"),
                audit_dir: base.join("output").join("audit"),
                artifacts_dir: base.join("output").join("artifacts"),
            },
            cache: CacheSubPaths {
                ocr_dir: base.join("cache").join("ocr"),
                temp_dir: base.join("cache").join("temp"),
            },
            config: ConfigSubPaths {
                dir: base.join("config"),
                roots_path: base.join("config").join("roots.json"),
                identity_path: base.join("config").join("identity.json"),
            },
        }
    }

    pub fn default_paths() -> Self {
        let data_dir = dirs::data_local_dir()
            .unwrap_or_else(std::env::temp_dir)
            .join("cozmio");
        Self::new(data_dir)
    }

    pub fn ensure_all_dirs(&self) -> std::io::Result<()> {
        let dirs = [
            // Perception directories
            &self.perception.screen.root_dir,
            &self.perception.screen.db_dir,
            &self.perception.screen.videos_dir,
            &self.perception.screen.ocr_lines_dir,
            &self.perception.screen.window_activities_dir,
            &self.perception.screen.daily_summaries_dir,
            &self.perception.events.fact_stream_dir,
            &self.perception.events.observer_dir,
            &self.perception.interaction,
            // State directories
            &self.state.world,
            &self.state.self_state,
            &self.state.sessions_root,
            &self.state.user_state,
            &self.state.hardware,
            // Curator directories
            &self.curator.memory_root,
            &self.curator.memory_curator_root,
            &self.curator.spool.root,
            &self.curator.spool.runs_dir,
            // Memory runtime directories
            &self.memory_runtime.packets_dir,
            &self.memory_runtime.packets.packet_buffers_dir,
            &self.memory_runtime.packets.packet_backlog_dir,
            &self.memory_runtime.vector_dir,
            &self.memory_runtime.runs_dir,
            &self.memory_runtime.runs.digestion_runs_dir,
            &self.memory_runtime.runs.digestion_jobs_dir,
            &self.memory_runtime.runs.model_warmup_runs_dir,
            &self.memory_runtime.time_index_dir,
            &self.memory_runtime.recall.traces_dir,
            // Context compactor
            &self.context_compactor.compact_root,
            &self.context_compactor.handoff_root,
            // Daily summary
            &self.daily_summary.daily_root,
            // Error directories
            &self.errors.ocr_dir,
            &self.errors.curator_dir,
            &self.errors.memory_dir,
            &self.errors.capture_dir,
            // Output directories
            &self.output.logs_dir,
            &self.output.trace_dir,
            &self.output.executors_dir,
            &self.output.audit_dir,
            &self.output.artifacts_dir,
            // Cache directories
            &self.cache.ocr_dir,
            &self.cache.temp_dir,
            // Config directory
            &self.config.dir,
        ];

        for dir in &dirs {
            std::fs::create_dir_all(dir)?;
        }
        Ok(())
    }
}

impl CuratorSubPaths {
    pub fn world_cursor_path(&self) -> PathBuf {
        self.memory_curator_root.join("world_cursor.json")
    }

    pub fn ensure_dirs(&self) -> std::io::Result<()> {
        std::fs::create_dir_all(&self.memory_root)?;
        std::fs::create_dir_all(&self.memory_curator_root)?;
        self.spool.ensure_dirs()?;
        // Category dirs are intentionally lazy. Bootstrap only formal memory
        // entry files so downstream tools have stable files to read.
        let index_path = self
            .memory_root
            .join(crate::memory::model_memory_files::MEMORY_INDEX_FILE);
        if !index_path.exists()
            || std::fs::read_to_string(&index_path)
                .map(|content| content.trim().is_empty())
                .unwrap_or(true)
        {
            std::fs::write(
                &index_path,
                crate::memory::model_memory_files::build_memory_index(),
            )?;
        }

        for file in crate::memory::model_memory_files::MODEL_MEMORY_FILES {
            let path = self.memory_root.join(file.rel_path);
            if !path.exists() {
                std::fs::write(&path, "")?;
            }
        }
        Ok(())
    }
}

impl CuratorSpoolSubPaths {
    pub fn ensure_dirs(&self) -> std::io::Result<()> {
        std::fs::create_dir_all(&self.root)?;
        std::fs::create_dir_all(&self.runs_dir)?;
        Ok(())
    }

    pub fn run_dir(&self, run_id: &str) -> PathBuf {
        self.runs_dir.join(run_id)
    }

    pub fn run_artifacts(&self, run_id: &str) -> CuratorRunArtifactSubPaths {
        CuratorRunArtifactSubPaths::from_run_dir(self.run_dir(run_id))
    }
}

impl CuratorRunArtifactSubPaths {
    pub fn from_run_dir(run_dir: impl AsRef<Path>) -> Self {
        let run_dir = run_dir.as_ref().to_path_buf();
        Self {
            packet_path: run_dir.join("packet.json"),
            source_slice_path: run_dir.join("source_slice.md"),
            prompt_path: run_dir.join("prompt.md"),
            result_path: run_dir.join("result.json"),
            run_dir,
        }
    }
}

impl ContextCompactorSubPaths {
    pub fn ensure_dirs(&self) -> std::io::Result<()> {
        std::fs::create_dir_all(&self.compact_root)?;
        std::fs::create_dir_all(&self.handoff_root)?;
        Ok(())
    }

    pub fn session_dir(&self, session_id: &str) -> PathBuf {
        self.compact_root.join(session_id)
    }

    pub fn packet_path(&self, session_id: &str, compact_id: &str) -> PathBuf {
        self.session_dir(session_id)
            .join(format!("{compact_id}.packet.json"))
    }

    pub fn prompt_path(&self, session_id: &str, compact_id: &str) -> PathBuf {
        self.session_dir(session_id)
            .join(format!("{compact_id}.prompt.md"))
    }

    pub fn summary_path(&self, session_id: &str, compact_id: &str) -> PathBuf {
        self.session_dir(session_id)
            .join(format!("{compact_id}.summary.md"))
    }

    pub fn handoff_session_dir(&self, session_id: &str) -> PathBuf {
        self.handoff_root.join(session_id)
    }

    pub fn handoff_md_path(&self, session_id: &str, compact_id: &str) -> PathBuf {
        self.handoff_session_dir(session_id)
            .join(format!("{compact_id}.md"))
    }

    pub fn handoff_packet_path(&self, session_id: &str, compact_id: &str) -> PathBuf {
        self.handoff_session_dir(session_id)
            .join(format!("{compact_id}.packet.json"))
    }

    pub fn handoff_prompt_path(&self, session_id: &str, compact_id: &str) -> PathBuf {
        self.handoff_session_dir(session_id)
            .join(format!("{compact_id}.prompt.md"))
    }

    /// Find the most recent handoff .md file for a session.
    pub fn latest_handoff(&self, session_id: &str) -> Option<PathBuf> {
        let dir = self.handoff_session_dir(session_id);
        let entries = std::fs::read_dir(dir).ok()?;
        let mut files: Vec<PathBuf> = entries
            .filter_map(|e| e.ok())
            .map(|e| e.path())
            .filter(|p| {
                p.extension().map(|e| e == "md").unwrap_or(false)
                    && !p
                        .file_stem()
                        .and_then(|s| s.to_str())
                        .map(|s| s.ends_with(".packet") || s.ends_with(".prompt"))
                        .unwrap_or(false)
            })
            .collect();
        files.sort();
        files.pop()
    }
}

impl DailySummarySubPaths {
    pub fn ensure_dirs(&self) -> std::io::Result<()> {
        std::fs::create_dir_all(&self.daily_root)?;
        Ok(())
    }

    pub fn packet_path(&self, date: &str) -> PathBuf {
        self.daily_root.join(format!("{date}.packet.json"))
    }

    pub fn prompt_path(&self, date: &str) -> PathBuf {
        self.daily_root.join(format!("{date}.prompt.md"))
    }

    pub fn summary_path(&self, date: &str) -> PathBuf {
        self.daily_root.join(format!("{date}.summary.md"))
    }
}

impl MemoryRuntimeSubPaths {
    pub fn ensure_dirs(&self) -> Result<(), String> {
        let dirs = [
            &self.memory_root,
            &self.packets_dir,
            &self.packets.packet_buffers_dir,
            &self.packets.packet_backlog_dir,
            &self.runs.digestion_jobs_dir,
            &self.runs.model_warmup_runs_dir,
            &self.vector_dir,
            &self.runs_dir,
            &self.runs.digestion_runs_dir,
            &self.time_index_dir,
        ];
        for dir in dirs {
            std::fs::create_dir_all(dir)
                .map_err(|e| format!("create dir {} failed: {e}", dir.display()))?;
        }
        Ok(())
    }

    pub fn branch_path(&self, relative: &str) -> PathBuf {
        self.branches_dir.join(relative)
    }

    pub fn chunk_path(&self, chunk_id: &str) -> PathBuf {
        self.chunks_dir.join(format!("{chunk_id}.md"))
    }

    pub fn dream_path(&self, date_str: &str) -> PathBuf {
        self.dreams_dir.join(format!("{date_str}.md"))
    }

    pub fn sleep_run_path(&self, date_str: &str, run_id: &str) -> PathBuf {
        self.sleep_runs_dir
            .join(date_str)
            .join(format!("{run_id}.json"))
    }

    pub fn skill_candidate_path(&self, date_slug: &str) -> PathBuf {
        self.skill_candidates_dir.join(format!("{date_slug}.md"))
    }

    pub fn list_branch_files(&self) -> Result<Vec<PathBuf>, String> {
        let mut result = Vec::new();
        if !self.branches_dir.exists() {
            return Ok(result);
        }
        collect_md_recursive(&self.branches_dir, &mut result)?;
        result.sort();
        Ok(result)
    }

    pub fn list_chunk_files(&self) -> Result<Vec<PathBuf>, String> {
        let mut result = Vec::new();
        if !self.chunks_dir.exists() {
            return Ok(result);
        }
        for entry in std::fs::read_dir(&self.chunks_dir)
            .map_err(|e| format!("read chunks dir failed: {e}"))?
        {
            let entry = entry.map_err(|e| format!("read chunk entry failed: {e}"))?;
            let path = entry.path();
            if path.extension().map(|e| e == "md").unwrap_or(false) {
                result.push(path);
            }
        }
        result.sort();
        Ok(result)
    }
}

impl From<CuratorSpoolSubPaths> for cozmio_memory::utils::paths::CuratorSpoolSubPaths {
    fn from(local: CuratorSpoolSubPaths) -> Self {
        Self {
            root: local.root,
            state_path: local.state_path,
            status_path: local.status_path,
            runs_dir: local.runs_dir,
        }
    }
}

impl From<CuratorSubPaths> for cozmio_memory::utils::paths::CuratorSubPaths {
    fn from(local: CuratorSubPaths) -> Self {
        Self {
            memory_root: local.memory_root,
            memory_curator_root: local.memory_curator_root,
            ledger_file: local.ledger_file,
            spool: local.spool.into(),
        }
    }
}

impl From<MemoryRecallSubPaths> for cozmio_memory::utils::paths::MemoryRecallSubPaths {
    fn from(local: MemoryRecallSubPaths) -> Self {
        Self {
            traces_dir: local.traces_dir,
            cache_dir: local.cache_dir,
        }
    }
}

impl MemoryRecallSubPaths {
    pub fn ensure_dirs(&self) -> std::io::Result<()> {
        std::fs::create_dir_all(&self.traces_dir)?;
        Ok(())
    }

    pub fn session_trace_path(&self, date: &str, session_id: &str) -> PathBuf {
        self.traces_dir
            .join(date)
            .join(format!("{}.jsonl", session_id))
    }
}

impl SessionSubPaths {
    pub fn ensure_dirs(&self) -> std::io::Result<()> {
        std::fs::create_dir_all(&self.session_dir)?;
        std::fs::create_dir_all(&self.runs_dir)?;
        Ok(())
    }

    pub fn run_jsonl_path_raw(&self, run_id: &str) -> PathBuf {
        self.runs_dir.join(format!("{run_id}.jsonl"))
    }

    pub fn ensure_session_record_raw(&self, thread_id: &str, actor: &str) -> std::io::Result<()> {
        self.ensure_dirs()?;
        if self.session_json.exists() {
            return Ok(());
        }

        let record = crate::runtime::data::sessions::SessionRecord {
            schema_version: 1,
            thread_id: thread_id.to_string(),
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
}

impl ScreenPerceptionSubPaths {
    pub fn ensure_dirs(&self) -> std::io::Result<()> {
        std::fs::create_dir_all(&self.root_dir)?;
        std::fs::create_dir_all(&self.db_dir)?;
        std::fs::create_dir_all(&self.videos_dir)?;
        std::fs::create_dir_all(&self.ocr_lines_dir)?;
        std::fs::create_dir_all(&self.window_activities_dir)?;
        std::fs::create_dir_all(&self.daily_summaries_dir)?;
        Ok(())
    }
}

impl PerceptionSubPaths {
    pub fn from_app_paths(paths: &AppPaths) -> Self {
        paths.perception.clone()
    }
    pub fn ensure_dirs(&self) -> std::io::Result<()> {
        self.screen.ensure_dirs()?;
        std::fs::create_dir_all(&self.events.fact_stream_dir)?;
        std::fs::create_dir_all(&self.events.observer_dir)?;
        std::fs::create_dir_all(&self.interaction)?;
        Ok(())
    }
}

impl StateSubPaths {
    pub fn from_app_paths(paths: &AppPaths) -> Self {
        paths.state.clone()
    }
    pub fn ensure_dirs(&self) -> std::io::Result<()> {
        std::fs::create_dir_all(&self.world)?;
        std::fs::create_dir_all(&self.self_state)?;
        std::fs::create_dir_all(&self.sessions_root)?;
        std::fs::create_dir_all(&self.user_state)?;
        std::fs::create_dir_all(&self.hardware)?;
        Ok(())
    }

    /// Path to world/days/<date>.md
    pub fn day_md_path(&self, date: chrono::NaiveDate) -> PathBuf {
        self.world
            .join("days")
            .join(format!("{}.md", date.format("%Y-%m-%d")))
    }

    /// Path to world/current.md
    pub fn current_md_path(&self) -> PathBuf {
        self.world.join("current.md")
    }

    /// Path to world/time_index/
    pub fn time_index_dir(&self) -> PathBuf {
        self.world.join("time_index")
    }

    /// Session paths under state/self/sessions/<session_id>
    pub fn session_paths(&self, root: impl AsRef<Path>, session_id: &str) -> SessionSubPaths {
        let root = root.as_ref().to_path_buf();
        let session_dir = self.sessions_root.join(session_id);
        let session_json = session_dir.join("session.json");
        let runs_dir = session_dir.join("runs");
        SessionSubPaths {
            root,
            session_dir,
            session_json,
            runs_dir,
        }
    }
}

impl ErrorSubPaths {
    pub fn from_app_paths(paths: &AppPaths) -> Self {
        paths.errors.clone()
    }
    pub fn ensure_dirs(&self) -> std::io::Result<()> {
        std::fs::create_dir_all(&self.ocr_dir)?;
        std::fs::create_dir_all(&self.curator_dir)?;
        std::fs::create_dir_all(&self.memory_dir)?;
        std::fs::create_dir_all(&self.capture_dir)?;
        Ok(())
    }
}

impl OutputSubPaths {
    pub fn from_app_paths(paths: &AppPaths) -> Self {
        paths.output.clone()
    }
    pub fn ensure_dirs(&self) -> std::io::Result<()> {
        std::fs::create_dir_all(&self.logs_dir)?;
        std::fs::create_dir_all(&self.trace_dir)?;
        std::fs::create_dir_all(&self.executors_dir)?;
        std::fs::create_dir_all(&self.audit_dir)?;
        std::fs::create_dir_all(&self.artifacts_dir)?;
        Ok(())
    }

    /// Path to trace/model_runs/<date>.jsonl
    pub fn model_trace_date_path(&self, date: &str) -> PathBuf {
        self.trace_model_runs_dir.join(format!("{date}.jsonl"))
    }

    /// Path to trace/model_runs/today.jsonl
    pub fn model_trace_today_path(&self) -> PathBuf {
        let today = chrono::Utc::now().format("%Y-%m-%d").to_string();
        self.model_trace_date_path(&today)
    }
}

impl CacheSubPaths {
    pub fn from_app_paths(paths: &AppPaths) -> Self {
        paths.cache.clone()
    }
    pub fn ensure_dirs(&self) -> std::io::Result<()> {
        std::fs::create_dir_all(&self.ocr_dir)?;
        std::fs::create_dir_all(&self.temp_dir)?;
        Ok(())
    }
}

impl ConfigSubPaths {
    pub fn from_app_paths(paths: &AppPaths) -> Self {
        paths.config.clone()
    }
    pub fn ensure_dirs(&self) -> std::io::Result<()> {
        std::fs::create_dir_all(&self.dir)?;
        Ok(())
    }
}

fn collect_md_recursive(dir: &Path, result: &mut Vec<PathBuf>) -> Result<(), String> {
    for entry in
        std::fs::read_dir(dir).map_err(|e| format!("read dir {} failed: {e}", dir.display()))?
    {
        let entry = entry.map_err(|e| format!("read entry failed: {e}"))?;
        let path = entry.path();
        if path.is_dir() {
            collect_md_recursive(&path, result)?;
        } else if path.extension().map(|e| e == "md").unwrap_or(false) {
            result.push(path);
        }
    }
    Ok(())
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn app_paths_new_agent_native_layout() {
        let base = PathBuf::from("/tmp/test-cozmio");
        let paths = AppPaths::new(&base);

        assert_eq!(paths.base, base);
        // Perception paths
        assert_eq!(
            paths.perception.screen.db_path,
            PathBuf::from("/tmp/test-cozmio/perception/screen/db/screen_memory.db")
        );
        assert_eq!(
            paths.perception.screen.videos_dir,
            PathBuf::from("/tmp/test-cozmio/perception/screen/videos")
        );
        assert_eq!(
            paths.perception.events.fact_stream_dir,
            PathBuf::from("/tmp/test-cozmio/perception/events/fact_stream")
        );
        // State paths
        assert_eq!(
            paths.state.world,
            PathBuf::from("/tmp/test-cozmio/state/world")
        );
        assert_eq!(
            paths.state.sessions_root,
            PathBuf::from("/tmp/test-cozmio/state/self/sessions")
        );
        // Curator paths
        assert_eq!(
            paths.curator.ledger_file,
            PathBuf::from("/tmp/test-cozmio/memory_curator/consumption.jsonl")
        );
        assert_eq!(
            paths.curator.spool.state_path,
            PathBuf::from("/tmp/test-cozmio/memory/curator_spool/state.json")
        );
        // Recall paths
        assert_eq!(
            paths.memory_runtime.recall.traces_dir,
            PathBuf::from("/tmp/test-cozmio/memory/recall/traces")
        );
        // Output paths
        assert_eq!(
            paths.output.trace_dir,
            PathBuf::from("/tmp/test-cozmio/output/logs/trace")
        );
        assert_eq!(
            paths.output.trace_model_runs_dir,
            PathBuf::from("/tmp/test-cozmio/output/logs/trace/model_runs")
        );
        // Config paths
        assert_eq!(
            paths.config.roots_path,
            PathBuf::from("/tmp/test-cozmio/config/roots.json")
        );
    }

    #[test]
    fn helper_paths_new_layout() {
        let base = PathBuf::from("/tmp/test-cozmio");
        let paths = AppPaths::new(&base);
        let date = chrono::NaiveDate::from_ymd_opt(2026, 6, 18).unwrap();
        assert!(paths.state.day_md_path(date).ends_with("2026-06-18.md"));
        assert!(paths
            .memory_runtime
            .recall
            .session_trace_path("2026-06-18", "s1")
            .ends_with("s1.jsonl"));
        assert!(paths
            .context_compactor
            .session_dir("session-1")
            .ends_with("session-1"));
        assert!(paths
            .daily_summary
            .packet_path("2026-06-18")
            .ends_with("2026-06-18.packet.json"));
        assert!(paths
            .daily_summary
            .prompt_path("2026-06-18")
            .ends_with("2026-06-18.prompt.md"));
        assert!(paths
            .context_compactor
            .summary_path("session-1", "compact-1")
            .ends_with("compact-1.summary.md"));
        assert!(paths
            .context_compactor
            .handoff_md_path("session-1", "handoff-1")
            .ends_with("handoff-1.md"));
        assert!(paths
            .output
            .model_trace_date_path("2026-06-18")
            .ends_with("2026-06-18.jsonl"));
        assert!(paths
            .memory_runtime
            .sleep_run_path("2026-06-18", "run-1")
            .ends_with("run-1.json"));
    }

    #[test]
    fn ensure_all_dirs_creates_new_agent_native_dirs() {
        let tmp = tempfile::tempdir().unwrap();
        let paths = AppPaths::new(tmp.path());
        paths.ensure_all_dirs().unwrap();
        // Perception directories
        assert!(paths.perception.screen.db_dir.is_dir());
        assert!(paths.perception.screen.videos_dir.is_dir());
        assert!(paths.perception.events.fact_stream_dir.is_dir());
        assert!(paths.perception.interaction.is_dir());
        // State directories
        assert!(paths.state.world.is_dir());
        assert!(paths.state.self_state.is_dir());
        assert!(paths.state.sessions_root.is_dir());
        // Error directories
        assert!(paths.errors.ocr_dir.is_dir());
        assert!(paths.errors.curator_dir.is_dir());
        // Output directories
        assert!(paths.output.logs_dir.is_dir());
        assert!(paths.output.audit_dir.is_dir());
        // Cache directories
        assert!(paths.cache.ocr_dir.is_dir());
        assert!(paths.cache.temp_dir.is_dir());
        // Curator directories
        assert!(paths.curator.spool.runs_dir.is_dir());
        // Memory runtime directories
        assert!(paths.memory_runtime.packets.packet_buffers_dir.is_dir());
        assert!(paths.memory_runtime.runs.digestion_jobs_dir.is_dir());
        // Lazy dirs not created
        assert!(!paths.memory_runtime.chunks_dir.exists());
        assert!(!paths.memory_runtime.packets.packet_cursors_dir.exists());
        assert!(!paths.memory_runtime.workspace.workspace_root.exists());
        assert!(!paths.memory_runtime.write_audit_dir.exists());
    }

    #[test]
    fn ensure_all_dirs_does_not_create_deprecated_dirs() {
        let tmp = tempfile::tempdir().unwrap();
        let paths = AppPaths::new(tmp.path());
        paths.ensure_all_dirs().unwrap();

        // Old directories must NOT be created by ensure_all_dirs
        assert!(
            !tmp.path().join("agents").is_dir(),
            "agents/ directory should not be created"
        );
        assert!(
            !tmp.path().join("hardware").is_dir(),
            "hardware/ directory should not be created"
        );
        assert!(
            !tmp.path().join("evaluation").is_dir(),
            "evaluation/ directory should not be created"
        );
        assert!(
            !tmp.path().join("screen_memory").is_dir(),
            "screen_memory/ directory should not be created"
        );
        assert!(
            !tmp.path().join("fact_stream").is_dir(),
            "fact_stream/ directory should not be created"
        );
        assert!(
            !tmp.path().join("world").is_dir(),
            "world/ directory should not be created"
        );
        assert!(
            !tmp.path().join("sessions").is_dir(),
            "sessions/ directory should not be created"
        );
        assert!(
            !tmp.path().join("recall_agent").is_dir(),
            "recall_agent/ directory should not be created"
        );
        assert!(
            !tmp.path().join("trace-ledger").is_dir(),
            "trace-ledger/ directory should not be created"
        );
        assert!(
            !tmp.path().join("gui_uia").is_dir(),
            "gui_uia/ directory should not be created"
        );
        assert!(
            !tmp.path().join("traces").is_dir(),
            "traces/ directory should not be created"
        );
    }

    #[test]
    fn perception_sub_paths_from_app_paths() {
        let base = PathBuf::from("/tmp/test-cozmio");
        let paths = AppPaths::new(&base);
        let perception = PerceptionSubPaths::from_app_paths(&paths);
        assert_eq!(
            perception.screen.db_dir,
            PathBuf::from("/tmp/test-cozmio/perception/screen/db")
        );
        assert_eq!(
            perception.events.fact_stream_dir,
            PathBuf::from("/tmp/test-cozmio/perception/events/fact_stream")
        );
        assert_eq!(
            perception.interaction,
            PathBuf::from("/tmp/test-cozmio/perception/interaction")
        );
    }
}
