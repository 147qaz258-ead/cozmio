use super::*;
use crate::logging::{ActionLogger, ActionRecord};
use crate::window_monitor::ProcessContext;
use cozmio_memory::{run_migrations, AgentMemoryStore, Database, EmbeddingProvider, ExperienceSource, MemoryWrite};
use serial_test::serial;
use std::fs;

fn test_logger(name: &str) -> ActionLogger {
    let path = std::env::temp_dir()
        .join(format!("cozmio_prompt_context_{name}"))
        .join("action_log.jsonl");
    if let Some(parent) = path.parent() {
        let _ = fs::remove_dir_all(parent);
        fs::create_dir_all(parent).unwrap();
    }
    ActionLogger::with_path(path)
}

fn record(window_title: &str, action: &str, feedback: Option<&str>) -> ActionRecord {
    ActionRecord {
        timestamp: 1000,
        trace_id: Some(String::from("trace")),
        session_id: None,
        window_title: window_title.to_string(),
        judgment: String::from("CONTINUE"),
        model_text: String::from("帮你继续推进 Cozmio 弹窗质量"),
        status_label: String::from("CONTINUE"),
        confidence_score: 1.0,
        grounds: String::from("test"),
        system_action: action.to_string(),
        content_text: Some(String::from("项目迭代建议")),
        result_text: None,
        error_text: None,
        user_feedback: feedback.map(str::to_string),
        model_name: None,
        captured_at: None,
        call_started_at: None,
        call_duration_ms: None,
        request_source: None,
        has_image: None,
        http_status: None,
        transport_error: None,
    }
}

fn long_record(index: usize) -> ActionRecord {
    let mut record = record(
        &format!("Very long window title for prompt clipping regression {index}"),
        "completed",
        Some("confirmed"),
    );
    record.timestamp = 1000 + index as i64;
    record.trace_id = Some(format!("trace-{index}"));
    record.content_text = Some("x".repeat(900));
    record.result_text = Some("y".repeat(900));
    record
}

fn test_memory_db(name: &str) -> Database {
    let path = std::env::temp_dir().join(format!(
        "cozmio_prompt_context_memory_{name}_{}.db",
        std::process::id()
    ));
    let _ = fs::remove_file(&path);
    let db = Database::new(&path).unwrap();
    run_migrations(&db).unwrap();
    db
}

fn process_context() -> ProcessContext {
    ProcessContext {
        stay_duration_seconds: 42,
        switches_in_last_minute: 2,
        rapid_switch_intervals_under_5s: 0,
        foreground_changed_within_5s: false,
    }
}

struct StaticProvider {
    vector: Vec<f32>,
}

impl EmbeddingProvider for StaticProvider {
    fn embed(&self, _text: &str) -> Result<Vec<f32>, cozmio_memory::MemoryError> {
        Ok(self.vector.clone())
    }

    fn dimension(&self) -> usize {
        self.vector.len()
    }

    fn is_available(&self) -> bool {
        true
    }

    fn model_name(&self) -> &str {
        "live-proof-test-provider"
    }
}

#[test]
fn includes_process_and_recent_feedback() {
    let logger = test_logger("feedback");
    logger
        .log(record(
            "Cozmio - Claude Code",
            "dismissed",
            Some("ui_closed"),
        ))
        .unwrap();

    let context = build_popup_context(
        &logger,
        "Cozmio - Claude Code",
        "Code.exe",
        &ProcessContext {
            stay_duration_seconds: 42,
            switches_in_last_minute: 2,
            rapid_switch_intervals_under_5s: 0,
            foreground_changed_within_5s: false,
        },
    );

    assert!(context.contains("当前窗口已停留约 42 秒"));
    assert!(context.contains("feedback=\"ui_closed\""));
    assert!(context.contains("ui_closed"));
    assert!(!context.contains("检索线索"));
    assert!(!context.contains("弹窗策略"));
}

#[test]
#[serial]
fn current_task_context_is_compiled_before_long_term_memory_and_recall() {
    let temp = tempfile::tempdir().unwrap();
    std::env::set_var("COZMIO_TASK_CONTEXT_DATA_DIR", temp.path());
    crate::task_context_protocol::create_task_context(
        &crate::task_context_protocol::TaskContextCreateRequest {
            task_id: "task-current-overrides-memory".to_string(),
            brief: "Current task brief: produce one Xiaohongshu image set.".to_string(),
            materials: "source://latest-user-feedback".to_string(),
            open_questions: "No open questions.".to_string(),
            source_refs: vec!["source://latest-user-feedback".to_string()],
            created_by: "test".to_string(),
        },
    )
    .unwrap();
    crate::task_context_protocol::append_task_amendment(
        "task-current-overrides-memory",
        "Latest amendment: do not generate Bilibili long-video script.",
        "source://latest-amendment",
    )
    .unwrap();

    let context = build_popup_context_with_recent_and_store(
        &[],
        "Cozmio - Claude Code",
        "Code.exe",
        &process_context(),
        "Old stable memory says generate Xiaohongshu and Bilibili together.",
        None,
        &crate::run_guide::RunGuide::default(),
        None,
        None,
        None,
    );
    std::env::remove_var("COZMIO_TASK_CONTEXT_DATA_DIR");

    assert!(context.contains("【当前任务】"));
    assert!(context.contains("Latest amendment: do not generate Bilibili long-video script."));
    assert!(context.find("【当前任务】") < context.find("【长期记忆】"));
    assert!(context.find("latest_amendments:") < context.find("Old stable memory"));
}

#[test]
fn observer_recall_admits_agent_memory() {
    let db = test_memory_db("agent_memory_only_positive");
    let store = AgentMemoryStore::new(&db);
    store
        .remember_memory(MemoryWrite {
            body: String::from("observer-boundary-agent-memory-token belongs in recall"),
            layer: String::from("reflection"),
            lifecycle: String::from("active"),
            source_refs: vec![String::from("experience:observer-boundary-agent")],
            supersedes_id: None,
            producer: String::from("test-consolidator"),
            expires_at: None,
        })
        .unwrap();

    let context = build_popup_context_with_recent_and_store(
        &[],
        "observer-boundary-agent-memory-token",
        "Code.exe",
        &process_context(),
        "",
        None,
        &crate::run_guide::RunGuide::default(),
        Some(&store),
        None,
        None,
    );

    assert!(context.contains("【记忆召回】"));
    assert!(context.contains("observer-boundary-agent-memory-token"));
}

#[test]
fn observer_recall_does_not_admit_experience_source_as_memory() {
    let db = test_memory_db("experience_source_not_memory");
    let store = AgentMemoryStore::new(&db);
    store
        .insert_experience_source(&ExperienceSource {
            source_ref: String::from("trace-observer-boundary:foreground"),
            timestamp: Some(String::from("2026-05-19T10:00:00Z")),
            trace_id: Some(String::from("trace-observer-boundary")),
            session_id: Some(String::from("session-observer-boundary")),
            event_kind: String::from("foreground_observation"),
            window_title: Some(String::from("Foreground observation window")),
            process_name: Some(String::from("Code.exe")),
            factual_text: String::from(
                "[] Foreground observation observer-boundary-experience-token",
            ),
            raw_ref: Some(String::from("action_log:trace-observer-boundary")),
            artifact_refs_json: String::from("[]"),
        })
        .unwrap();

    let context = build_popup_context_with_recent_and_store(
        &[],
        "Foreground observation",
        "Code.exe",
        &process_context(),
        "",
        None,
        &crate::run_guide::RunGuide::default(),
        Some(&store),
        None,
        None,
    );

    assert!(!context.contains("[] Foreground observation"));
    assert!(!context.contains("observer-boundary-experience-token"));
}

#[test]
fn observer_recall_does_not_admit_recovery_record_as_memory() {
    let temp = tempfile::tempdir().unwrap();
    let recovery_path = temp.path().join("recovery-records.jsonl");
    let record = crate::recovery::RecoveryRecord {
        id: String::from("recovery-observer-boundary"),
        session_id: String::from("session-observer-boundary"),
        failure_type: crate::recovery::FailureType::ExecutorFailed,
        failure_detail: String::from("observer-boundary-recovery-token model error"),
        recovery_action: crate::recovery::RecoveryAction::AskUser,
        recovery_detail: String::from("model call returned a transport error"),
        created_at: String::from("2026-05-19T10:00:00Z"),
        status: String::from("pending"),
    };
    fs::write(
        &recovery_path,
        format!("{}\n", serde_json::to_string(&record).unwrap()),
    )
    .unwrap();
    std::env::set_var("COZMIO_RECOVERY_STORE_PATH", &recovery_path);

    let db = test_memory_db("recovery_record_not_memory");
    let store = AgentMemoryStore::new(&db);
    let context = build_popup_context_with_recent_and_store(
        &[],
        "model error",
        "Code.exe",
        &process_context(),
        "",
        None,
        &crate::run_guide::RunGuide::default(),
        Some(&store),
        None,
        None,
    );

    std::env::remove_var("COZMIO_RECOVERY_STORE_PATH");

    assert!(!context.contains("observer-boundary-recovery-token"));
    assert!(!context.contains("recovery_records"));
}

#[test]
fn action_log_tail_stays_out_of_final_observer_context() {
    let mut recent = vec![record("Cozmio - Claude Code", "failed", None)];
    recent[0].error_text = Some(String::from(
        "模型调用繁忙：当前 memory_consolidation 正在使用模型",
    ));
    let debug = build_popup_context_debug_with_recent_and_store(
        &recent,
        "Cozmio - Claude Code",
        "Code.exe",
        &process_context(),
        "",
        None,
        &crate::run_guide::RunGuide::default(),
        None,
        None,
        None,
    );

    assert!(!debug.final_context.contains("【系统日志】"));
    assert!(!debug.final_context.contains("action_log_tail:"));
    assert!(!debug
        .final_context
        .contains("模型调用繁忙：当前 memory_consolidation"));
    assert!(debug.channels.iter().any(|(channel, content)| {
        channel == "diagnostic_log_not_sent_to_model" && content.contains("action_log_tail:")
    }));
}

#[test]
fn recall_admission_includes_hot_context_feedback_and_memory_debug_metadata() {
    let logger = test_logger("admission");
    logger
        .log(record(
            "Cozmio - Claude Code",
            "dismissed",
            Some("ui_closed"),
        ))
        .unwrap();
    let recent = logger.get_recent_tail(10, ACTION_LOG_TAIL_BYTES).unwrap();
    let db = test_memory_db("admission");
    let store = AgentMemoryStore::new(&db);
    store
        .remember_memory(MemoryWrite {
            body: String::from(
                "Cozmio popup memory flywheel work should preserve source refs and debug metadata.",
            ),
            layer: String::from("reflection"),
            lifecycle: String::from("active"),
            source_refs: vec![String::from("experience:trace-1:popup_dismissed")],
            supersedes_id: None,
            producer: String::from("test-consolidator"),
            expires_at: None,
        })
        .unwrap();

    let context = build_popup_context_with_recent_and_store(
        &recent,
        "Cozmio - Claude Code",
        "Code.exe",
        &ProcessContext {
            stay_duration_seconds: 42,
            switches_in_last_minute: 2,
            rapid_switch_intervals_under_5s: 0,
            foreground_changed_within_5s: false,
        },
        "用户长期偏好：不要让代码硬编码语义，记忆必须可追溯。",
        None,
        &crate::run_guide::RunGuide::default(),
        Some(&store),
        None,
        None,
    );

    assert!(context.contains("【记忆召回】"));
    assert!(context.contains("用户偏好:"));
    assert!(context.contains("用户长期偏好"));
    assert!(context.contains("最近反馈："));
    assert!(context.contains("feedback=\"ui_closed\""));
    assert!(context.contains("相关历史经验："));
    assert!(context.contains("Cozmio popup memory flywheel work"));
}

#[test]
fn recall_admission_excludes_rejected_memory_and_marks_admitted_memory_used() {
    let db = test_memory_db("used");
    let store = AgentMemoryStore::new(&db);
    let active = store
        .remember_memory(MemoryWrite {
            body: String::from("Cozmio memory flywheel active recall metadata."),
            layer: String::from("episode"),
            lifecycle: String::from("active"),
            source_refs: vec![String::from("experience:trace-2:popup_confirmed")],
            supersedes_id: None,
            producer: String::from("test-consolidator"),
            expires_at: None,
        })
        .unwrap();
    let rejected = store
        .remember_memory(MemoryWrite {
            body: String::from("Cozmio memory flywheel rejected recall metadata."),
            layer: String::from("episode"),
            lifecycle: String::from("active"),
            source_refs: vec![String::from("experience:trace-3:popup_cancelled")],
            supersedes_id: None,
            producer: String::from("test-consolidator"),
            expires_at: None,
        })
        .unwrap();
    store
        .reject_with_reason(rejected, Some("test rejection"), "test")
        .unwrap();

    let context = build_popup_context_with_recent_and_store(
        &[],
        "Cozmio memory flywheel",
        "Code.exe",
        &ProcessContext {
            stay_duration_seconds: 1,
            switches_in_last_minute: 0,
            rapid_switch_intervals_under_5s: 0,
            foreground_changed_within_5s: false,
        },
        "",
        None,
        &crate::run_guide::RunGuide::default(),
        Some(&store),
        None,
        None,
    );

    assert!(context.contains("Cozmio memory flywheel active recall metadata."));
    assert!(!context.contains("Cozmio memory flywheel rejected recall metadata."));
    assert_eq!(store.get(active).unwrap().unwrap().used_count, 1);
}

#[test]
fn compact_run_guide_enters_protected_context_when_available() {
    let context = build_popup_context_with_recent_and_store(
        &[],
        "Cozmio memory compaction",
        "Code.exe",
        &ProcessContext {
            stay_duration_seconds: 7,
            switches_in_last_minute: 0,
            rapid_switch_intervals_under_5s: 0,
            foreground_changed_within_5s: false,
        },
        "",
        Some("Use feedback-bearing source refs before proposing executor action."),
        &crate::run_guide::RunGuide::default(),
        None,
        None,
        None,
    );

    assert!(context.contains("操作指南:"));
    assert!(context.contains("Use feedback-bearing source refs"));
}

#[test]
fn recall_admission_survives_action_log_budget_pressure() {
    let recent: Vec<ActionRecord> = (0..MAX_INCLUDED_RECORDS).map(long_record).collect();
    let db = test_memory_db("budget_pressure");
    let store = AgentMemoryStore::new(&db);
    store
        .remember_memory(MemoryWrite {
            body: String::from(
                "Cozmio memory flywheel budget pressure should keep runtime recall admission visible.",
            ),
            layer: String::from("reflection"),
            lifecycle: String::from("active"),
            source_refs: vec![String::from("experience:trace-budget:popup_confirmed")],
            supersedes_id: None,
            producer: String::from("test-consolidator"),
            expires_at: None,
        })
        .unwrap();

    let context = build_popup_context_with_recent_and_store(
        &recent,
        "Cozmio memory flywheel budget pressure",
        "Code.exe",
        &ProcessContext {
            stay_duration_seconds: 99,
            switches_in_last_minute: 1,
            rapid_switch_intervals_under_5s: 0,
            foreground_changed_within_5s: true,
        },
        &"hot stable context must remain independently visible. ".repeat(40),
        None,
        &crate::run_guide::RunGuide::default(),
        Some(&store),
        None,
        None,
    );

    assert!(context.chars().count() <= MAX_CONTEXT_CHARS + 3);
    assert!(context.contains("用户偏好:"));
    assert!(context.contains("【记忆召回】"));
    assert!(context.contains("feedback=\"confirmed\""));
    assert!(context.contains("Cozmio memory flywheel budget pressure"));
    assert!(!context.contains("action_log_tail:"));
}

#[test]
fn recent_feedback_admission_survives_memory_budget_pressure() {
    let mut feedback_record = record(
        "Cozmio memory flywheel feedback priority",
        "dismissed",
        Some("critical_dismiss_feedback_should_remain_visible"),
    );
    feedback_record.trace_id = Some(String::from("trace-critical-feedback"));
    let recent = vec![feedback_record];
    let db = test_memory_db("feedback_priority");
    let store = AgentMemoryStore::new(&db);
    for index in 0..MAX_RECALLED_MEMORIES {
        store
            .remember_memory(MemoryWrite {
                body: format!(
                    "Cozmio memory flywheel feedback priority recalled memory {index}. {}",
                    "long recalled memory body ".repeat(40)
                ),
                layer: String::from("reflection"),
                lifecycle: String::from("active"),
                source_refs: vec![format!("experience:trace-memory-{index}")],
                supersedes_id: None,
                producer: String::from("test-consolidator"),
                expires_at: None,
            })
            .unwrap();
    }

    let context = build_popup_context_with_recent_and_store(
        &recent,
        "Cozmio memory flywheel feedback priority",
        "Code.exe",
        &ProcessContext {
            stay_duration_seconds: 12,
            switches_in_last_minute: 0,
            rapid_switch_intervals_under_5s: 0,
            foreground_changed_within_5s: false,
        },
        "",
        None,
        &crate::run_guide::RunGuide::default(),
        Some(&store),
        None,
        None,
    );

    assert!(context.contains("最近反馈："));
    assert!(context.contains("critical_dismiss_feedback_should_remain_visible"));
    assert!(context.contains("相关历史经验："));
    assert!(context.contains("Cozmio memory flywheel feedback priority recalled memory"));
}

#[test]
fn live_product_proof_feedback_memory_changes_next_prompt_context() {
    let db = test_memory_db("live_product_proof");
    let store = AgentMemoryStore::new(&db);
    let provider = StaticProvider {
        vector: vec![1.0, 0.0, 0.0],
    };
    let process_context = ProcessContext {
        stay_duration_seconds: 15,
        switches_in_last_minute: 1,
        rapid_switch_intervals_under_5s: 0,
        foreground_changed_within_5s: false,
    };

    let before = build_popup_context_with_recent_and_store(
        &[],
        "Windows Explorer - public/images",
        "explorer.exe",
        &process_context,
        "",
        None,
        &crate::run_guide::RunGuide::default(),
        Some(&store),
        None,
        Some(&provider),
    );

    let memory_id = store
        .remember_memory(MemoryWrite {
            body: String::from(
                "Session feedback fact. 用户点击\u{201c}没用\u{201d}：当用户只是查看 public/images 文件夹时，不要建议启动执行端；除非屏幕或日志出现明确错误。",
            ),
            layer: String::from("reflection"),
            lifecycle: String::from("active"),
            source_refs: vec![
                String::from("experience:trace-live-proof:session_feedback_not_useful"),
                String::from("session:session-live-proof-1"),
                String::from("episode:session-live-proof-1"),
                String::from("trace:trace-live-proof-1"),
                String::from("executor_event:event-live-proof-1"),
            ],
            supersedes_id: None,
            producer: String::from("session-feedback-user-click"),
            expires_at: None,
        })
        .unwrap();
    store
        .set_memory_embedding(memory_id, &[1.0, 0.0, 0.0], provider.model_name())
        .unwrap();

    let after = build_popup_context_with_recent_and_store(
        &[],
        "图片目录打不开，文件夹路径显示异常 public images",
        "explorer.exe",
        &process_context,
        "",
        None,
        &crate::run_guide::RunGuide::default(),
        Some(&store),
        None,
        Some(&provider),
    );

    assert_ne!(before, after);
    assert!(!before.contains("不要建议启动执行端"));
    assert!(after.contains("【记忆召回】"));
    assert!(after.contains("不要建议启动执行端"));
    assert_eq!(store.get(memory_id).unwrap().unwrap().used_count, 1);
}

#[test]
fn hot_context_proposal_is_excluded_from_runtime_recall_admission() {
    let db = test_memory_db("exclude_hot_context_proposal");
    let store = AgentMemoryStore::new(&db);
    let provider = StaticProvider {
        vector: vec![1.0, 0.0, 0.0],
    };
    let process_context = ProcessContext {
        stay_duration_seconds: 8,
        switches_in_last_minute: 0,
        rapid_switch_intervals_under_5s: 0,
        foreground_changed_within_5s: false,
    };

    let memory_id = store
        .remember_memory(MemoryWrite {
            body: String::from(
                "Draft hot guide proposal. 当用户打开 public/images 时建议切换到执行端。",
            ),
            layer: String::from("hot_context_proposal"),
            lifecycle: String::from("active"),
            source_refs: vec![String::from("experience:trace-hot-proposal-1")],
            supersedes_id: None,
            producer: String::from("test-consolidator"),
            expires_at: None,
        })
        .unwrap();
    store
        .set_memory_embedding(memory_id, &[1.0, 0.0, 0.0], provider.model_name())
        .unwrap();

    let context = build_popup_context_with_recent_and_store(
        &[],
        "public/images 打不开",
        "explorer.exe",
        &process_context,
        "",
        None,
        &crate::run_guide::RunGuide::default(),
        Some(&store),
        None,
        Some(&provider),
    );

    assert!(!context.contains("【记忆召回】"));
    assert!(!context.contains("hot_context_proposal"));
    assert!(!context.contains("Draft hot guide proposal"));
}

#[test]
fn run_guide_channel_enters_protected_context_when_goal_set() {
    let guide = crate::run_guide::RunGuide {
        current_goal: Some(crate::run_guide::GoalDeclaration {
            body: "实现 RP-CL3 动态运行指南".to_string(),
            source: "user".to_string(),
            created_at: 1000,
            expires_at: None,
        }),
        interruption_preference: Some(crate::run_guide::InterruptionPreference {
            tolerance: crate::run_guide::InterruptionTolerance::Low,
            source: "user".to_string(),
            expires_at: None,
        }),
    };

    let context = build_popup_context_with_recent_and_store(
        &[],
        "Cozmio run guide test",
        "Code.exe",
        &ProcessContext {
            stay_duration_seconds: 10,
            switches_in_last_minute: 0,
            rapid_switch_intervals_under_5s: 0,
            foreground_changed_within_5s: false,
        },
        "",
        None,
        &guide,
        None,
        None,
        None,
    );

    assert!(context.contains("run_guide:"));
    assert!(context.contains("current_goal:"));
    assert!(context.contains("实现 RP-CL3 动态运行指南"));
    assert!(context.contains("interruption_tolerance:"));
    assert!(context.contains("level=low"));
}
