use std::sync::Arc;

use serde_json::json;

use crate::skill::SkillTool;
use crate::tool_def::ToolDef;
use crate::{
    SkillInfo, SkillLookup, SkillUsageRecord, SkillUsageRecorder, ToolContext, ToolResultEnvelope,
};

#[derive(Debug)]
struct FakeSkillLookup;

impl SkillLookup for FakeSkillLookup {
    fn find_skill(&self, skill_name: &str) -> Option<SkillInfo> {
        (skill_name == "build-helper").then(|| SkillInfo {
            name: "build-helper".to_string(),
            description: "Run focused build checks".to_string(),
            content:
                "Base directory for this skill: /tmp/skill\n\n# Build Helper\n\nArgs: $ARGUMENTS"
                    .to_string(),
        })
    }
}

#[derive(Debug, Default)]
struct FakeUsageRecorder {
    records: std::sync::Mutex<Vec<SkillUsageRecord>>,
}

impl SkillUsageRecorder for FakeUsageRecorder {
    fn record_skill_used(&self, record: SkillUsageRecord) -> Result<(), String> {
        self.records.lock().unwrap().push(record);
        Ok(())
    }
}

#[test]
fn resolves_skill_through_injected_lookup() {
    let mut ctx = ToolContext::new(std::path::PathBuf::new());
    ctx.skill_lookup = Some(Arc::new(FakeSkillLookup));

    let result = SkillTool
        .execute(&ctx, &json!({"skill": "build-helper"}))
        .unwrap();
    let envelope: ToolResultEnvelope = serde_json::from_value(result).unwrap();

    assert_eq!(envelope.data["status"], "skill_resolved");
    assert_eq!(envelope.data["skill"], "build-helper");
    assert_eq!(envelope.summary_for_model["skill"], "build-helper");
    assert!(envelope.new_messages[0].content.contains("Build Helper"));
}

#[test]
fn substitutes_arguments_in_skill_content() {
    let mut ctx = ToolContext::new(std::path::PathBuf::new());
    ctx.skill_lookup = Some(Arc::new(FakeSkillLookup));

    let result = SkillTool
        .execute(
            &ctx,
            &json!({"skill": "build-helper", "args": " cargo check "}),
        )
        .unwrap();
    let envelope: ToolResultEnvelope = serde_json::from_value(result).unwrap();

    let content = &envelope.new_messages[0].content;
    assert!(content.contains("Args: cargo check"));
    assert!(!content.contains("$ARGUMENTS"));
}

#[test]
fn records_usage_after_successful_resolution() {
    let recorder = Arc::new(FakeUsageRecorder::default());
    let mut ctx = ToolContext::new(std::path::PathBuf::new());
    ctx.session_id = Some("session-1".to_string());
    ctx.run_id = Some("run-1".to_string());
    ctx.tool_use_id = Some("tool-1".to_string());
    ctx.skill_lookup = Some(Arc::new(FakeSkillLookup));
    ctx.skill_usage_recorder = Some(recorder.clone());

    let result = SkillTool
        .execute(
            &ctx,
            &json!({"skill": "build-helper", "args": "cargo check"}),
        )
        .unwrap();
    let envelope: ToolResultEnvelope = serde_json::from_value(result).unwrap();

    assert_eq!(envelope.data["usage_recorded"], true);
    assert_eq!(envelope.summary_for_model["usage_recorded"], true);
    let records = recorder.records.lock().unwrap();
    assert_eq!(records.len(), 1);
    assert_eq!(records[0].skill_name, "build-helper");
    assert_eq!(records[0].session_id.as_deref(), Some("session-1"));
    assert_eq!(records[0].run_id.as_deref(), Some("run-1"));
    assert_eq!(records[0].tool_use_id.as_deref(), Some("tool-1"));
    assert_eq!(records[0].arguments_chars, "cargo check".chars().count());
    assert!(records[0].content_chars > 0);
}

#[test]
fn envelope_keeps_skill_body_out_of_data_and_summary() {
    let mut ctx = ToolContext::new(std::path::PathBuf::new());
    ctx.skill_lookup = Some(Arc::new(FakeSkillLookup));

    let result = SkillTool
        .execute(&ctx, &json!({"skill": "build-helper"}))
        .unwrap();
    let serialized = serde_json::to_string(&result).unwrap();
    let envelope: ToolResultEnvelope = serde_json::from_value(result).unwrap();
    let data = serde_json::to_string(&envelope.data).unwrap();
    let summary = serde_json::to_string(&envelope.summary_for_model).unwrap();

    assert!(serialized.contains("# Build Helper"));
    assert!(envelope.new_messages[0].content.contains("# Build Helper"));
    assert!(!data.contains("# Build Helper"));
    assert!(!summary.contains("# Build Helper"));
}

#[test]
fn reports_runtime_unavailable_without_lookup() {
    let ctx = ToolContext::new(std::path::PathBuf::new());

    let err = SkillTool
        .execute(&ctx, &json!({"skill": "build-helper"}))
        .unwrap_err();

    assert_eq!(err.error_kind, "runtime_unavailable");
    assert!(err.message.contains("SkillLookup not injected"));
}
