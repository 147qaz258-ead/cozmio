# Cozmio Agent 制作方法论：闭环主循环优先

日期：2026-05-31

## 一句话原则

Agent 好不好用，首先不是模型大小问题，而是主循环是否完整：模型决定下一步，代码执行事实动作，工具结果回到上下文，直到模型给出用户可见的最终回答。

代码只提供事实边界：时间、窗口、路径、原文、工具结果、错误、token 计数、trace id。语义解释必须由模型完成。

## 参考对象

Claude Code 的核心结构可以抽象成：

```text
messages + system/context + tools
  -> model streaming
  -> assistant messages
  -> if tool_use: execute tools, append tool_result, continue
  -> if no tool_use: final assistant message, complete turn
```

关键不是某个 prompt，而是 harness：

- 每一轮都带完整 messages 视图。
- 工具调用和工具结果成对进入下一次模型请求。
- 最终 assistant message 进入会话历史。
- `max_turns` 只是保险丝，不是正常结束条件。
- 上下文过大时先裁剪/压缩工具结果，再做自动 compact。
- UI 可以折叠 tool/raw/debug，但不能把工具结束误当回答结束。

OpenAI Codex 的 loop 也是同一形状：模型要么产出 final assistant message，要么请求 tool call；工具结果追加进上下文后继续请求模型。一个 turn 的正常终点必须是 assistant 可见回答。

## Cozmio 的 agent 形状

当前聊天页是 C 型：带工具的单 agent。

不要先上多 agent。现阶段优先把单 agent 的上下文、工具回灌、最终回答、短期记忆跑通。多 agent 只在下面条件成立时考虑：

- 单 agent 已经有稳定 trace 和 eval。
- 任务角色确实可分离。
- agent 之间有明确协议。
- 每个 agent 的上下文隔离能被验证。

## 主循环契约

每个用户问题必须走这条链：

```text
UserMessage
  -> system prompt + short chat history + world facts + memory index + tools
  -> ModelResponse
     -> ToolCallsRequested:
          append assistant tool_call
          execute tool
          append tool result
          continue
     -> Complete:
          append final assistant message
          return final chunks to UI
     -> LengthLimitReached:
          show partial model content if any, record truncation fact
     -> EmptyCompletion:
          surface mechanical upstream evidence, never blank UI
```

禁止：

- 把 `[DONE]` / `provider_ended` / `finish_reason=stop` 当成最终回答。
- 工具调用结束后不回模型。
- 没有 final assistant message 就把 turn 标成 success。
- reactor 替模型编一句最终回答。
- 切换 UI 面板就销毁聊天 session。

## 上下文设计

进入模型的内容必须让“不懂系统的人”也能读懂：

```text
现在是 2026-05-31T...
用户刚才问：“今天用了哪些 app？”
聊天历史里，用户刚追问：“为什么你不说话？”
屏幕事实在 ~/.cozmio/world/current.md 和 days/*.md。
长期记忆索引如下：...
你可以用 read/grep/glob 查证。
```

不要传：

- `stuck`
- `task_stage`
- `user_intent`
- `urgency`
- `importance`
- `is_focused`
- 任何代码合成的语义标签

## 工具设计

工具数保持 ≤ 7。Cozmio 当前保留：

- `read`
- `grep`
- `glob`
- 过渡期旧工具：`grep_screen` / `read_screen` / `grep_memory` / `read_memory`

每个工具只返回事实，不替模型判断意义。工具结果要能进入下一轮模型请求，但必须有预算控制：

- UI raw chunk 可裁剪。
- 历史里的 tool result 也要裁剪，避免一轮 OCR 撑爆后续上下文。
- 重要路径、frame_id、segment_id 要鼓励模型写进最终回答。

## UI 契约

聊天 UI 是用户验证世界模型是否成立的入口层。它必须满足：

- 一次用户提问对应一个 assistant turn。
- 工具调用可以展示为过程，但不能替代最终回答。
- quiet 模式也不能空白；错误要用静态 chrome 呈现。
- 会话在 panel 切换时保持，app 关闭时才关闭。
- 最终回答必须进入下一轮上下文。

## 当前修复方向

这次闭环优先修 4 件事：

1. 最终回答写回 `RecallSession.history`。
2. `EmptyCompletion` 产生机械错误 chunk，quiet UI 不再空白。
3. panel 切换不关闭 Recall session。
4. tool result 回灌 history 时裁剪到 8KB，给短期记忆留预算。

这四件事直接来自 Claude Code 的主循环设计：conversation state 是 loop 状态的一部分，不是 UI 临时展示；tool result 必须回到下一轮；只有 final assistant message 才是正常终态。

## 验证场景

场景 A：连续追问

输入：

```text
用户：今天用了哪些 app？
用户：和之前有什么变化吗？
```

期望：

- 第二问能引用第一问的回答或工具证据。
- history_len 增长，且包含 assistant final content。
- 切到设置页再回来，继续追问不丢 session。

场景 B：工具后必须回答

输入：

```text
用户：我刚才在哪里看到“active_window_changed”？
```

期望：

- agent 可以调用 grep/read。
- 工具结束后继续回模型。
- 最终出现中文自然语言回答。
- 如果找不到，明确说找不到，并保留工具证据。

场景 C：上游空完成

输入：

```text
用户：为什么你刚才不说话？
```

期望：

- 如果 provider 返回 empty completion，UI 不空白。
- trace 记录 `empty_completion`。
- UI 显示静态错误 chrome，debug 模式可见 raw upstream line。

## 以后再借的 Claude Code 功能

优先级从高到低：

1. Tool result budget：按工具类型限制进入下一轮的结果大小。
2. Context compaction：历史接近预算时，让模型生成摘要边界，而不是直接丢旧消息。
3. Missing tool-result pairing：任何 assistant tool_call 都必须有 tool result，异常时写机械错误。
4. Turn terminal reason：`completed / max_turns / model_error / aborted_tools` 明确返回。
5. Session resume：聊天 session 可从 trace 恢复，而不只存在内存里。

