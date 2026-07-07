//! `TaskGet` tool module: retrieve a task by its ID.

pub mod constants {
    pub const TASK_GET_TOOL_NAME: &str = "TaskGet";
}

pub mod prompt {
    use once_cell::sync::Lazy;
    use serde_json::{json, Value};

    use super::constants::TASK_GET_TOOL_NAME;

    pub const NAME: &str = TASK_GET_TOOL_NAME;
    pub const DESCRIPTION: &str = "按 ID 获取任务详情";

    pub static SPEC: Lazy<Value> = Lazy::new(|| {
        json!({
            "type": "function",
            "function": {
                "name": NAME,
                "description": DESCRIPTION,
                "parameters": {
                    "type": "object",
                    "properties": {
                        "taskId": {
                            "type": "string",
                            "description": "要获取的任务 ID"
                        }
                    },
                    "required": ["taskId"]
                }
            }
        })
    });

    pub const PROMPT: &str = r#"
使用此工具按 ID 从任务列表中获取任务。

## 何时使用

- 开始工作前需要完整描述和上下文
- 了解任务依赖（阻塞了什么、被什么阻塞）
- 被分配任务后，获取完整需求

## 输出

返回完整任务详情：
- **subject**：任务标题
- **description**：详细需求和上下文
- **status**：'pending'、'in_progress' 或 'completed'
- **blocks**：等待此任务完成的其他任务
- **blockedBy**：必须先完成的其他任务

## 提示

- 获取任务后，确认 blockedBy 列表为空再开始工作
- 用 TaskList 查看所有任务摘要
"#;
}

pub mod task_get_tool {
    use serde_json::Value;

    use super::constants::TASK_GET_TOOL_NAME;
    use super::prompt;
    use crate::tool_def::{ToolCapability, ToolDef, ToolExecutionKind};
    use crate::{ToolContext, ToolError};

    pub struct TaskGetTool;

    impl ToolDef for TaskGetTool {
        fn name(&self) -> &'static str {
            TASK_GET_TOOL_NAME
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
            ToolCapability::Read
        }

        fn model_visible(&self) -> bool {
            true
        }

        fn is_concurrency_safe(&self) -> bool {
            true
        }

        fn execute(&self, ctx: &ToolContext, args: &Value) -> Result<Value, ToolError> {
            let app_state = ctx.app_state.as_ref().ok_or_else(|| {
                ToolError::new("invalid_argument", "AppState not available in this context")
            })?;

            let task_id = args
                .get("taskId")
                .and_then(|v| v.as_str())
                .ok_or_else(|| ToolError::new("invalid_argument", "taskId is required"))?;

            let store = app_state.tasks.lock().map_err(|e| {
                ToolError::new("internal_error", format!("task store lock failed: {e}"))
            })?;

            match store.get(task_id) {
                Some(task) => Ok(serde_json::json!({
                    "id": task.id,
                    "description": task.description,
                    "status": task.status,
                })),
                None => Err(ToolError::new(
                    "not_found",
                    format!("task not found: {task_id}"),
                )),
            }
        }
    }
}

pub use constants::TASK_GET_TOOL_NAME;
pub use task_get_tool::TaskGetTool;
