//! `TaskStop` tool module: stop a running background task.

pub mod prompt {
    use once_cell::sync::Lazy;
    use serde_json::{json, Value};

    pub const TASK_STOP_TOOL_NAME: &str = "TaskStop";
    pub const NAME: &str = TASK_STOP_TOOL_NAME;
    pub const DESCRIPTION: &str = "停止后台运行任务";

    pub static SPEC: Lazy<Value> = Lazy::new(|| {
        json!({
            "type": "function",
            "function": {
                "name": NAME,
                "description": DESCRIPTION,
                "parameters": {
                    "type": "object",
                    "properties": {
                        "task_id": {
                            "type": "string",
                            "description": "要停止的后台任务 ID"
                        }
                    }
                }
            }
        })
    });

    pub const PROMPT: &str = r#"
- 按 ID 停止正在运行的后台任务
- 接受 task_id 参数标识要停止的任务
- 返回成功或失败状态
- 需要终止长时间运行的任务时使用此工具
"#;
}

pub mod task_stop_tool {
    use serde_json::Value;

    use super::prompt;
    use crate::tool_def::{ToolCapability, ToolDef, ToolExecutionKind};
    use crate::{ToolContext, ToolError};

    pub struct TaskStopTool;

    impl ToolDef for TaskStopTool {
        fn name(&self) -> &'static str {
            prompt::TASK_STOP_TOOL_NAME
        }

        fn description(&self) -> &'static str {
            prompt::DESCRIPTION
        }

        fn spec(&self) -> &'static once_cell::sync::Lazy<Value> {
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

        fn is_concurrency_safe(&self) -> bool {
            false
        }

        fn execute(&self, ctx: &ToolContext, args: &Value) -> Result<Value, ToolError> {
            let app_state = ctx.app_state.as_ref().ok_or_else(|| {
                ToolError::new("invalid_argument", "AppState not available in this context")
            })?;

            let task_id = args
                .get("task_id")
                .and_then(|v| v.as_str())
                .ok_or_else(|| ToolError::new("invalid_argument", "task_id is required"))?;

            let mut store = app_state.tasks.lock().map_err(|e| {
                ToolError::new("internal_error", format!("task store lock failed: {e}"))
            })?;

            if store.stop(task_id) {
                Ok(serde_json::json!({
                    "status": "stopped",
                    "id": task_id
                }))
            } else {
                Err(ToolError::new(
                    "not_found",
                    format!("task not found: {task_id}"),
                ))
            }
        }
    }
}

pub use prompt::TASK_STOP_TOOL_NAME;
pub use task_stop_tool::TaskStopTool;
