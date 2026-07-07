//! `TaskUpdate` tool module: update a task in the task list.

pub mod constants {
    pub const TASK_UPDATE_TOOL_NAME: &str = "TaskUpdate";
}

pub mod prompt {
    use once_cell::sync::Lazy;
    use serde_json::{json, Value};

    use super::constants::TASK_UPDATE_TOOL_NAME;

    pub const NAME: &str = TASK_UPDATE_TOOL_NAME;
    pub const DESCRIPTION: &str = "更新任务";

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
                            "description": "要更新的任务 ID"
                        },
                        "subject": {
                            "type": "string",
                            "description": "新任务标题"
                        },
                        "description": {
                            "type": "string",
                            "description": "新任务描述"
                        },
                        "activeForm": {
                            "type": "string",
                            "description": "进行时形式，spinner 显示（如 \"Running tests\"）"
                        },
                        "status": {
                            "type": "string",
                            "enum": ["pending", "in_progress", "completed", "deleted"],
                            "description": "新状态"
                        },
                        "owner": {
                            "type": "string",
                            "description": "新任务负责人"
                        },
                        "addBlocks": {
                            "type": "array",
                            "items": { "type": "string" },
                            "description": "此任务阻塞的任务 ID 列表"
                        },
                        "addBlockedBy": {
                            "type": "array",
                            "items": { "type": "string" },
                            "description": "阻塞此任务的任务 ID 列表"
                        },
                        "metadata": {
                            "type": "object",
                            "description": "合并到任务的元数据键，设为 null 删除该键"
                        }
                    },
                    "required": ["taskId", "status"]
                }
            }
        })
    });

    pub const PROMPT: &str = r#"
使用此工具更新任务列表中的任务。

## 何时使用

**标记任务为已完成：**
- 完成了任务描述的工作
- 任务不再需要或已被替代
- 完成分配给你的任务后务必标记
- 完成后调用 TaskList 查找下一个任务

- 只有完全完成时才标记为 completed
- 遇到错误、阻塞或无法完成时，保持 in_progress
- 被阻塞时，创建新任务描述需要解决的问题
- 以下情况不要标记为 completed：
  - 测试失败
  - 实现不完整
  - 遇到未解决的错误
  - 找不到必要的文件或依赖

**删除任务：**
- 任务不再相关或创建错误时
- 设置 status 为 `deleted` 永久删除任务

**更新任务详情：**
- 需求变更或更清晰时
- 建立任务间依赖时

## 可更新字段

- **status**：任务状态（见下方状态流转）
- **subject**：更改任务标题（祈使句，如 "Run tests"）
- **description**：更改任务描述
- **activeForm**：进行时形式，spinner 显示（如 "Running tests"）
- **owner**：更改任务负责人（agent 名称）
- **metadata**：合并元数据键（设为 null 删除该键）
- **addBlocks**：标记此任务完成后才能开始的任务
- **addBlockedBy**：标记必须先完成的任务

## 状态流转

状态进度：`pending` -> `in_progress` -> `completed`

使用 `deleted` 永久删除任务。

## 示例

开始工作时标记为进行中：
```json
{"taskId": "1", "status": "in_progress"}
```

完成后标记为已完成：
```json
{"taskId": "1", "status": "completed"}
```

删除任务：
```json
{"taskId": "1", "status": "deleted"}
```

认领任务：
```json
{"taskId": "1", "owner": "my-name"}
```

设置任务依赖：
```json
{"taskId": "2", "addBlockedBy": ["1"]}
```
"#;
}

pub mod task_update_tool {
    use serde_json::Value;

    use super::constants::TASK_UPDATE_TOOL_NAME;
    use super::prompt;
    use crate::tool_def::{ToolCapability, ToolDef, ToolExecutionKind};
    use crate::{ToolContext, ToolError};

    pub struct TaskUpdateTool;

    impl ToolDef for TaskUpdateTool {
        fn name(&self) -> &'static str {
            TASK_UPDATE_TOOL_NAME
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
            ToolCapability::Write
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
                .get("taskId")
                .and_then(|v| v.as_str())
                .ok_or_else(|| ToolError::new("invalid_argument", "taskId is required"))?;

            let status = args
                .get("status")
                .and_then(|v| v.as_str())
                .ok_or_else(|| ToolError::new("invalid_argument", "status is required"))?
                .to_string();

            let mut store = app_state.tasks.lock().map_err(|e| {
                ToolError::new("internal_error", format!("task store lock failed: {e}"))
            })?;

            if store.update(task_id, status) {
                Ok(serde_json::json!({
                    "status": "updated",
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

pub use constants::TASK_UPDATE_TOOL_NAME;
pub use task_update_tool::TaskUpdateTool;
