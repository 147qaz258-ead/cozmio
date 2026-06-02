//! Stage 1 Runtime Report Writer.
//!
//! Writes `verification/stage1/report.json` with mechanical evidence
//! that the Recall Agent main loop is anchored and project memory is consumed.
//!
//! All fields are mechanical facts — no semantic interpretation.
//!
//! Anchors:
//! - `docs/superpowers/plans/2026-06-01-stage1-06-main-loop-anchor-and-project-memory-plan.md` RP-1

use std::path::{Path, PathBuf};

/// Mechanical report written after each Recall send.
#[derive(Debug, Clone, serde::Serialize)]
pub struct Stage1Report {
    /// Always "recall_agent" for Stage 1.
    pub main_loop_anchor: String,
    /// Always "recall_send_message".
    pub entry_command: String,
    /// Session ULID.
    pub session_id: String,
    /// Whether context_bundle::build was called.
    pub context_bundle_built: bool,
    /// Absolute path to context_spine.md (legacy, or empty if missing).
    pub context_spine_path: String,
    /// Absolute path to memory/spine.md (or empty if missing).
    pub spine_path: String,
    /// Absolute path to memory/tree_index.json (or empty if missing).
    pub tree_index_path: String,
    /// Number of branches in the tree index.
    pub branch_count: usize,
    /// Number of chunks in the tree index.
    pub chunk_count: usize,
    /// Absolute path to project.md (or empty if missing).
    pub project_memory_path: String,
    /// Tool names called during this turn.
    pub tools_called: Vec<String>,
    /// Whether the reactor produced a final assistant message.
    pub final_answer_present: bool,
    /// Timestamp (RFC 3339).
    pub timestamp: String,
    /// Absolute path to the model run trace file (or empty if missing).
    pub model_run_trace_path: String,
    /// Number of events written to the model run trace for this turn.
    pub model_run_trace_event_count: u32,
    /// Status of the last model run event (e.g. "complete", "empty_completion").
    pub last_model_run_status: String,
    /// Error layer of the last model run event (e.g. "model", "none").
    pub last_model_error_layer: String,
    // ---- World freshness facts (RP-5) ----
    /// Absolute path to world/current.md.
    pub world_current_path: String,
    /// mtime of world/current.md (RFC 3339).
    pub world_current_mtime: String,
    /// generated_at from world/current.md frontmatter.
    pub world_current_generated_at: String,
    /// Whether world/current.md mtime is within 2 minutes.
    pub world_current_fresh: bool,
    /// Whether fact_stream snapshots.jsonl mtime is within 2 minutes.
    pub fact_stream_fresh: bool,
    /// Whether screen_memory.db mtime is within 10 minutes.
    pub screen_memory_fresh: bool,
    /// Timestamp of the latest memory_curator run (RFC 3339, or empty).
    pub memory_curator_last_run: String,
    /// Number of actions in the latest memory_curator run.
    pub memory_curator_last_actions_count: usize,
    /// Path to the latest memory_curator run digest (or empty).
    pub memory_curator_last_digest_path: String,
}

/// Write the stage1 report to disk. Creates parent directories if needed.
///
/// Returns the path written, or an error string.
pub fn write_stage1_report(
    verification_dir: &Path,
    report: &Stage1Report,
) -> Result<std::path::PathBuf, String> {
    let stage1_dir = verification_dir.join("stage1");
    std::fs::create_dir_all(&stage1_dir)
        .map_err(|e| format!("create stage1 dir: {e}"))?;

    let report_path = stage1_dir.join("report.json");
    let json = serde_json::to_string_pretty(report)
        .map_err(|e| format!("serialize report: {e}"))?;

    // Atomic write: tmp + rename.
    let tmp_path = stage1_dir.join(".report.json.tmp");
    std::fs::write(&tmp_path, &json)
        .map_err(|e| format!("write tmp report: {e}"))?;
    std::fs::rename(&tmp_path, &report_path)
        .map_err(|e| format!("rename report: {e}"))?;

    log::info!(
        "[stage1_report] wrote report to {}",
        report_path.display()
    );
    Ok(report_path)
}

/// Build a report from mechanical facts available at session time.
pub fn build_report(
    session_id: &str,
    data_dir: &Path,
    context_bundle_built: bool,
    tools_called: Vec<String>,
    final_answer_present: bool,
) -> Stage1Report {
    build_report_with_model_run_trace(
        session_id,
        data_dir,
        context_bundle_built,
        tools_called,
        final_answer_present,
        None,
        0,
    )
}

/// Build a report with optional model run trace information.
pub fn build_report_with_model_run_trace(
    session_id: &str,
    data_dir: &Path,
    context_bundle_built: bool,
    tools_called: Vec<String>,
    final_answer_present: bool,
    model_run_trace_path: Option<&std::path::Path>,
    model_run_trace_event_count: u32,
) -> Stage1Report {
    let memory_root = data_dir.join("memory");

    let old_spine = memory_root.join("context_spine.md");
    let context_spine_path = if old_spine.exists() {
        old_spine.display().to_string()
    } else {
        String::new()
    };

    let new_spine = memory_root.join("spine.md");
    let spine_path = if new_spine.exists() {
        new_spine.display().to_string()
    } else {
        String::new()
    };

    // Read tree index for branch/chunk counts
    let tree_index_path_buf = memory_root.join("tree_index.json");
    let (tree_index_path, branch_count, chunk_count) =
        if let Ok(data) = std::fs::read_to_string(&tree_index_path_buf) {
            if let Ok(idx) = serde_json::from_str::<serde_json::Value>(&data) {
                let bc = idx
                    .get("branches")
                    .and_then(|b| b.as_array())
                    .map(|a| a.len())
                    .unwrap_or(0);
                let cc = idx
                    .get("chunks")
                    .and_then(|b| b.as_array())
                    .map(|a| a.len())
                    .unwrap_or(0);
                (tree_index_path_buf.display().to_string(), bc, cc)
            } else {
                (String::new(), 0, 0)
            }
        } else {
            (String::new(), 0, 0)
        };

    let project_path = memory_root.join("project.md");
    let project_memory_path = if project_path.exists() {
        project_path.display().to_string()
    } else {
        String::new()
    };

    let now = chrono::Local::now();
    let timestamp = now.to_rfc3339_opts(chrono::SecondsFormat::Secs, false);

    let (mrt_path, last_status, last_error_layer) = if let Some(p) = model_run_trace_path {
        let path_str = p.display().to_string();
        // Read the last event to get status/error_layer.
        let (last_status, last_error_layer) =
            if let Ok(Some(event)) = crate::model_run_trace::last_event_with_status(p, "complete") {
                (event.status, event.error_layer)
            } else if let Ok(Some(event)) = crate::model_run_trace::last_event_with_status(p, "empty_completion") {
                (event.status, event.error_layer)
            } else if let Ok(Some(event)) = crate::model_run_trace::last_event_with_status(p, "provider_error") {
                (event.status, event.error_layer)
            } else if let Ok(Some(event)) = crate::model_run_trace::last_event_with_status(p, "max_steps") {
                (event.status, event.error_layer)
            } else {
                (String::new(), String::new())
            };
        (path_str, last_status, last_error_layer)
    } else {
        (String::new(), String::new(), String::new())
    };

    // ---- World freshness facts (RP-5) ----
    let world_root = data_dir.join("world");
    let current_md = world_root.join("current.md");

    let (world_current_path_str, world_current_mtime_str, world_current_generated_at_str, world_current_fresh) =
        if current_md.exists() {
            let path_str = current_md.display().to_string();
            let meta = std::fs::metadata(&current_md).ok();
            let mtime = meta
                .as_ref()
                .and_then(|m| m.modified().ok())
                .map(|t| {
                    let dt: chrono::DateTime<chrono::Local> = t.into();
                    dt.to_rfc3339_opts(chrono::SecondsFormat::Secs, false)
                })
                .unwrap_or_default();
            let fresh = meta
                .as_ref()
                .and_then(|m| m.modified().ok())
                .map(|t| {
                    t.elapsed()
                        .map(|d| d.as_secs() < 120)
                        .unwrap_or(false)
                })
                .unwrap_or(false);
            let generated_at = std::fs::read_to_string(&current_md)
                .ok()
                .and_then(|c| {
                    c.lines().take(20).find_map(|line| {
                        line.strip_prefix("generated_at:")
                            .map(|v| v.trim().to_string())
                    })
                })
                .unwrap_or_default();
            (path_str, mtime, generated_at, fresh)
        } else {
            (String::new(), String::new(), String::new(), false)
        };

    let today = chrono::Local::now().format("%Y-%m-%d").to_string();
    let fact_stream_path = data_dir.join("fact_stream").join(&today).join("snapshots.jsonl");
    let fact_stream_fresh = std::fs::metadata(&fact_stream_path)
        .ok()
        .and_then(|m| m.modified().ok())
        .map(|t| t.elapsed().map(|d| d.as_secs() < 120).unwrap_or(false))
        .unwrap_or(false);

    let sm_db_path = data_dir.join("screen_memory").join("screen_memory.db");
    let screen_memory_fresh = std::fs::metadata(&sm_db_path)
        .ok()
        .and_then(|m| m.modified().ok())
        .map(|t| t.elapsed().map(|d| d.as_secs() < 600).unwrap_or(false))
        .unwrap_or(false);

    // Latest curator run digest.
    let runs_dir = data_dir.join("memory").join("curator_runs");
    let (curator_last_run, curator_last_actions, curator_last_digest) =
        find_latest_curator_run(&runs_dir);

    Stage1Report {
        main_loop_anchor: "recall_agent".to_string(),
        entry_command: "recall_send_message".to_string(),
        session_id: session_id.to_string(),
        context_bundle_built,
        context_spine_path,
        spine_path,
        tree_index_path,
        branch_count,
        chunk_count,
        project_memory_path,
        tools_called,
        final_answer_present,
        timestamp,
        model_run_trace_path: mrt_path,
        model_run_trace_event_count,
        last_model_run_status: last_status,
        last_model_error_layer: last_error_layer,
        world_current_path: world_current_path_str,
        world_current_mtime: world_current_mtime_str,
        world_current_generated_at: world_current_generated_at_str,
        world_current_fresh,
        fact_stream_fresh,
        screen_memory_fresh,
        memory_curator_last_run: curator_last_run,
        memory_curator_last_actions_count: curator_last_actions,
        memory_curator_last_digest_path: curator_last_digest,
    }
}

/// Build and write `verification/stage1/context_view.md` — a snapshot of
/// the final system prompt plus context bundle for one test send.
///
/// This is the "what did the model see" artifact. It calls the same
/// `build_system_prompt_for_send` that the real Recall path uses, then
/// writes it to disk for inspection.
///
/// The output:
/// - Includes: spine, project.md, world/current.md sections.
/// - Excludes: provider API keys, raw huge day files, forbidden semantic fields.
pub fn write_context_view(
    data_dir: &Path,
    verification_dir: &Path,
    session_id: &str,
) -> Result<std::path::PathBuf, String> {
    // Build the same prompt the real send() path uses.
    let prompt =
        crate::recall_agent::session::build_system_prompt_for_send_with_session(data_dir, session_id);

    // Build the context bundle separately for the view.
    let bundle =
        crate::recall_agent::context_bundle::build_context_bundle_for_session(data_dir, session_id);

    let memory_root = data_dir.join("memory");
    let spine_path = memory_root.join("context_spine.md");
    let project_path = memory_root.join("project.md");

    let now = chrono::Local::now();
    let timestamp = now.to_rfc3339_opts(chrono::SecondsFormat::Secs, false);

    let mut md = String::new();
    md.push_str("# Stage 1 Context View\n\n");
    md.push_str(&format!("generated_at: {}\n", timestamp));
    md.push_str(&format!("session_id: {}\n", session_id));
    md.push_str(&format!("data_dir: {}\n\n", data_dir.display()));

    // Spine status.
    md.push_str("## Context Spine Status\n\n");
    if spine_path.exists() {
        let meta = std::fs::metadata(&spine_path).ok();
        let mtime = meta
            .as_ref()
            .and_then(|m| m.modified().ok())
            .map(|t| {
                let dt: chrono::DateTime<chrono::Local> = t.into();
                dt.format("%Y-%m-%d %H:%M:%S").to_string()
            })
            .unwrap_or_else(|| "unknown".to_string());
        let size = meta.as_ref().map(|m| m.len()).unwrap_or(0);
        md.push_str(&format!(
            "- path: {}\n- mtime: {}\n- size: {} bytes\n",
            spine_path.display(),
            mtime,
            size
        ));
    } else {
        md.push_str("- （context_spine.md 不存在）\n");
    }

    // Project memory status.
    md.push_str("\n## Project Memory Status\n\n");
    if project_path.exists() {
        let meta = std::fs::metadata(&project_path).ok();
        let mtime = meta
            .as_ref()
            .and_then(|m| m.modified().ok())
            .map(|t| {
                let dt: chrono::DateTime<chrono::Local> = t.into();
                dt.format("%Y-%m-%d %H:%M:%S").to_string()
            })
            .unwrap_or_else(|| "unknown".to_string());
        let char_count = std::fs::read_to_string(&project_path)
            .map(|c| c.chars().count())
            .unwrap_or(0);
        md.push_str(&format!(
            "- path: {}\n- mtime: {}\n- char_count: {}\n- injected_full: {}\n",
            project_path.display(),
            mtime,
            char_count,
            char_count <= crate::project_memory::PROJECT_MEMORY_INJECT_MAX_BYTES
        ));
    } else {
        md.push_str("- （project.md 不存在）\n");
    }

    // Context bundle snapshot.
    md.push_str("\n## Context Bundle Snapshot\n\n");
    md.push_str("```\n");
    md.push_str(&bundle);
    md.push_str("\n```\n");

    // Sanitized system prompt (strip any potential API keys).
    md.push_str("\n## System Prompt (sanitized)\n\n");
    let sanitized = sanitize_prompt(&prompt);
    md.push_str("```\n");
    md.push_str(&sanitized);
    md.push_str("\n```\n");

    // Write.
    let stage1_dir = verification_dir.join("stage1");
    std::fs::create_dir_all(&stage1_dir)
        .map_err(|e| format!("create stage1 dir: {e}"))?;
    let view_path = stage1_dir.join("context_view.md");
    let tmp_path = stage1_dir.join(".context_view.md.tmp");
    std::fs::write(&tmp_path, &md)
        .map_err(|e| format!("write tmp context view: {e}"))?;
    std::fs::rename(&tmp_path, &view_path)
        .map_err(|e| format!("rename context view: {e}"))?;

    log::info!("[stage1_report] wrote context_view to {}", view_path.display());
    Ok(view_path)
}

/// Sanitize a prompt string by removing potential API keys and tokens.
/// Replaces any Bearer token or long hex strings with [REDACTED].
fn sanitize_prompt(prompt: &str) -> String {
    let mut result = prompt.to_string();
    // Redact Bearer tokens.
    if let Ok(re) = regex::Regex::new(r"Bearer [A-Za-z0-9_\-]{20,}") {
        result = re.replace_all(&result, "Bearer [REDACTED]").to_string();
    }
    // Redact long hex strings (potential tokens).
    if let Ok(re) = regex::Regex::new(r"[0-9a-fA-F]{32,}") {
        result = re.replace_all(&result, "[REDACTED_HEX]").to_string();
    }
    result
}

// ---- Curator run digest lookup (RP-5) ----

/// Find the latest curator run digest in `memory/curator_runs/`.
/// Returns (timestamp, actions_count, digest_path) or empty defaults.
fn find_latest_curator_run(runs_dir: &Path) -> (String, usize, String) {
    let entries = match std::fs::read_dir(runs_dir) {
        Ok(e) => e,
        Err(_) => return (String::new(), 0, String::new()),
    };
    let mut files: Vec<PathBuf> = entries
        .filter_map(|e| e.ok())
        .map(|e| e.path())
        .filter(|p| p.extension().map(|e| e == "md").unwrap_or(false))
        .collect();
    files.sort();
    let latest = match files.pop() {
        Some(p) => p,
        None => return (String::new(), 0, String::new()),
    };

    let content = match std::fs::read_to_string(&latest) {
        Ok(c) => c,
        Err(_) => return (String::new(), 0, latest.display().to_string()),
    };

    let mut timestamp = String::new();
    let mut actions_count = 0;
    for line in content.lines() {
        if let Some(v) = line.strip_prefix("timestamp:") {
            timestamp = v.trim().to_string();
        }
        if let Some(v) = line.strip_prefix("actions_count:") {
            actions_count = v.trim().parse().unwrap_or(0);
        }
    }

    (timestamp, actions_count, latest.display().to_string())
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn build_report_has_correct_anchor() {
        let tmp = tempfile::tempdir().unwrap();
        let report = build_report("test-session", tmp.path(), true, vec![], false);
        assert_eq!(report.main_loop_anchor, "recall_agent");
        assert_eq!(report.entry_command, "recall_send_message");
        assert_eq!(report.session_id, "test-session");
    }

    #[test]
    fn build_report_detects_project_memory_path() {
        let tmp = tempfile::tempdir().unwrap();
        let memory = tmp.path().join("memory");
        std::fs::create_dir_all(&memory).unwrap();
        std::fs::write(memory.join("project.md"), "# Project\n").unwrap();

        let report = build_report("s1", tmp.path(), true, vec![], false);
        assert!(
            !report.project_memory_path.is_empty(),
            "should detect project.md"
        );
        assert!(report.project_memory_path.contains("project.md"));
    }

    #[test]
    fn build_report_empty_project_memory_when_missing() {
        let tmp = tempfile::tempdir().unwrap();
        let report = build_report("s1", tmp.path(), true, vec![], false);
        assert!(
            report.project_memory_path.is_empty(),
            "should be empty when project.md doesn't exist"
        );
    }

    #[test]
    fn build_report_detects_spine_path() {
        let tmp = tempfile::tempdir().unwrap();
        let memory = tmp.path().join("memory");
        std::fs::create_dir_all(&memory).unwrap();
        std::fs::write(memory.join("context_spine.md"), "# Spine\n").unwrap();

        let report = build_report("s1", tmp.path(), true, vec![], false);
        assert!(!report.context_spine_path.is_empty());
    }

    #[test]
    fn build_report_records_tools_called() {
        let tmp = tempfile::tempdir().unwrap();
        let tools = vec!["grep_screen".to_string(), "read_screen".to_string()];
        let report = build_report("s1", tmp.path(), true, tools, true);
        assert_eq!(report.tools_called.len(), 2);
        assert!(report.final_answer_present);
    }

    #[test]
    fn write_stage1_report_creates_file() {
        let tmp = tempfile::tempdir().unwrap();
        let report = build_report("s1", tmp.path(), true, vec![], true);
        let path = write_stage1_report(tmp.path(), &report).unwrap();
        assert!(path.exists());
        let content = std::fs::read_to_string(&path).unwrap();
        let parsed: serde_json::Value = serde_json::from_str(&content).unwrap();
        assert_eq!(parsed["main_loop_anchor"], "recall_agent");
        assert_eq!(parsed["session_id"], "s1");
    }

    #[test]
    fn build_report_has_timestamp() {
        let tmp = tempfile::tempdir().unwrap();
        let report = build_report("s1", tmp.path(), false, vec![], false);
        assert!(!report.timestamp.is_empty());
        // Should be RFC 3339 format.
        assert!(report.timestamp.contains("T"));
    }

    #[test]
    fn write_context_view_creates_file() {
        let tmp = tempfile::tempdir().unwrap();
        let verification = tmp.path().join("verification");
        let path = write_context_view(tmp.path(), &verification, "sess-1").unwrap();
        assert!(path.exists());
        let content = std::fs::read_to_string(&path).unwrap();
        assert!(content.contains("Stage 1 Context View"));
        assert!(content.contains("sess-1"));
    }

    #[test]
    fn write_context_view_includes_spine_status() {
        let tmp = tempfile::tempdir().unwrap();
        let memory = tmp.path().join("memory");
        std::fs::create_dir_all(&memory).unwrap();
        std::fs::write(memory.join("context_spine.md"), "# Spine\n").unwrap();

        let verification = tmp.path().join("verification");
        let path = write_context_view(tmp.path(), &verification, "sess-1").unwrap();
        let content = std::fs::read_to_string(&path).unwrap();
        assert!(content.contains("Context Spine Status"));
        assert!(content.contains("context_spine.md"));
    }

    #[test]
    fn write_context_view_includes_project_memory_status() {
        let tmp = tempfile::tempdir().unwrap();
        let memory = tmp.path().join("memory");
        std::fs::create_dir_all(&memory).unwrap();
        std::fs::write(memory.join("project.md"), "# Project\n").unwrap();

        let verification = tmp.path().join("verification");
        let path = write_context_view(tmp.path(), &verification, "sess-1").unwrap();
        let content = std::fs::read_to_string(&path).unwrap();
        assert!(content.contains("Project Memory Status"));
        assert!(content.contains("project.md"));
    }

    #[test]
    fn write_context_view_includes_bundle_snapshot() {
        let tmp = tempfile::tempdir().unwrap();
        let verification = tmp.path().join("verification");
        let path = write_context_view(tmp.path(), &verification, "sess-1").unwrap();
        let content = std::fs::read_to_string(&path).unwrap();
        assert!(content.contains("Context Bundle Snapshot"));
        assert!(content.contains("```"));
    }

    #[test]
    fn write_context_view_no_forbidden_fields() {
        let tmp = tempfile::tempdir().unwrap();
        let verification = tmp.path().join("verification");
        let path = write_context_view(tmp.path(), &verification, "sess-1").unwrap();
        let content = std::fs::read_to_string(&path).unwrap();
        for forbidden in [
            "is_oscillating",
            "just_arrived",
            "last_switch_direction",
            "stuck",
            "task_stage",
            "user_intent",
            "workspace_hint",
            "urgency",
            "importance",
            "is_focused",
            "auto_remember_model_output",
        ] {
            assert!(
                !content.contains(forbidden),
                "context view must not contain FORBIDDEN field '{}'",
                forbidden
            );
        }
    }

    #[test]
    fn sanitize_prompt_redacts_bearer_tokens() {
        let prompt = "Authorization: Bearer sk-abcdefghijklmnopqrstuvwxyz1234";
        let sanitized = sanitize_prompt(prompt);
        assert!(sanitized.contains("[REDACTED]"));
        assert!(!sanitized.contains("sk-abcdef"));
    }

    #[test]
    fn build_report_has_world_freshness_fields() {
        let tmp = tempfile::tempdir().unwrap();
        let report = build_report("s1", tmp.path(), true, vec![], false);
        // Fields should exist (even if empty/false when no world files).
        assert!(report.world_current_path.is_empty()); // no world/current.md
        assert!(!report.world_current_fresh);
        assert!(!report.fact_stream_fresh);
        assert!(!report.screen_memory_fresh);
        assert!(report.memory_curator_last_run.is_empty());
        assert_eq!(report.memory_curator_last_actions_count, 0);
    }

    #[test]
    fn build_report_detects_world_current_when_present() {
        let tmp = tempfile::tempdir().unwrap();
        let world = tmp.path().join("world");
        std::fs::create_dir_all(&world).unwrap();
        std::fs::write(world.join("current.md"), "---\ngenerated_at: 2026-06-01T12:00:00Z\n---\n\n## Test\n").unwrap();

        let report = build_report("s1", tmp.path(), true, vec![], false);
        assert!(!report.world_current_path.is_empty());
        assert!(report.world_current_path.contains("current.md"));
        assert!(report.world_current_generated_at.contains("2026-06-01"));
    }

    #[test]
    fn build_report_detects_curator_run_digest() {
        let tmp = tempfile::tempdir().unwrap();
        let runs = tmp.path().join("memory").join("curator_runs");
        std::fs::create_dir_all(&runs).unwrap();
        std::fs::write(
            runs.join("run-001.md"),
            "# Curator Run Digest\n\nrun_id: run-001\ntimestamp: 2026-06-01T12:00:00+08:00\nactions_count: 3\nworld_event_count: 100\n",
        )
        .unwrap();

        let report = build_report("s1", tmp.path(), true, vec![], false);
        assert!(!report.memory_curator_last_run.is_empty());
        assert_eq!(report.memory_curator_last_actions_count, 3);
        assert!(report.memory_curator_last_digest_path.contains("run-001.md"));
    }
}
