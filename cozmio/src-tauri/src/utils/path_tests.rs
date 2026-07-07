#[cfg(test)]
mod tests {
    use std::path::PathBuf;

    use crate::utils::paths::AppPaths;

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
}
