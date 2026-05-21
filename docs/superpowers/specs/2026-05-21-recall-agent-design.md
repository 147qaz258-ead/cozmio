# 屏幕记忆对话回看 Agent (Recall Agent) - Phase 1 Design

Date: 2026-05-21
Status: Design
Type: Agent 系统型（端侧 LLM 通过 ReAct 循环调用屏幕记忆 5 个只读工具，回答用户对自身屏幕历史的问题）
Scope: 桌面端 `cozmio/src-tauri/` 新增 `recall_agent` 模块；前端仅一个对话框（不在本 spec 范围）；下游消费屏幕记忆 spec 已定义的 5 个 HTTP 工具

---

## 0. 不可妥协原则（贯穿全文）

> **写入时只存事实；语义判断只在 agent 调用工具回答时由模型完成。**

继承自屏幕记忆 spec。具体落到本 spec：

- **代码层**只做 ReAct 循环编排、HTTP 调用、trace 写入；不打任何语义标签
- **agent 模型**是唯一允许产生语义的位置——它在工具调用时合成判断
- **Trace log** 只记录事实（用户输入、模型原始输出、工具调用入参/返回、用户反馈）；**不记录** "回答质量分"、"重要性"、"intent_label" 等任何系统判断的标签
- **CI 静态检查**沿用屏幕记忆 spec 的 `FORBIDDEN_FIELDS` 列表，扩展到本模块所有 struct 字段名

---

## 1. 范围

### 1.1 在范围内

- ReAct 循环编排（用户问题 → agent 思考 → 工具调用 → 工具返回 → 继续思考 → 最终回答）
- 调用屏幕记忆 spec 已定义的 5 个 HTTP 工具（`search_ocr` / `list_segments` / `read_segment` / `get_screenshot` / `get_neighbors`）
- 会话级多轮对话上下文管理（chat history 仅在对话窗口生命周期内）
- 模型 provider 抽象（默认 Ollama 本地 qwen3-vl 8B）
- Trace log（独立目录 JSONL，每会话一文件，作未来训练数据）
- 系统 prompt 模板（强制回答契约：判断 / 证据 / 置信度 / 不确定点 / 可回看时间点）
- ReAct 步数预算与超额 abstain
- 工具调用错误处理与重试

### 1.2 不在范围内（明确划线）

| 事项 | 处理方式 |
|---|---|
| 前端对话框 UI / 截图渲染 / 时间线播放器 | 独立 spec |
| 写工具（pause/resume/delete/外部 agent 调用） | 永远不在 Phase 1 做（你已明确） |
| 跨会话长期记忆 / 用户画像 / 项目记忆 | 独立 spec，违反 Phase 1 边界 |
| 主动推送 / 弹窗提醒 | 永远不在 Phase 1 做（违反原则 6） |
| 云端 LLM provider（Claude / OpenAI 等） | 留接口，不实现 |
| MCP server 包装 | 独立 spec |
| Trace log 的统计/可视化/导出 UI | 独立 spec；本期只保证 JSONL 文件落盘 |
| 多模态 embedding / 截图相似度搜索 | 屏幕记忆下一阶段；本期 agent 通过 OCR 文本和窗口标题间接定位 |

---

## 2. 总体架构

```
┌─────────────────────────────────────────────────────────────────┐
│                        桌面端 (Rust / Tauri)                    │
│                                                                 │
│  ┌───────────────────────────────────────────────────────────┐ │
│  │  Frontend 对话框（独立 spec，不在本 spec 范围）           │ │
│  │  - 输入框 / 消息流 / 截图缩略图                            │ │
│  └─────────────────────┬─────────────────────────────────────┘ │
│                        │ Tauri command                          │
│                        ▼                                        │
│  ┌───────────────────────────────────────────────────────────┐ │
│  │  recall_agent::session                                    │ │
│  │  - 管理对话 session 生命周期                              │ │
│  │  - 维护 chat history（仅内存 + trace 文件）               │ │
│  │  - 调用 reactor 跑 ReAct 循环                             │ │
│  └─────────────────────┬─────────────────────────────────────┘ │
│                        ▼                                        │
│  ┌───────────────────────────────────────────────────────────┐ │
│  │  recall_agent::reactor                                    │ │
│  │  - ReAct 循环（最多 N 步）                                │ │
│  │  - 解析模型输出里的 tool_call                             │ │
│  │  - 调 tool_client 执行 → 把结果拼回 prompt 继续           │ │
│  │  - 步数耗尽 → 强制 abstain                                │ │
│  └──────┬──────────────────┬───────────────────────────────────┘ │
│         │                  │                                    │
│         ▼                  ▼                                    │
│  ┌───────────────┐  ┌───────────────────────────────────────┐  │
│  │ model_client  │  │  recall_agent::tool_client            │  │
│  │ (复用现有)    │  │  - 包装 5 个 HTTP 工具                │  │
│  │ ollama_client │  │  - 复用 agent_query_api 的 token      │  │
│  │ qwen3-vl 8B   │  │  - 错误重试（带退避）                 │  │
│  └───────────────┘  └─────────────────┬─────────────────────┘  │
│         │                             │                         │
│         │                             │ HTTP                    │
│         │                             ▼                         │
│         │              ┌────────────────────────────────┐      │
│         │              │ screen_memory::http_api        │      │
│         │              │ (屏幕记忆 spec 已定义)         │      │
│         │              │ /tools/search_ocr              │      │
│         │              │ /tools/list_segments  ...      │      │
│         │              └────────────────────────────────┘      │
│         │                                                       │
│         ▼                                                       │
│  ┌───────────────────────────────────────────────────────────┐ │
│  │  recall_agent::trace                                      │ │
│  │  - 把每一个事件以 JSONL 行追加到当前会话的 trace 文件     │ │
│  │  - 不做总结、不做评分                                     │ │
│  └───────────────────────────────────────────────────────────┘ │
└─────────────────────────────────────────────────────────────────┘
```

**严格的层间约束**：
- session 不直接调模型；reactor 不直接管会话生命周期
- tool_client 只走 HTTP；不直接读 SQLite（这是 dogfooding——agent 内部和外部都通过同一个 HTTP 接口）
- trace 是单写者，所有层向它推事件；不做读

---

## 3. Module 1: 模型与 Provider

### 3.1 默认配置

- **模型**：qwen3-vl 8B（多模态：文本 + 视觉一起；通过 Ollama 调用）
- **Provider**：Ollama 本地（`http://localhost:11434`）
- **采样参数**：
  - `temperature: 0.2`（稍偏确定性，因为要严格按工具调用 schema 输出）
  - `top_p: 0.8`
  - `max_tokens`: 2048（单轮 ReAct 输出上限；包括 reasoning + tool_call JSON）
  - `stream: true`（流式输出，前端可逐 token 展示）

### 3.2 Provider 抽象（留接口，本期只实现 Ollama）

```rust
trait LlmProvider: Send + Sync {
    async fn chat(
        &self,
        messages: Vec<ChatMessage>,
        tools: Vec<ToolSpec>,
        params: SamplingParams,
    ) -> Result<ChatResponse, LlmError>;
}

// Phase 1 只实现这个
struct OllamaProvider { base_url: String, model: String }
```

未来可加 `ClaudeProvider`、`OpenAIProvider`——本期不做。

### 3.3 为什么是单个多模态模型

- 用户问"我刚才看到的 RK3588 价格" → agent 调 `search_ocr` 拿到候选 frame_id → 决定要看视觉确认 → 调 `get_screenshot` → **同一个模型**直接看图回答
- 不需要"qwen3 (text) + qwen3-vl (vision) 双模型路由" → 减少代码复杂度、减少延迟、减少配置负担

### 3.4 模型不可用的降级

- Ollama 服务未启动 → 启动时 health check 失败 → 对话框显示 "本地模型未启动，请先 `ollama serve`" 错误信息
- qwen3-vl 模型未拉取 → 返回 "模型 qwen3-vl 未安装，请运行 `ollama pull qwen3-vl:8b`"
- 推理过程中超时（默认 60s 单步无返回） → 报错给用户，trace 记录 `event: model_timeout`
- **不做**：自动 fallback 到其它模型；用户应该知道当前用的是什么模型

---

## 4. Module 2: ReAct 循环

### 4.1 循环主体

```
INIT:
  messages = [
    SystemMessage(SYSTEM_PROMPT),
    *chat_history,
    UserMessage(user_question)
  ]
  step = 0

LOOP:
  if step >= MAX_STEPS:
    force_abstain("步数预算耗尽")
    break

  response = model.chat(messages, tools=ALL_5_TOOLS, params)

  if response 含 tool_call:
    tool_result = tool_client.execute(tool_call)
    messages.append(AssistantMessage(response.content))
    messages.append(ToolResultMessage(tool_result))
    step += 1
    continue

  if response 是 final_answer:
    validate_response_format(response)  # 见 §4.4
    return response

END
```

### 4.2 ReAct 步数预算

- **MAX_STEPS = 8**（每会话每个用户问题最多 8 步工具调用）
- 选 8 不选 15（屏幕记忆 spec 推荐值）的理由：端侧 8B 模型多轮稳定性比云端大模型差，更早 cap 避免无限循环
- 步数耗尽时 agent 必须输出 abstain 回答（见 §4.4）
- **触达 abstain 不是失败**——它是约束下诚实回答；trace log 仍正常落盘

### 4.3 Tool 调用协议（OpenAI Function Calling 风格）

模型按以下 JSON 输出 tool call：

```json
{
  "tool_calls": [
    {
      "name": "search_ocr",
      "arguments": {"query": "7B 量化", "limit": 10}
    }
  ]
}
```

reactor 解析：
- 工具名必须在 5 个白名单内 → 不在则跳过这次 tool_call，给模型回 `error: unknown_tool`，不计入 step
- 参数 schema 由 ToolSpec 定义（见 §5）→ 缺参/类型错 → 返回 `error: invalid_args`，不计入 step
- 合法 → 调 tool_client，结果拼成 ToolResultMessage 加回 messages

### 4.4 回答契约（Response Format）

agent 的最终回答（非 tool_call 时）必须按以下结构输出：

```
判断：<一句话结论>

证据：
1. [frame_id: 01HXXX...] @ 14:21:35 — <从证据里观察到的事实>
2. [segment_id: 01HXXX...] @ 14:28~14:35 — <从证据里观察到的事实>
3. ...

置信度：0.78

不确定点：<我无法判断 / 数据不足以支撑的部分>

可回看时间点：
- 01HXXX... @ 14:21:35
- 01HXXX... @ 14:28:42
```

**强制方式**：通过 SYSTEM_PROMPT 强制（见 §4.5），不在代码层做格式 parser/validator——代码不僭越格式。如果模型偶尔输出格式不严格，trace log 如实记录，留作未来微调数据。

**唯一的代码层校验**：是否包含 "证据" 关键字 + 是否引用至少 1 个 `[frame_id:` 或 `[segment_id:`。如果没有任何证据引用 → 在回答前面加一行 banner：`⚠️ 此回答缺少屏幕证据引用，可能不可靠`。这是事实标注（"代码看到没有证据引用"），不是语义判断。

### 4.5 SYSTEM_PROMPT 模板

完整模板存 `recall_agent/prompts/system.md`，编译期 include。

**参数化注入**：模板使用 `{{MAX_STEPS}}` 占位符，在 prompt 拼接时由 reactor 注入实际 const 值。模板中不硬编码"8 步"等具体数字——避免 const 改了 prompt 没改导致漂移。

核心要点：

```
你是 Cozmio Recall Agent。你的唯一任务：基于用户屏幕的历史记忆，回答用户的问题。

【可用工具】
search_ocr(query, from_ts?, to_ts?, limit?) — 全文搜索屏幕上出现过的文字
list_segments(from_ts, to_ts, limit?) — 列出某时段内的屏幕活动段
read_segment(segment_id) — 读取某段的全部 OCR 文本和窗口事件
get_screenshot(frame_id) — 取某一帧的截图（PNG）
get_neighbors(frame_id, before, after) — 取某帧前后的帧元数据

【硬性规则】
1. 你没有屏幕历史的"先验知识"——所有判断必须来自工具调用结果
2. 不允许猜测、不允许虚构 frame_id 或时间点
3. 用户问的时间范围之外（数据库不存在的时段）→ 你必须明确说"我没有这段时间的记忆"
4. 你最多调用 {{MAX_STEPS}} 步工具；超出 → 返回当前已得出的结论 + 不确定点

【回答格式】
（这里嵌入 §4.4 的格式模板）

【证据要求】
回答中每一个事实陈述都必须引用至少一个 [frame_id: ...] 或 [segment_id: ...]
没有证据支撑的句子 → 不要说

【你不允许做的】
- 推断用户的意图、目标、情绪
- 给"重要"、"主要"、"关键"等评价标签
- 不调用工具就自行回答（除非 abstain）
```

prompt 是模型的输入约束，**不是代码层的语义注入**。模型可以违反 prompt（比如还是给了语义标签），代码不强制纠正——trace log 如实记录。

---

## 5. Module 3: Tool Client

### 5.1 工具白名单（不可变）

```rust
const ALLOWED_TOOLS: &[&str] = &[
    "search_ocr",
    "list_segments",
    "read_segment",
    "get_screenshot",
    "get_neighbors",
];
```

不允许的调用直接拒（不发出 HTTP），返回模型 `error: tool_not_in_whitelist`。这条 CI 静态检查：`tool_client.rs` 中所有 HTTP 路径必须能映射到这 5 个之一。

### 5.2 调用协议

每次调用：
1. 从 `~/.cozmio/api_token` 读 token（启动时 cache，失败重读）
2. 拼 URL：`http://127.0.0.1:<port>/tools/<tool_name>`
3. GET 请求带 `Authorization: Bearer <token>`
4. 解析 JSON 响应

### 5.3 错误重试

| HTTP 状态 | 行为 |
|---|---|
| 200 | 返回结果给 reactor |
| 401 | 重读 token 文件，重试 1 次；仍 401 → 报错，不重试 |
| 4xx (其它) | 不重试，返回错误给模型；模型可调整参数重试 |
| 5xx | 退避重试最多 2 次（间隔 500ms / 2s）；仍失败 → 返回错误给模型 |
| 网络错（连接拒绝/超时） | 同 5xx 策略 |

每次工具调用（含失败）写一条 trace event。

### 5.4 单次返回大小约束

- `get_screenshot` 返回的 PNG → **不直接送进模型 prompt**，而是先存到 `~/.cozmio/recall_agent/cache/<frame_id>.png`，prompt 里只放 `[image: <path>]`，由 ollama_client 在调用 qwen3-vl 时按 multipart 上传图片
- `read_segment` 返回的 OCR 全文超过 50KB → 截断并标注 `truncated: true`，agent 应该用 `search_ocr` 二次查找具体内容
- `search_ocr` / `list_segments` 默认限制由屏幕记忆 spec 已定（200 / 500），不重复

---

## 6. Module 4: Session 与 Chat History

### 6.1 Session 生命周期

| 事件 | 行为 |
|---|---|
| 用户在前端打开对话框 | 创建 session_id（ULID），开 trace 文件，chat_history = [] |
| 用户发消息 | 跑 ReAct 循环（§4），结果加入 chat_history |
| 用户关闭对话框 | trace 文件 close；chat_history 丢弃 |
| 用户主动 "新对话" | 同上：close 旧 trace，开新 session_id |

**chat_history 不持久化** —— 只在内存中，session 关闭即丢。trace log 持久化（这是事实记录），但 trace ≠ chat history（trace 是给开发者/未来训练用的全量事件流；chat history 是给模型看的对话上下文）。

### 6.2 Chat History 在多轮中的角色

```
用户问 1: "我刚才在哪看到 7B 量化"
agent 答 1: "判断: ... 证据: [frame_id: A] [frame_id: B] ..."

用户问 2: "刚才那个 A 截图能放大看吗"
[chat_history 现在包含问 1 + 答 1]
agent 看到 chat_history → 知道 "A" 指 frame_id 的具体值 → 调 get_screenshot
```

**关键约束**：chat_history 是模型的 working memory，**不会**进 fact_stream、不会进 screen_memory、不会出现在 5 个工具的返回里。屏幕记忆只记录"用户的屏幕"，不记录"用户和 agent 的对话"——这条边界是 §1.2 已划。

### 6.3 Chat History 长度上限

- 单 session 最多保留 **20 轮对话**（约 40 条消息）
- 超出 → 丢弃最早的几轮，但保留 SYSTEM_PROMPT 不动
- 提示用户"对话上下文超长，建议开新对话保持准确"

### 6.4 并发

- 单进程内同一时刻只允许一个 session 在跑 ReAct（避免 ollama 并发推理打架）
- 用户在对话框输入新消息时，如果上一轮 ReAct 还没跑完 → 前端 disable 输入框；不在 cozmio 后端做排队

---

## 7. Module 5: Trace Log

### 7.1 目录与文件

```
~/.cozmio/recall_agent/traces/
  2026-05-21/
    01HXXX-session-abc.jsonl       ← 每个 session 一个文件
    01HXXX-session-def.jsonl
  2026-05-22/
    ...
```

- 文件名 = `<session_id>.jsonl`
- session_id 是 ULID（前缀含日期，可按时间排序）

### 7.2 事件 schema

每条 trace event 是一个 JSON 对象，按时间序追加：

```rust
#[derive(Serialize)]
#[serde(tag = "event")]
enum TraceEvent {
    SessionStart {
        ts_ms: i64,
        session_id: String,
        model: String,         // 如 "qwen3-vl:8b"
        provider: String,      // 如 "ollama"
        cozmio_version: String,
    },
    UserMessage {
        ts_ms: i64,
        text: String,
    },
    ModelStreamStart {
        ts_ms: i64,
        step: u32,
    },
    ModelStreamChunk {
        ts_ms: i64,
        chunk: String,         // 流式 token，方便后续重建延迟分布
    },
    ModelStreamEnd {
        ts_ms: i64,
        step: u32,
        full_response: String, // 模型完整一次输出（含 reasoning + tool_call）
        finish_reason: String, // "tool_call" | "stop" | "length"
        prompt_tokens: u32,
        completion_tokens: u32,
    },
    ToolCall {
        ts_ms: i64,
        step: u32,
        tool_name: String,
        arguments: serde_json::Value,
    },
    ToolResult {
        ts_ms: i64,
        step: u32,
        tool_name: String,
        ok: bool,
        result: serde_json::Value,    // 完整工具返回
        error: Option<String>,
        duration_ms: u32,
        retry_count: u32,
    },
    AgentResponse {
        ts_ms: i64,
        text: String,                 // 最终回答（不是中间 reasoning）
        evidence_refs: Vec<String>,   // 代码扫出来的 [frame_id: ...] / [segment_id: ...]
        no_evidence_warning: bool,    // §4.4 banner 是否触发
    },
    Abstain {
        ts_ms: i64,
        reason: String,               // "max_steps_exceeded" | "tool_repeatedly_failed" | ...
    },
    UserFeedback {
        ts_ms: i64,
        feedback: FeedbackKind,       // ThumbsUp | ThumbsDown | FollowUp(text)
    },
    SessionEnd {
        ts_ms: i64,
        end_reason: String,           // "user_close" | "timeout" | "error"
    },
    Error {
        ts_ms: i64,
        layer: String,                // "model" | "tool" | "session"
        message: String,
    },
}
```

### 7.3 写入约束

- 单文件单 writer，append-only
- 每条 event 立即写入 + flush（不等 batch；trace 完整性优先于性能）
- 文件 close 时不做总结、不做合并、不做评分（**严守原则 0**）
- 异常退出时已写入的 event 不丢失（fsync 在每条之后；JSONL 天然容错——半行 JSON 解析时丢弃）

### 7.4 隐私边界

- trace log 含完整 OCR 文本（可能含敏感信息——这是真实工作内容）
- 不出网（与屏幕记忆数据同等级别）
- 用户在前端可以"清空所有 trace"——独立的清理接口（不通过 agent，UI 直接做）
- **未来微调用途**：用户主动选择"导出 traces 用于训练" → 用户自己脱敏 / 选择 → 用户决定要不要分享

### 7.5 不做的事（YAGNI）

- 不做 trace 的全文搜索接口（grep + jq 已够用）
- 不做 trace 的统计仪表盘（独立 spec）
- 不做 trace 的自动分类（"成功 / 失败 / 不确定" — 这是语义判断，违反原则 0）

---

## 8. 错误处理与降级

| 场景 | 行为 |
|---|---|
| Ollama 未启动 | session 创建时 health check 失败，前端显示明确错误信息；不降级 |
| 模型推理超时（单步 60s）| trace 记 `Error{layer:"model"}`，session 状态置 `error`，向前端报错 |
| 模型输出无法解析为 JSON tool_call | 把原始输出当 final_answer 处理；§4.4 校验仍生效 |
| 屏幕记忆 HTTP API 离线（screen_memory 模块没启动）| tool_client 收到连接拒绝 → 给模型 `error: backend_unavailable` → agent 应 abstain |
| Token 文件丢失 | tool_client 第一次 401 → 提示重启 cozmio 重生成 token |
| 磁盘满 | trace 写入失败 → trace 暂停（不阻塞 ReAct）；前端 banner 提示 |
| 用户中途取消 | reactor 收到 cancel signal → 立即 break，写 `SessionEnd{end_reason:"user_cancel"}` |

---

## 9. 测试

### 9.1 单元测试

- ReAct 循环：mock model + mock tool_client，验证 N 个固定 (model_output, expected_tool_call, tool_result) 序列下，最终输出符合预期
- Tool 白名单：不在白名单的 tool_call → 返回 `unknown_tool`，不计 step
- Trace 写入：mock filesystem，验证每条 event 立即落盘 + JSONL 格式合法
- Chat history 截断：超过 20 轮后旧消息被丢，SYSTEM_PROMPT 保留

### 9.2 集成测试（用现成的屏幕记忆 fixture）

准备一份 fixture 屏幕记忆 SQLite（含 100 帧 + 已知关键词如 "7B 量化" / "RK3588"）。

启动 cozmio（含 screen_memory + recall_agent + ollama with qwen3-vl）→ 跑以下 5 题（屏幕记忆 spec §7.3 同款）：

1. "我刚才在哪里看到 7B 量化？"
2. "我这 30 分钟看了哪些网页？"
3. "我什么时候从浏览器切到 IDE 的？"
4. "我刚才看到的 RK3588 价格是多少？"
5. "我今天主要在干什么？"

**判定标准**（与屏幕记忆 spec 同步）：
- 5 题中至少 4 题，agent 给出的 frame_id / segment_id 通过 `get_screenshot` 取截图后与回答描述一致（人工 verify）
- 任一题有 hallucination（无证据的描述）→ 整体不通过
- Trace log 完整：5 题对应 5 个 jsonl 文件，每个文件含完整事件流可重建

### 9.3 Property-based 测试

- 任意 chat_history（≤ 20 轮）→ 加上一个新 user message → ReAct 跑完 → trace 文件可被解析回完整事件序列
- 任意工具调用错误 → 模型可见错误信息且不 panic
- step 计数器单调递增、永远 ≤ MAX_STEPS

---

## 10. Future Extension Slots

未来 spec 接入时**不需要破坏 schema、不需要数据迁移**。

### 10.1 多 Provider（云端 LLM）

- 实现 `ClaudeProvider` / `OpenAIProvider` 满足同一 `LlmProvider` trait
- 加 config 项 `recall_agent.provider = "ollama" | "claude" | "openai"`
- Trace event schema 不变（已有 `provider` 字段）

### 10.2 工具集扩展

- 增加新工具时：扩 `ALLOWED_TOOLS` 白名单 + tool_client 加新方法 + SYSTEM_PROMPT 加描述
- 注意：每加一个工具都要重新校准端侧 8B 模型的工具调用稳定性
- **写工具**（pause / delete / 等）只在屏幕记忆 spec 自身先暴露管理 API 后再考虑接入；本 agent 默认仍是只读

### 10.3 Trace 的训练数据导出

- 增加 CLI / Tauri command `cozmio export-traces --from <date> --to <date> --redact <regex>`
- 输出标准的训练数据格式（chosen / rejected pairs，或 SFT 格式）
- 导出时按用户提供的 redact 正则脱敏 OCR 文本

### 10.4 反馈强化

- UserFeedback 已在 trace event schema 里
- 未来可基于 ThumbsUp/ThumbsDown 做 DPO / RLHF 微调
- 本期只记录，不消费

### 10.5 流式 UI

- ModelStreamChunk 事件已经在记录
- 前端独立 spec 实现"边推边显示"
- 不影响 trace schema

---

## 11. 落地顺序（供编写计划阶段参考）

依赖顺序：

1. `recall_agent::trace` — JSONL 写入器，最底层，无依赖
2. `recall_agent::tool_client` — HTTP 调用屏幕记忆 5 工具；依赖 `agent_query_api::auth` 复用 token
3. `recall_agent::model_provider` — Ollama provider 实现（复用现有 `model_client.rs` 已有的 ollama 接口；如果不兼容则新写适配层）
4. `recall_agent::reactor` — ReAct 循环编排；依赖 trace + tool_client + provider
5. `recall_agent::session` — 会话生命周期；依赖 reactor + trace
6. SYSTEM_PROMPT 模板（`prompts/system.md` include_str! 嵌入）
7. Tauri command 暴露：`recall_agent::commands` (start_session / send_message / cancel / close_session)
8. CI 静态检查：扩展 FORBIDDEN_FIELDS 到本模块
9. 集成测试 §9.2

---

## 12. 成功标准

完成时下列每一条都应可观测验证：

1. 启动 cozmio + ollama（qwen3-vl:8b 已 pull）→ 用户在对话框问"我刚才在哪看到 7B 量化"→ agent 实际调了 search_ocr → 返回的回答带 [frame_id: ...] 引用
2. `~/.cozmio/recall_agent/traces/<today>/<session_id>.jsonl` 文件生成；含 SessionStart / UserMessage / 至少一个 ToolCall + ToolResult / AgentResponse / SessionEnd 事件
3. ReAct 步数预算生效：人为构造一个无解问题（如 "我 1990 年看过什么"），agent 在 8 步内 abstain 并写 `Abstain{reason:"max_steps_exceeded"}` 或类似
4. Tool 白名单生效：mock 模型输出非白名单工具调用 → reactor 不发出 HTTP 请求，给模型回 unknown_tool
5. 多轮上下文生效：连续问 "我刚才在哪看到 7B" + "刚才那个第一条截图能放大看吗" → 第二轮 agent 调 get_screenshot 用了第一轮返回的 frame_id
6. 集成测试 §9.2 五题至少 4 题通过人工 verify
7. CI 静态扫描：`recall_agent` crate 内 FORBIDDEN_FIELDS 字段名零匹配
8. 屏幕记忆 spec 的 5 个工具未被本模块直接绕过——所有数据获取都经 HTTP（验证：mock 屏幕记忆 HTTP 端点为 503 时，agent 应明确报错而非读 SQLite）

---

## 13. 与已有代码的关系

### 13.1 复用

- `model_client.rs` 已有的 ollama 客户端 → 直接复用或在其上加 trait 适配
- `agent_query_api::auth` 的 token 文件路径 / 鉴权机制 → 复用
- `chat_commands.rs` 已有的 chat session 概念 → 评估是否复用，如果耦合太深则新写

### 13.2 不动

- `fact_stream/*` — 老 spec 的窗口元数据通道，本 spec 不读不写
- `screen_memory/*`（等下游实现）— 本 spec 通过 HTTP 调用，不直接 import

### 13.3 与旧记忆模块（memory_consolidation 等）的关系

旧的 4 个 memory 模块（`memory_consolidation` / `memory_compaction` / `memory_layers` / `memory_protocol`）**与本 spec 完全无关**。

它们存的是"agent 输出的记忆"——是上一代设计的产物。本 spec 的 trace log 是"agent 工具调用的事实日志"——这是不同维度。

旧模块去留是独立 spec 的事；本 spec 不动它们。

---

## 14. Glossary

- **Recall Agent**：屏幕记忆对话回看 agent，用户问 → 多轮调 5 个工具 → 带证据回答
- **Session**：用户与 agent 的一次对话窗口生命周期；含一个 chat_history 与一个 trace 文件
- **ReAct 循环**：Reasoning + Acting 交替 — 模型推理 + 工具调用交错，参考 ReAct 论文 (2210.03629)
- **Chat History**：仅在 session 内存中存活的多轮上下文，给模型看
- **Trace Event**：JSONL 格式的事实记录，给开发者/未来训练用
- **Tool Whitelist**：5 个允许调用的屏幕记忆工具，写死，永不动态扩展
- **回答契约**：判断 / 证据 / 置信度 / 不确定点 / 可回看时间点 — 由 SYSTEM_PROMPT 强制
- **ReAct 步数预算**：MAX_STEPS = 8；超过 → 强制 abstain
- **原则 0**：写入时只存事实；语义判断只在 agent 调用工具回答时由模型完成
