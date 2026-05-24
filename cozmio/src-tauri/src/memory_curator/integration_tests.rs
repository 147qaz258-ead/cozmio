//! Integration tests for the Curator flywheel 5 steps (spec §11.2).
//!
//! Strategy: simulate the tool_call sequence that the model SHOULD emit
//! for each scenario, dispatch them via memory_curator::tools::dispatch,
//! and assert filesystem + ledger state. We do NOT call real ollama —
//! that is deferred to a later phase per spec §14 line 1 ("use fixture,
//! not live recording") and the project's "no live model gate" policy.
//!
//! Each test sets up:
//!   - tempdir for memory_root and recall traces_dir
//!   - pre-existing memory state (some tests write a few starter md files)
//!   - a fixture jsonl trace file simulating Recall agent session output
//! Then it:
//!   - constructs CuratorPaths + RecallAgentPaths from tempdir
//!   - directly invokes a tool_call sequence via tools::dispatch (async)
//!   - asserts: file existence, file content, status fields

use crate::memory_curator::{evidence_ref, paths::CuratorPaths, tools};
use crate::recall_agent::paths::RecallAgentPaths;
use serde_json::json;
use std::fs;
use std::path::PathBuf;

/// Helper: create tempdir-based CuratorPaths and pre-create the 6 top-level dirs.
fn setup_curator_paths() -> (tempfile::TempDir, CuratorPaths) {
    let tmp = tempfile::tempdir().expect("tempdir");
    let p = CuratorPaths::from_data_dir(tmp.path());
    p.ensure_dirs().expect("ensure_dirs curator");
    (tmp, p)
}

/// Helper: build RecallAgentPaths under the same tempdir root.
fn setup_recall_paths(tmp: &tempfile::TempDir) -> RecallAgentPaths {
    let p = RecallAgentPaths::from_data_dir(tmp.path());
    p.ensure_dirs().expect("ensure_dirs recall");
    p
}

/// Helper: write a fixture trace file under <traces_dir>/<date>/<sid>.jsonl.
fn write_fixture_trace(
    recall_paths: &RecallAgentPaths,
    date: &str,
    session_id: &str,
    lines: &[&str],
) -> PathBuf {
    let dir = recall_paths.traces_dir.join(date);
    fs::create_dir_all(&dir).expect("create dated trace dir");
    let path = dir.join(format!("{}.jsonl", session_id));
    let content = lines.join("\n") + "\n";
    fs::write(&path, content).expect("write fixture trace");
    path
}

// ============================================================================
// Test 1 — 飞轮第 1 步：写入新记忆
// User asks "Cozmio Box 用什么硬件好", Recall recommends RK3588, user
// thumbs_up. Curator should write a new md under decisions/ with evidence.
// ============================================================================

#[tokio::test]
async fn flywheel_step_1_write_new_memory_from_trace() {
    let (tmp, paths) = setup_curator_paths();
    let recall_paths = setup_recall_paths(&tmp);

    // Fixture trace: user accepts a Recall-cited hardware decision.
    let _ = write_fixture_trace(
        &recall_paths,
        "2026-05-22",
        "s_rk3588",
        &[
            r#"{"event":"SessionStart","ts_ms":1716387800000,"session_id":"s_rk3588","model":"qwen3-vl:4b","provider":"ollama","cozmio_version":"0.1.0"}"#,
            r#"{"event":"UserMessage","ts_ms":1716387810000,"text":"Cozmio Box 用什么硬件好?"}"#,
            r#"{"event":"AgentResponse","ts_ms":1716387900000,"text":"建议 RK3588 [frame_id:01HX7Z3K9P6V8N2Q4R5T6Y7U8W]","evidence_refs":["[frame_id:01HX7Z3K9P6V8N2Q4R5T6Y7U8W]"],"no_evidence_warning":false}"#,
            r#"{"event":"UserFeedback","ts_ms":1716387910000,"feedback":"thumbs_up"}"#,
            r#"{"event":"SessionEnd","ts_ms":1716387920000,"end_reason":"user_close"}"#,
        ],
    );

    // Simulate the model: Curator reads the trace, then writes a new decisions/ md.
    let read_result = tools::dispatch(
        "read_trace",
        &json!({"session_id":"s_rk3588","from_event_idx":0,"limit":10}),
        &paths,
        &recall_paths,
    )
    .await
    .expect("read_trace should succeed");
    assert_eq!(read_result["found"], true);
    assert!(
        read_result["events"]
            .as_array()
            .expect("events array")
            .len()
            >= 4
    );

    let write_result = tools::dispatch(
        "write_memory",
        &json!({
            "path": "decisions/2026-05-22-cozmio-box-rk3588.md",
            "content": "# 决定使用 RK3588 作为 Cozmio Box 硬件\n\n用户在 2026-05-22 询问硬件选型,Recall 推荐 RK3588,用户认可.\n\n**证据**:\n- [frame_id:01HX7Z3K9P6V8N2Q4R5T6Y7U8W]\n\n**置信度**: 0.85\n**状态**: accepted\n",
            "operation": "create",
        }),
        &paths,
        &recall_paths,
    )
    .await
    .expect("write_memory should succeed");
    assert_eq!(write_result["ok"], true);
    assert_eq!(write_result["operation"], "create");
    assert!(write_result["evidence_refs_count"].as_u64().unwrap_or(0) >= 1);

    // Filesystem assertions
    let md = paths
        .memory_root
        .join("decisions")
        .join("2026-05-22-cozmio-box-rk3588.md");
    assert!(
        md.exists(),
        "decisions/2026-05-22-cozmio-box-rk3588.md should exist"
    );
    let content = fs::read_to_string(&md).expect("read written md");
    assert!(content.contains("RK3588"));
    assert!(evidence_ref::count_evidence_refs(&content) >= 1);
}

// ============================================================================
// Test 2 — 飞轮第 2 步：发现新证据更新现有记忆
// Pre-existing md "用户偏好 Rust" under preferences/. Trace shows the user
// reports more Rust work. Curator greps, finds match, writes update.
// ============================================================================

#[tokio::test]
async fn flywheel_step_2_update_existing_memory_with_new_evidence() {
    let (tmp, paths) = setup_curator_paths();
    let recall_paths = setup_recall_paths(&tmp);

    // Pre-existing memory
    let existing = paths
        .memory_root
        .join("preferences")
        .join("language-rust.md");
    fs::write(
        &existing,
        "# 用户偏好 Rust\n\n基于早期对话观察.\n\n**证据**:\n- [frame_id:01HX0000000000000000000001]\n",
    )
    .expect("seed existing preference md");

    // Fixture trace: user reports more Rust activity
    let _ = write_fixture_trace(
        &recall_paths,
        "2026-05-22",
        "s_rust_use",
        &[
            r#"{"event":"UserMessage","ts_ms":1716388000000,"text":"我刚才在 Rust 里写了 30 分钟代码"}"#,
            r#"{"event":"AgentResponse","ts_ms":1716388050000,"text":"已观察 [frame_id:01HX0000000000000000000099]","evidence_refs":["[frame_id:01HX0000000000000000000099]"],"no_evidence_warning":false}"#,
        ],
    );

    // grep_memory locates existing
    let grep_result = tools::dispatch(
        "grep_memory",
        &json!({"query":"Rust","type_filter":"preferences","limit":10}),
        &paths,
        &recall_paths,
    )
    .await
    .expect("grep_memory should succeed");
    assert!(grep_result["count"].as_u64().unwrap_or(0) >= 1);
    let hit_path = grep_result["hits"][0]["path"]
        .as_str()
        .expect("first hit has path")
        .to_string();
    assert_eq!(hit_path, "preferences/language-rust.md");

    // Update with new evidence
    let new_content = "# 用户偏好 Rust\n\n基于早期对话观察.\n\n**证据**:\n- [frame_id:01HX0000000000000000000001]\n- [frame_id:01HX0000000000000000000099]\n\n**更新**: 2026-05-22 用户报告写了 30 分钟 Rust\n";
    let write_result = tools::dispatch(
        "write_memory",
        &json!({"path": hit_path, "content": new_content, "operation": "update"}),
        &paths,
        &recall_paths,
    )
    .await
    .expect("write_memory update should succeed");
    assert_eq!(write_result["ok"], true);
    assert_eq!(write_result["operation"], "update");

    let reread = fs::read_to_string(&existing).expect("re-read updated md");
    assert!(reread.contains("01HX0000000000000000000099"));
    assert!(evidence_ref::count_evidence_refs(&reread) >= 2);
}

// ============================================================================
// Test 3 — 飞轮第 3 步：发现冲突 supersede 过期记忆
// memory has decision A. Trace shows the user switched to B. Curator
// supersedes A with B; old file gets marker, new file is created.
// ============================================================================

#[tokio::test]
async fn flywheel_step_3_supersede_on_conflict() {
    let (tmp, paths) = setup_curator_paths();
    let recall_paths = setup_recall_paths(&tmp);

    let old = paths
        .memory_root
        .join("decisions")
        .join("2026-05-15-use-plan-a.md");
    fs::write(
        &old,
        "# 决定方案 A\n\n[frame_id:01HX0000000000000000000A01]\n",
    )
    .expect("seed plan A");

    let _ = write_fixture_trace(
        &recall_paths,
        "2026-05-22",
        "s_switch_b",
        &[
            r#"{"event":"UserMessage","ts_ms":1716389000000,"text":"我改主意了,决定用方案 B"}"#,
            r#"{"event":"AgentResponse","ts_ms":1716389050000,"text":"OK [frame_id:01HX0000000000000000000B01]","evidence_refs":["[frame_id:01HX0000000000000000000B01]"],"no_evidence_warning":false}"#,
        ],
    );

    let supersede_result = tools::dispatch(
        "supersede_memory",
        &json!({
            "old_path": "decisions/2026-05-15-use-plan-a.md",
            "new_path": "decisions/2026-05-22-use-plan-b.md",
            "new_content": "# 决定方案 B(替代方案 A)\n\n用户在 2026-05-22 改主意.\n\n**证据**:\n- [frame_id:01HX0000000000000000000B01]\n",
            "reason": "用户明确改主意,从 A 改 B",
        }),
        &paths,
        &recall_paths,
    )
    .await
    .expect("supersede should succeed");
    assert_eq!(supersede_result["ok"], true);

    let old_content = fs::read_to_string(&old).expect("re-read old md");
    assert!(
        old_content.contains("superseded_by: decisions/2026-05-22-use-plan-b.md"),
        "old file must carry superseded_by marker, got:\n{}",
        old_content
    );
    assert!(old_content.contains("用户明确改主意"));

    let new = paths
        .memory_root
        .join("decisions")
        .join("2026-05-22-use-plan-b.md");
    assert!(new.exists());
    let new_content = fs::read_to_string(&new).expect("read new plan B md");
    assert!(new_content.contains("方案 B"));
    assert!(evidence_ref::count_evidence_refs(&new_content) >= 1);
}

// ============================================================================
// Test 4 — 飞轮第 4 步：反复使用升级 fact → procedure
// facts/ollama-restart.md exists. Curator promotes it to procedures/.
// (The repeated-reference signal is the Curator's prompt-level judgement;
//  here we only verify the resulting write path through the toolchain.)
// ============================================================================

#[tokio::test]
async fn flywheel_step_4_upgrade_fact_to_procedure() {
    let (tmp, paths) = setup_curator_paths();
    let recall_paths = setup_recall_paths(&tmp);

    let fact = paths.memory_root.join("facts").join("ollama-restart.md");
    fs::write(
        &fact,
        "# Ollama 重启步骤\n\n关闭进程 -> 重新 ollama serve.\n\n[frame_id:01HX0000000000000000000001]\n",
    )
    .expect("seed fact");

    let write_result = tools::dispatch(
        "write_memory",
        &json!({
            "path": "procedures/ollama-stable-operation.md",
            "content": "# 如何稳定运行 Ollama\n\n源自 facts/ollama-restart.md(被多次引用).\n\n1. 关闭进程\n2. 重新 ollama serve\n3. 验证 /api/tags\n\n**证据**:\n- [frame_id:01HX0000000000000000000001]\n- [segment_id:01HX0000000000000000000002]\n\n**升级原因**: facts/ollama-restart.md 在过去 5 次会话中被 Recall 引用\n",
            "operation": "create",
        }),
        &paths,
        &recall_paths,
    )
    .await
    .expect("write procedure should succeed");
    assert_eq!(write_result["ok"], true);

    let proc_md = paths
        .memory_root
        .join("procedures")
        .join("ollama-stable-operation.md");
    assert!(proc_md.exists());
    let content = fs::read_to_string(&proc_md).expect("read promoted procedure");
    assert!(content.contains("ollama-restart.md"));
    assert_eq!(evidence_ref::count_evidence_refs(&content), 2);
}

// ============================================================================
// Test 5 — 飞轮第 5 步：自纠错 (thumbs_down)
// lessons has "用户喜欢深色主题". Trace has thumbs_down + denial text.
// Curator supersedes the bad lesson with a corrected one.
// ============================================================================

#[tokio::test]
async fn flywheel_step_5_self_correct_on_thumbs_down() {
    let (tmp, paths) = setup_curator_paths();
    let recall_paths = setup_recall_paths(&tmp);

    let bad = paths
        .memory_root
        .join("lessons")
        .join("user-prefers-dark.md");
    fs::write(
        &bad,
        "# 用户喜欢深色主题\n\n推断自早期对话.\n\n[frame_id:01HX0000000000000000000B01]\n",
    )
    .expect("seed lesson");

    let _ = write_fixture_trace(
        &recall_paths,
        "2026-05-22",
        "s_correction",
        &[
            r#"{"event":"UserMessage","ts_ms":1716390000000,"text":"我从来没说过我喜欢深色,你怎么这样记的"}"#,
            r#"{"event":"UserFeedback","ts_ms":1716390010000,"feedback":"thumbs_down"}"#,
        ],
    );

    let supersede_result = tools::dispatch(
        "supersede_memory",
        &json!({
            "old_path": "lessons/user-prefers-dark.md",
            "new_path": "lessons/2026-05-22-no-evidence-of-dark-preference.md",
            "new_content": "# 用户否认偏好深色主题\n\n2026-05-22 用户明确反驳早期推断.\n\n**证据**:\n- [frame_id:01HX0000000000000000000C01]\n\n**自纠错**: 替代 lessons/user-prefers-dark.md\n",
            "reason": "用户明确否认,自纠错",
        }),
        &paths,
        &recall_paths,
    )
    .await
    .expect("self-correct supersede should succeed");
    assert_eq!(supersede_result["ok"], true);

    let bad_content = fs::read_to_string(&bad).expect("re-read bad lesson");
    assert!(bad_content.contains("superseded_by:"));
    assert!(bad_content.contains("用户明确否认,自纠错"));

    let new = paths
        .memory_root
        .join("lessons")
        .join("2026-05-22-no-evidence-of-dark-preference.md");
    assert!(new.exists());
}

// ============================================================================
// Test 6 — 多步组合：连续两次 dispatch 在同一 tempdir 互不干扰
// ============================================================================

#[tokio::test]
async fn flywheel_5_steps_in_sequence_compose_correctly() {
    let (tmp, paths) = setup_curator_paths();
    let recall_paths = setup_recall_paths(&tmp);

    // Step 1 — create
    let _ = tools::dispatch(
        "write_memory",
        &json!({
            "path": "decisions/s1.md",
            "content": "S1 [frame_id:01HX0000000000000000000001]",
            "operation": "create",
        }),
        &paths,
        &recall_paths,
    )
    .await
    .expect("step1 create");

    // Step 5 — supersede the just-created file
    let _ = tools::dispatch(
        "supersede_memory",
        &json!({
            "old_path": "decisions/s1.md",
            "new_path": "decisions/s1-revised.md",
            "new_content": "S1 revised [frame_id:01HX0000000000000000000002]",
            "reason": "test compose",
        }),
        &paths,
        &recall_paths,
    )
    .await
    .expect("step5 supersede");

    let old =
        fs::read_to_string(paths.memory_root.join("decisions").join("s1.md")).expect("re-read s1");
    assert!(old.contains("superseded_by:"));
    assert!(paths
        .memory_root
        .join("decisions")
        .join("s1-revised.md")
        .exists());
}
