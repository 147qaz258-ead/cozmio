//! Legacy compatibility conversions from AppPaths — emptied in Phase 4.
//!
//! All legacy_*() methods have been removed. Call sites should use
//! the new agent-native paths directly:
//!
//! - paths.perception.screen (was paths.screen_memory)
//! - paths.perception.events.fact_stream_dir (was paths.fact_stream)
//! - paths.state.world (was paths.world)
//! - paths.state.sessions_root (was paths.runtime_data.sessions_root)
//! - paths.memory_runtime.recall (was paths.recall)
//! - paths.output.trace_dir / trace_model_runs_dir (was paths.model_trace)
