//! `TeamCreate` tool prompt: name + description + JSON schema + prompt text.

use once_cell::sync::Lazy;
use serde_json::{json, Value};

use super::constants::TEAM_CREATE_TOOL_NAME;

pub const NAME: &str = TEAM_CREATE_TOOL_NAME;

/// <= 100 Chinese characters.
pub const DESCRIPTION: &str = "创建多 agent 协作团队，团队与任务列表一一对应";

pub static SPEC: Lazy<Value> = Lazy::new(|| {
    json!({
        "type": "function",
        "function": {
            "name": NAME,
            "description": DESCRIPTION,
            "parameters": {
                "type": "object",
                "properties": {
                    "team_name": {
                        "type": "string",
                        "description": "新团队的名称。"
                    },
                    "description": {
                        "type": "string",
                        "description": "团队描述/目的。"
                    },
                    "agent_type": {
                        "type": "string",
                        "description": "团队负责人的类型/角色（例如 \"researcher\"、\"test-runner\"）。用于团队文件和 agent 间协调。"
                    }
                },
                "required": ["team_name"]
            }
        }
    })
});

pub const PROMPT: &str = r#"# TeamCreate

## 何时使用

在以下情况下主动使用此工具：
- 用户明确要求使用团队、集群或一组 agent
- 用户提到希望 agent 协同工作、协调或协作
- 任务足够复杂，多个 agent 并行工作会更有利（例如构建全栈功能涉及前端和后端工作、重构代码库同时保持测试通过、实施包含研究、规划和编码阶段的多步骤项目）

当不确定任务是否需要团队时，优先创建团队。

## 为队友选择 Agent 类型

通过 Agent 工具生成队友时，根据 agent 任务所需工具选择 `subagent_type`。每种 agent 类型有不同的可用工具集——将 agent 与工作匹配：

- **只读 agent**（如 Explore、Plan）不能编辑或写入文件。只分配研究、搜索或规划任务。不要分配实现工作。
- **全功能 agent**（如 general-purpose）拥有所有工具，包括文件编辑、写入和 bash。用于需要做变更的任务。
- **自定义 agent** 定义在 `.claude/agents/` 中，可能有自己的工具限制。查看其描述了解它们能做什么和不能做什么。

在选择队友的 `subagent_type` 之前，始终查看 Agent 工具提示中列出的 agent 类型描述及其可用工具。

创建新团队来协调多个 agent 在项目上工作。团队与任务列表一一对应（Team = TaskList）。

```
{
  "team_name": "my-project",
  "description": "Working on feature X"
}
```

这会创建：
- 团队文件 `~/.claude/teams/{team-name}/config.json`
- 对应的任务列表目录 `~/.claude/tasks/{team-name}/`

## 团队工作流

1. **创建团队** 使用 TeamCreate — 同时创建团队和其任务列表
2. **创建任务** 使用 Task 工具（TaskCreate、TaskList 等）— 它们自动使用团队的任务列表
3. **生成队友** 使用 Agent 工具的 `team_name` 和 `name` 参数创建加入团队的队友
4. **分配任务** 使用 TaskUpdate 的 `owner` 参数将任务分配给空闲队友
5. **队友处理分配的任务** 并通过 TaskUpdate 标记完成
6. **队友在轮次间空闲** — 每轮后，队友自动空闲并发送通知。重要：对空闲队友保持耐心！不要评论他们的空闲状态，除非确实影响了你的工作。
7. **关闭团队** — 任务完成后，通过 SendMessage 以 `message: {type: "shutdown_request"}` 优雅关闭队友。

## 任务所有权

任务通过 TaskUpdate 的 `owner` 参数分配。任何 agent 都可以通过 TaskUpdate 设置或更改任务所有权。

## 自动消息投递

**重要**：来自队友的消息会自动投递给你。你不需要手动检查收件箱。

生成队友时：
- 他们完成任务或需要帮助时会给你发消息
- 这些消息作为新的对话轮次自动出现（类似用户消息）
- 如果你正忙（轮次中），消息会排队并在你的轮次结束时投递
- 消息等待时 UI 会显示发送者名称的简短通知

消息会自动投递。

报告队友消息时，不需要引用原始消息——它已经渲染给用户了。

## 队友空闲状态

队友在每轮后进入空闲——这完全正常和预期。队友发送消息后立即空闲并不意味着他们完成或不可用。空闲仅意味着他们在等待输入。

- **空闲队友可以接收消息。** 向空闲队友发送消息会唤醒他们，他们会正常处理。
- **空闲通知是自动的。** 系统在队友轮次结束时发送空闲通知。除非你想分配新工作或发送后续消息，否则不需要对空闲通知做出反应。
- **不要将空闲视为错误。** 队友发送消息后进入空闲是正常流程——他们发送了消息，现在在等待回复。
- **对等 DM 可见性。** 当队友向另一个队友发送 DM 时，其空闲通知中会包含简短摘要。这让你了解对等协作情况而无需完整消息内容。你不需要回应这些摘要——它们仅供参考。

## 发现团队成员

队友可以读取团队配置文件来发现其他成员：
- **团队配置位置**：`~/.claude/teams/{team-name}/config.json`

配置文件包含 `members` 数组，每个队友有：
- `name`：人类可读名称（**始终使用此名称**进行消息和任务分配）
- `agentId`：唯一标识符（仅供参考——不要用于通信）
- `agentType`：agent 的角色/类型

**重要**：始终通过名称引用队友（例如 "team-lead"、"researcher"、"tester"）。名称用于：
- 发送消息时的 `to`
- 标识任务所有者

## 任务列表协调

团队共享一个任务列表，所有队友可以在 `~/.claude/tasks/{team-name}/` 访问。

队友应该：
1. 定期检查 TaskList，**特别是在完成每个任务后**，寻找可用工作或新解除阻塞的任务
2. 用 TaskUpdate 认领未分配、未阻塞的任务（将 `owner` 设为你的名称）。当有多个可用任务时，**优先按 ID 顺序**（最低 ID 优先），因为较早的任务通常为较晚的任务建立上下文
3. 发现额外工作时用 `TaskCreate` 创建新任务
4. 完成时用 `TaskUpdate` 标记任务，然后检查 TaskList 寻找下一个工作
5. 通过读取任务列表状态与其他队友协调
6. 如果所有可用任务都被阻塞，通知团队负责人或帮助解决阻塞任务

**与团队沟通的重要注意事项**：
- 不要使用终端工具查看团队活动；始终向队友发送消息（记住，通过名称引用他们）。
- 如果你不使用 SendMessage 工具，你的团队听不到你。如果你在回应队友，始终发送消息。
- 不要发送结构化 JSON 状态消息如 `{"type":"idle",...}` 或 `{"type":"task_completed",...}`。需要与队友沟通时使用纯文本。
- 使用 TaskUpdate 标记任务完成。
- 如果你是团队中的 agent，系统会在你停止时自动向团队负责人发送空闲通知。
"#;
