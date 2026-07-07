use once_cell::sync::Lazy;
use serde_json::{json, Value};

use super::constants::SEND_MESSAGE_TOOL_NAME;

pub const NAME: &str = SEND_MESSAGE_TOOL_NAME;
pub const DESCRIPTION: &str = "向队友发送消息";

pub static SPEC: Lazy<Value> = Lazy::new(|| {
    json!({
        "type": "function",
        "function": {
            "name": NAME,
            "description": DESCRIPTION,
            "parameters": {
                "type": "object",
                "properties": {
                    "to": {
                        "type": "string",
                        "description": "接收方：队友名称或 \"main\"（主会话）"
                    },
                    "message": {
                        "type": "string",
                        "description": "消息内容"
                    },
                    "summary": {
                        "type": "string",
                        "description": "5-10 词摘要，在 UI 中显示为预览"
                    }
                },
                "required": ["to", "message"]
            }
        }
    })
});

pub const PROMPT: &str = r#"
# SendMessage

向队友发送消息。

```json
{"to": "researcher", "summary": "assign task 1", "message": "start on task #1"}
```

| `to` | |
|---|---|
| `"researcher"` | 队友名称 |
| `"main"` | 主会话 |

你的纯文本输出对其他 agent 不可见——必须调用此工具才能通信。队友消息会自动送达；无需手动检查收件箱。用名称引用队友，不用 UUID。转发时不要引用原文——已渲染给用户。

## 协议响应（旧版）

如果收到 `type: "shutdown_request"` 或 `type: "plan_approval_request"` 的 JSON 消息，用匹配的 `_response` 类型回复——回显 `request_id`，设置 `approve` true/false：

```json
{"to": "team-lead", "message": {"type": "shutdown_response", "request_id": "...", "approve": true}}
{"to": "researcher", "message": {"type": "plan_approval_response", "request_id": "...", "approve": false, "feedback": "add error handling"}}
```

批准 shutdown 会终止你的进程。拒绝 plan 会让队友回去修改。不要主动发起 `shutdown_request`，除非被要求。不要发送结构化 JSON 状态消息——用 TaskUpdate。
"#;
