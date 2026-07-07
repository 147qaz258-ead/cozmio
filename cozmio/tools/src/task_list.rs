//! `TaskList` tool module: list all tasks in the task list.

pub mod constants {
    pub const TASK_LIST_TOOL_NAME: &str = "TaskList";
}

pub mod prompt {
    use once_cell::sync::Lazy;
    use serde_json::{json, Value};

    use super::constants::TASK_LIST_TOOL_NAME;

    pub const NAME: &str = TASK_LIST_TOOL_NAME;
    pub const DESCRIPTION: &str = "列出所有任务";

    pub static SPEC: Lazy<Value> = Lazy::new(|| {
        json!({
            "type": "function",
            "function": {
                "name": NAME,
                "description": DESCRIPTION,
                "parameters": {
                    "type": "object",
                    "properties": {}
                }
            }
        })
    });

    pub const PROMPT: &str = r#"
使用此工具列出任务列表中的所有任务。

## 何时使用

- 查看可用任务（status: 'pending'、无 owner、未被阻塞）
- 检查项目整体进度
- 查找被阻塞、需要解除依赖的任务
- 完成任务后，检查新解锁的工作或认领下一个可用任务
- 有多个可用任务时，按 ID 顺序优先处理（低 ID 优先），较早的任务通常为后续任务提供上下文

## 输出

返回每个任务的摘要：
- **id**：任务标识符（用于 TaskGet、TaskUpdate）
- **subject**：任务简要描述
- **status**：'pending'、'in_progress' 或 'completed'
- **owner**：已分配的 agent 名称，空则表示可认领
- **blockedBy**：必须先解决的未完成任务 ID 列表（有 blockedBy 的任务不能认领直到依赖解除）

用 TaskGet 查看特定任务的完整详情。
"#;
}

pub mod task_list_tool {
    use serde_json::Value;

    use super::constants::TASK_LIST_TOOL_NAME;
    use super::prompt;
    use crate::tool_def::{ToolCapability, ToolDef, ToolExecutionKind};
    use crate::{ToolContext, ToolError};

    pub struct TaskListTool;

    impl ToolDef for TaskListTool {
        fn name(&self) -> &'static str {
            TASK_LIST_TOOL_NAME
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

        fn execute(&self, ctx: &ToolContext, _args: &Value) -> Result<Value, ToolError> {
            let app_state = ctx.app_state.as_ref().ok_or_else(|| {
                ToolError::new("invalid_argument", "AppState not available in this context")
            })?;

            let store = app_state.tasks.lock().map_err(|e| {
                ToolError::new("internal_error", format!("task store lock failed: {e}"))
            })?;

            let tasks: Vec<Value> = store
                .list()
                .iter()
                .map(|t| {
                    serde_json::json!({
                        "id": t.id,
                        "description": t.description,
                        "status": t.status,
                    })
                })
                .collect();

            Ok(serde_json::json!({ "tasks": tasks }))
        }
    }
}

pub use constants::TASK_LIST_TOOL_NAME;
pub use task_list_tool::TaskListTool;
