//! `TaskCreate` tool module: create a new task in the task list.

pub mod constants {
    pub const TASK_CREATE_TOOL_NAME: &str = "TaskCreate";
}

pub mod prompt {
    use once_cell::sync::Lazy;
    use serde_json::{json, Value};

    use super::constants::TASK_CREATE_TOOL_NAME;

    pub const NAME: &str = TASK_CREATE_TOOL_NAME;
    pub const DESCRIPTION: &str = "创建结构化任务列表";

    pub static SPEC: Lazy<Value> = Lazy::new(|| {
        json!({
            "type": "function",
            "function": {
                "name": NAME,
                "description": DESCRIPTION,
                "parameters": {
                    "type": "object",
                    "properties": {
                        "subject": {
                            "type": "string",
                            "description": "任务标题（祈使句，如 \"Fix authentication bug in login flow\"）"
                        },
                        "description": {
                            "type": "string",
                            "description": "任务详细说明"
                        },
                        "activeForm": {
                            "type": "string",
                            "description": "进行时形式，在 spinner 中显示（如 \"Fixing authentication bug\"）"
                        },
                        "metadata": {
                            "type": "object",
                            "additionalProperties": { "type": "string" },
                            "description": "附加到任务的任意元数据"
                        }
                    },
                    "required": ["subject", "description"]
                }
            }
        })
    });

    pub const PROMPT: &str = r#"
使用此工具为当前编码会话创建结构化任务列表，帮助跟踪进度、组织复杂任务。

## 何时使用

- 复杂多步骤任务——需要 3 个以上独立步骤
- 非平凡复杂任务——需要仔细规划或多步操作
- 规划模式——创建任务列表跟踪工作
- 用户明确要求任务列表
- 用户提供多个任务（编号或逗号分隔）
- 收到新指令后——立即捕获用户需求为任务
- 开始工作时——先标记为 in_progress 再动手
- 完成任务后——标记完成并添加新发现的后续任务

## 何时不使用

- 只有一个简单直接的任务
- 任务微不足道，跟踪无组织价值
- 3 步以内即可完成的简单任务
- 纯对话或信息查询

## 任务字段

- **subject**：简短祈使句标题（如 "Fix authentication bug in login flow"）
- **description**：需要完成什么
- **activeForm**（可选）：进行时形式，spinner 显示（如 "Fixing authentication bug"），省略则显示 subject

所有任务创建时状态为 `pending`。

## 提示

- 创建主题明确、具体的任务
- 创建后用 TaskUpdate 设置依赖（blocks/blockedBy）
- 先检查 TaskList 避免创建重复任务
"#;
}

pub mod task_create_tool {
    use serde_json::Value;

    use super::constants::TASK_CREATE_TOOL_NAME;
    use super::prompt;
    use crate::tool_def::{ToolCapability, ToolDef, ToolExecutionKind};
    use crate::{ToolContext, ToolError};

    pub struct TaskCreateTool;

    impl ToolDef for TaskCreateTool {
        fn name(&self) -> &'static str {
            TASK_CREATE_TOOL_NAME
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

            let id = args
                .get("subject")
                .and_then(|v| v.as_str())
                .ok_or_else(|| ToolError::new("invalid_argument", "subject is required"))?
                .to_string();

            let description = args
                .get("description")
                .and_then(|v| v.as_str())
                .ok_or_else(|| ToolError::new("invalid_argument", "description is required"))?
                .to_string();

            let mut store = app_state.tasks.lock().map_err(|e| {
                ToolError::new("internal_error", format!("task store lock failed: {e}"))
            })?;
            store.create(id.clone(), description);

            Ok(serde_json::json!({
                "status": "created",
                "id": id
            }))
        }
    }
}

pub use constants::TASK_CREATE_TOOL_NAME;
pub use task_create_tool::TaskCreateTool;
