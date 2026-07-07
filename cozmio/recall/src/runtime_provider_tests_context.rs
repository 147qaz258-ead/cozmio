use super::*;
#[test]
fn build_resident_content_no_world_days_fallback() {
    // RP-3-3: state/world/days *.md files must NOT be read as fallback.
    // Even if state/world/days file exists, it should NOT appear in today-evidence.
    let tmp = tempfile::tempdir().unwrap();
    // Create a state/world/days file (the old fallback path)
    let today = chrono::Utc::now().format("%Y-%m-%d").to_string();
    let days = tmp.path().join("state").join("world").join("days");
    std::fs::create_dir_all(&days).unwrap();
    std::fs::write(
        days.join(format!("{}.md", today)),
        "This is from state/world/days fallback and should NOT appear.\n",
    )
    .unwrap();

    // No screen_memory.db → perceive() returns empty → no today-evidence section
    let ctx = build_resident_content(tmp.path(), None);
    let today_section = ctx
        .contents
        .iter()
        .find(|c| c.section_tag == "today-evidence");
    assert!(
        today_section.is_none(),
        "Should NOT have today-evidence from state/world/days fallback, got: {:?}",
        today_section
    );
}

#[test]
fn today_evidence_from_window_activities() {
    // RP-3-3: today-evidence comes from window_activities table via perceive(),
    // not from world/days *.md files.
    let tmp = tempfile::tempdir().unwrap();
    let screen_dir = tmp.path().join("perception").join("screen");
    std::fs::create_dir_all(&screen_dir).unwrap();
    let db_path = screen_dir.join("screen_memory.db");
    let conn = rusqlite::Connection::open(&db_path).unwrap();
    conn.execute_batch(
        "CREATE TABLE IF NOT EXISTS window_activities (
                activity_id TEXT PRIMARY KEY,
                window_title TEXT NOT NULL,
                process_name TEXT,
                start_time TEXT NOT NULL,
                end_time TEXT NOT NULL,
                duration_seconds INTEGER NOT NULL DEFAULT 0,
                ocr_summary TEXT,
                activity_score REAL,
                created_at TEXT NOT NULL
            );
            CREATE TABLE IF NOT EXISTS daily_summaries (
                summary_id TEXT PRIMARY KEY,
                date TEXT NOT NULL UNIQUE,
                summary_text TEXT NOT NULL,
                key_activities TEXT,
                created_at TEXT NOT NULL,
                verified INTEGER NOT NULL DEFAULT 0
            );",
    )
    .unwrap();
    let today = chrono::Utc::now().format("%Y-%m-%d").to_string();
    conn.execute(
            "INSERT INTO window_activities (activity_id, window_title, process_name, start_time, end_time, duration_seconds, ocr_summary, activity_score, created_at) VALUES (?1, ?2, ?3, ?4, ?5, ?6, ?7, ?8, ?9)",
            rusqlite::params![
                "test-act-1",
                "VS Code - main.rs",
                "code",
                format!("{}T10:00:00", today),
                format!("{}T10:30:00", today),
                1800i64,
                "fn main() { println!(\"hello\"); }",
                6.0f64,
                chrono::Utc::now().to_rfc3339(),
            ],
        ).unwrap();
    drop(conn);

    let ctx = build_resident_content(tmp.path(), None);
    let today_section = ctx
        .contents
        .iter()
        .find(|c| c.section_tag == "today-evidence");
    assert!(
        today_section.is_some(),
        "Should have today-evidence from window_activities"
    );
    let body = &today_section.unwrap().body;
    // perceive(PerceptionScope::Today) produces "# Today" heading
    assert!(body.contains("Today"), "Should contain Today heading");
    // Should contain the process/window info from window_activities
    assert!(
        body.contains("code") || body.contains("VS Code"),
        "Should contain window activity data, got: {:?}",
        body
    );
}

#[test]
fn build_resident_content_no_today_evidence_when_missing() {
    // RP-3-3: No screen_memory.db → perceive() returns empty → no today-evidence
    let tmp = tempfile::tempdir().unwrap();
    let ctx = build_resident_content(tmp.path(), None);
    let today_section = ctx
        .contents
        .iter()
        .find(|c| c.section_tag == "today-evidence");
    assert!(
        today_section.is_none(),
        "Should not have today-evidence when screen_memory.db missing"
    );
}

#[test]
fn build_resident_content_runtime_state_has_timestamp() {
    let tmp = tempfile::tempdir().unwrap();
    let ctx = build_resident_content(tmp.path(), None);
    assert!(!ctx.runtime_state.now_rfc3339.is_empty());
    // Should look like RFC3339: 2026-06-20T12:34:56Z
    assert!(ctx.runtime_state.now_rfc3339.contains('T'));
    assert!(ctx.runtime_state.now_rfc3339.ends_with('Z'));
}

#[test]
fn build_resident_content_maintenance_guide_when_over_threshold() {
    let tmp = tempfile::tempdir().unwrap();
    let memory = tmp.path().join("memory");
    std::fs::create_dir_all(&memory).unwrap();
    // Write a large working.md to push tokens over 900
    let large_content = "x".repeat(4000); // ~1000 tokens
    std::fs::write(memory.join("working.md"), &large_content).unwrap();

    let ctx = build_resident_content(tmp.path(), None);
    assert!(
        ctx.maintenance_guide.is_some(),
        "Should have maintenance guide when tokens > 900, got estimate: {}",
        ctx.runtime_state.working_token_estimate
    );
    let guide = ctx.maintenance_guide.unwrap();
    assert!(guide.contains("threshold"));
}

#[test]
fn build_resident_content_no_maintenance_guide_when_under_threshold() {
    let tmp = tempfile::tempdir().unwrap();
    let ctx = build_resident_content(tmp.path(), None);
    // Default identity is small, should be under 900 tokens
    assert!(
        ctx.maintenance_guide.is_none(),
        "Should not have maintenance guide when tokens <= 900, got estimate: {}",
        ctx.runtime_state.working_token_estimate
    );
}

#[test]
fn build_resident_content_respects_2000_token_budget() {
    let tmp = tempfile::tempdir().unwrap();
    let memory = tmp.path().join("memory");
    std::fs::create_dir_all(&memory).unwrap();

    // Create very large content that would exceed 2000 tokens without budget enforcement
    let large_working = "x".repeat(12000); // ~3000 tokens
    std::fs::write(memory.join("working.md"), &large_working).unwrap();

    let ctx = build_resident_content(tmp.path(), None);

    // Total tokens should not exceed RESIDENT_TOKEN_BUDGET (2000)
    let total_tokens: usize = ctx.contents.iter().map(|c| estimate_tokens(&c.body)).sum();

    // Allow small margin for section tags / XML wrappers not counted in body tokens
    assert!(
        total_tokens <= RESIDENT_TOKEN_BUDGET + 100,
        "Total resident tokens ({}) must not exceed {} + 100 margin",
        total_tokens,
        RESIDENT_TOKEN_BUDGET
    );
}

#[test]
fn build_resident_content_no_forbidden_fields() {
    let tmp = tempfile::tempdir().unwrap();
    let ctx = build_resident_content(tmp.path(), None);
    // Check rendered output for forbidden fields
    let rendered = crate::runtime_context::render::render_resident_context(&ctx);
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
            !rendered.contains(forbidden),
            "Resident context must not contain forbidden field '{}'",
            forbidden
        );
    }
}

#[test]
fn resident_context_does_not_inline_memory_entry_bodies() {
    let tmp = tempfile::tempdir().unwrap();
    let memory = tmp.path().join("memory");
    std::fs::create_dir_all(&memory).unwrap();
    std::fs::write(
        memory.join("memory.db"),
        "根据提供的信息，这段文档似乎是一个关于纸箱煎蛋的教程。",
    )
    .unwrap();

    let ctx = build_resident_content(tmp.path(), Some("你还记得我们之前看过什么"));
    let rendered = crate::runtime_context::render::render_resident_context(&ctx);

    assert!(!rendered.contains("纸箱煎蛋"));
    assert!(ctx
        .contents
        .iter()
        .all(|c| c.section_tag != "long-term-facts" && c.section_tag != "discovery"));
}

#[test]
fn default_identity_has_no_user_preferences() {
    assert!(!DEFAULT_IDENTITY.contains("偏好"));
    assert!(!DEFAULT_IDENTITY.contains("用户喜欢"));
}

// ---- RP-2: adjust_budget tests ----

#[test]
fn adjust_budget_recent_keywords() {
    let budget = adjust_budget(Some("刚才我在做什么"));
    assert_eq!(budget.active_window_tokens, 1000);
}

#[test]
fn adjust_budget_long_term_keywords() {
    let budget = adjust_budget(Some("我以前用过什么编辑器"));
    assert_eq!(budget.long_term_facts_tokens, 1500);
}

#[test]
fn adjust_budget_default() {
    let budget = adjust_budget(None);
    assert_eq!(budget.active_window_tokens, 800);
    assert_eq!(budget.long_term_facts_tokens, 1000);
}

#[test]
fn adjust_budget_english_keywords() {
    let budget = adjust_budget(Some("what was I doing recently"));
    assert_eq!(budget.active_window_tokens, 1000);
}

#[test]
fn adjust_budget_total_does_not_exceed_2000() {
    let cases = [
        adjust_budget(Some("刚才")),
        adjust_budget(Some("以前")),
        adjust_budget(None),
    ];
    for budget in &cases {
        assert!(
            budget.total() <= RESIDENT_TOKEN_BUDGET,
            "Budget total ({}) must not exceed {}, got active={} lt={} disc={}",
            budget.total(),
            RESIDENT_TOKEN_BUDGET,
            budget.active_window_tokens,
            budget.long_term_facts_tokens,
            budget.discovery_tokens,
        );
    }
}
