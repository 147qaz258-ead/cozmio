//! `Skill` tool: invoke a slash-command skill by name.
//!
//! Resolves the skill name through the `SkillLookup` bridge trait
//! injected into `ToolUseContext`. If no skill runtime is available,
//! returns a descriptive error so the caller knows how to fix it.

use once_cell::sync::Lazy;
use serde_json::Value;

use super::super::tool_def::{ToolCapability, ToolDef, ToolExecutionKind};
use super::super::{
    ModelContextMessage, SkillUsageRecord, ToolContext, ToolError, ToolResultEnvelope,
};
use super::prompt;

pub struct SkillTool;

impl ToolDef for SkillTool {
    fn name(&self) -> &'static str {
        prompt::NAME
    }

    fn description(&self) -> &'static str {
        prompt::DESCRIPTION
    }

    fn spec(&self) -> &'static Lazy<Value> {
        &prompt::SPEC
    }

    fn execution(&self) -> ToolExecutionKind {
        ToolExecutionKind::InProcess
    }

    fn capability(&self) -> ToolCapability {
        ToolCapability::Agent
    }

    fn model_visible(&self) -> bool {
        true
    }

    fn execute(&self, ctx: &ToolContext, args: &Value) -> Result<Value, ToolError> {
        let skill_name = args
            .get("skill")
            .and_then(|v| v.as_str())
            .ok_or_else(|| ToolError::new("invalid_argument", "skill name is required"))?;

        if skill_name.is_empty() {
            return Err(ToolError::new(
                "invalid_argument",
                "skill name must not be empty",
            ));
        }

        let skill_args = args.get("args").and_then(|v| v.as_str()).unwrap_or("");

        // Resolve skill through the runtime bridge trait.
        let lookup = ctx.skill_lookup.as_ref().ok_or_else(|| {
            ToolError::new(
                "runtime_unavailable",
                "skill runtime not available: SkillLookup not injected into ToolContext",
            )
        })?;

        match lookup.find_skill(skill_name) {
            Some(mut info) => {
                info.content = apply_skill_arguments(&info.content, skill_args);
                let usage = record_skill_usage(ctx, &info.name, skill_args, &info.content);
                let content_chars = info.content.chars().count();
                let arguments_chars = skill_args.chars().count();
                let mut data = serde_json::json!({
                    "status": "skill_resolved",
                    "skill": info.name,
                    "description": info.description,
                    "content_chars": content_chars,
                    "arguments_chars": arguments_chars,
                });
                let mut summary_for_model = serde_json::json!({
                    "status": "skill_resolved",
                    "skill": data["skill"],
                    "description": data["description"],
                    "content_chars": content_chars,
                    "new_messages_count": 1,
                });
                if let Some(usage) = usage {
                    if let Some(obj) = data.as_object_mut() {
                        obj.insert(
                            "usage_recorded".to_string(),
                            serde_json::Value::Bool(usage.ok),
                        );
                        if let Some(error) = usage.error {
                            obj.insert(
                                "usage_record_error".to_string(),
                                serde_json::Value::String(error),
                            );
                        }
                    }
                    if let Some(obj) = summary_for_model.as_object_mut() {
                        obj.insert(
                            "usage_recorded".to_string(),
                            serde_json::Value::Bool(usage.ok),
                        );
                    }
                }
                let envelope = ToolResultEnvelope {
                    data,
                    summary_for_model,
                    new_messages: vec![ModelContextMessage::meta_user(info.content)],
                    context_patch: None,
                    provenance: Some(serde_json::json!({
                        "source": "skill_lookup",
                    })),
                    audit_ref: None,
                };
                serde_json::to_value(envelope).map_err(|err| {
                    ToolError::new(
                        "serialization_failed",
                        format!("failed to serialize skill tool envelope: {}", err),
                    )
                })
            }
            None => Err(ToolError::new(
                "not_found",
                format!("skill not found: {}", skill_name),
            )),
        }
    }
}

struct UsageResult {
    ok: bool,
    error: Option<String>,
}

fn record_skill_usage(
    ctx: &ToolContext,
    skill_name: &str,
    skill_args: &str,
    content: &str,
) -> Option<UsageResult> {
    let recorder = ctx.skill_usage_recorder.as_ref()?;
    let record = SkillUsageRecord {
        skill_name: skill_name.to_string(),
        session_id: ctx.session_id.clone(),
        run_id: ctx.run_id.clone(),
        tool_use_id: ctx.tool_use_id.clone(),
        arguments_chars: skill_args.chars().count(),
        content_chars: content.chars().count(),
    };
    match recorder.record_skill_used(record) {
        Ok(()) => Some(UsageResult {
            ok: true,
            error: None,
        }),
        Err(error) => {
            log::warn!(
                "skill usage recorder failed for skill={}: {}",
                skill_name,
                error
            );
            Some(UsageResult {
                ok: false,
                error: Some(error),
            })
        }
    }
}

fn apply_skill_arguments(content: &str, args: &str) -> String {
    if content.contains("$ARGUMENTS") {
        content.replace("$ARGUMENTS", args.trim())
    } else {
        content.to_string()
    }
}
