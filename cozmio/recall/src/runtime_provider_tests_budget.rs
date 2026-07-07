use super::*;

#[test]
fn estimate_tokens_cjk_heavy() {
    let text = "你好世界这是一个测试"; // 10 CJK chars
    let tokens = estimate_tokens(text);
    assert_eq!(tokens, 10, "Each CJK char should be ~1 token");
}

#[test]
fn estimate_tokens_latin() {
    let text = "Hello world test"; // 16 chars / 4 = 4 tokens
    let tokens = estimate_tokens(text);
    assert_eq!(tokens, 4, "Latin text should be ~4 chars/token");
}

#[test]
fn estimate_tokens_mixed() {
    let text = "Hello 你好"; // 6 Latin chars (incl space) / 4 = 1 + 2 CJK = 3
    let tokens = estimate_tokens(text);
    assert_eq!(tokens, 3, "Mixed text: 1 Latin token + 2 CJK tokens");
}

#[test]
fn read_head_returns_none_for_missing_file() {
    let result = read_head(Path::new("/nonexistent/file.md"), 10);
    assert!(result.is_none());
}

#[test]
fn read_head_limits_lines() {
    let tmp = tempfile::tempdir().unwrap();
    let file = tmp.path().join("test.md");
    std::fs::write(&file, "line1\nline2\nline3\nline4\nline5\n").unwrap();
    let result = read_head(&file, 3).unwrap();
    assert_eq!(result, "line1\nline2\nline3");
}

#[test]
fn read_head_unlimited_lines() {
    let tmp = tempfile::tempdir().unwrap();
    let file = tmp.path().join("test.md");
    std::fs::write(&file, "line1\nline2\nline3\n").unwrap();
    let result = read_head(&file, usize::MAX).unwrap();
    assert_eq!(result, "line1\nline2\nline3\n");
}

#[test]
fn truncate_to_token_budget_no_truncation_when_under() {
    let text = "short text";
    let (result, truncated) = truncate_to_token_budget(text, 100);
    assert_eq!(result, text);
    assert!(!truncated);
}

#[test]
fn truncate_to_token_budget_truncates_when_over() {
    let text = "line1\nline2\nline3\nline4\nline5\n";
    // Each "lineN" is ~5 chars / 4 = 1 token, so 5 lines ≈ 5 tokens
    let (result, truncated) = truncate_to_token_budget(text, 3);
    assert!(result.lines().count() <= 3);
    assert!(truncated);
}

#[test]
fn truncate_to_token_budget_preserves_line_boundaries() {
    let text = "hello world\nthis is line two\nand three";
    let (result, _) = truncate_to_token_budget(text, 3);
    // Should not cut mid-line
    for line in result.lines() {
        assert!(!line.is_empty(), "no empty lines from mid-cut");
    }
}

#[test]
fn build_resident_content_uses_default_identity_when_missing() {
    let tmp = tempfile::tempdir().unwrap();
    let ctx = build_resident_content(tmp.path(), None);
    let identity = ctx
        .contents
        .iter()
        .find(|c| c.section_tag == "identity")
        .unwrap();
    // RP-7: minimal template is just "# Identity\n"
    assert!(identity.body.contains("# Identity"));
}

#[test]
fn build_resident_content_uses_existing_identity() {
    let tmp = tempfile::tempdir().unwrap();
    let memory = tmp.path().join("memory");
    std::fs::create_dir_all(&memory).unwrap();
    std::fs::write(
        memory.join("identity.md"),
        "# Custom Identity\n\nMy agent.\n",
    )
    .unwrap();

    let ctx = build_resident_content(tmp.path(), None);
    let identity = ctx
        .contents
        .iter()
        .find(|c| c.section_tag == "identity")
        .unwrap();
    assert!(identity.body.contains("Custom Identity"));
    assert!(!identity.body.contains("你是 Cozmio")); // still true — minimal template has no Chinese
}

#[test]
fn build_resident_content_includes_working_memory() {
    let tmp = tempfile::tempdir().unwrap();
    let memory = tmp.path().join("memory");
    std::fs::create_dir_all(&memory).unwrap();
    std::fs::write(memory.join("working.md"), "Current task: testing.\n").unwrap();

    let ctx = build_resident_content(tmp.path(), None);
    let working = ctx
        .contents
        .iter()
        .find(|c| c.section_tag == "working-memory")
        .unwrap();
    assert!(working.body.contains("testing"));
}

#[test]
fn build_resident_content_uses_perceive() {
    // RP-3-3: today-evidence and long-term-facts must use perceive(),
    // not direct world/days or screen_memory queries.
    // This test verifies the function compiles and runs with perceive()
    // by checking that when screen_memory.db has data, today-evidence
    // is populated from perceive(PerceptionScope::Today, ...).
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
                "Test Window",
                "test.exe",
                format!("{}T10:00:00", today),
                format!("{}T10:05:00", today),
                300i64,
                "OCR text from perceive test",
                1.0f64,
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
        "Should have today-evidence section when screen_memory.db has data"
    );
    // perceive(PerceptionScope::Today) produces "# Today" heading
    assert!(
        today_section.unwrap().body.contains("Today"),
        "today-evidence should come from perceive(PerceptionScope::Today), got: {:?}",
        today_section.unwrap().body
    );
}
