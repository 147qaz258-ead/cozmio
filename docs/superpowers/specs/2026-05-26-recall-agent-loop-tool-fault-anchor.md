# Recall Agent 循环 / 工具 / 故障锚点 spec

Date: 2026-05-26
Type: Architectural anchor (long-term)
Status: Drafted, awaiting user accept
Anchors:
- `docs/superpowers/specs/2026-05-25-bronze-silver-gold-anchor.md`（数据层）
- `docs/superpowers/specs/2026-05-26-mainline-wiring-anchor.md`（接线契约）
- `docs/superpowers/specs/2026-05-21-screen-memory-design.md`（工具底座）

---

## 0. 这份 spec 是什么

**Recall Agent 行为的元设计锚点。**

不是实施计划。不写具体 enum 字面量、不写 trait method 签名、不写 prompt 文本、不写 retry 数量。这些都留给后续 plan 在面对真实模型行为时决定。

这份 spec 故意短。短的好处：不容易过度承诺、不容易在层级里走丢、不容易把"工程修复"伪装成"产品决策"。

后续所有跟"recall agent 循环、工具、异常透传、提示词风格"沾边的 plan 都必须引用本 spec 编号。任何违反本 spec 的设计提议必须先在本 spec 上修订才能落地代码。

**触发本次 spec 的根因事件**：用户实测 trace `01KSGYC3SNF0D00KZYQ1N55JF8.jsonl`，模型走一次 stop，前端只显示 `(空回答)`。沿着那一条 trace 反查，发现 5 层（HTTP / provider / reactor / tauri / Chat.js）都在以"善意"吞异常。

---

## 1. Recall Agent 是什么（角色定位）

> **Recall Agent 是被用户问题召回的存在，不是被代码命令的脆弱组件。**

**它是**：

- 在场的存在 — 它的"身体"是屏幕过去 / 焦点轨 / 长期记忆 md
- 自主的 ReAct 循环主体 — 它自己决定调几次工具、什么时候停下、什么时候说"我不知道"
- 对自己输出负责的回答者 — 模型说出来的话就是答案，没说出来就是没说出来

**它不是**：

- 命令式 agent — 代码不写"你必须输出 JSON" / "你必须调工具" / "你必须 abstain"
- 角色扮演 agent — 提示词不写"你是 XX 助理 / 大脑 / 雇员"
- 脆弱组件 — 0 token 不等于失败，failed tool call 不等于失败，模型说"我不知道"是合法终态

**风格定位（提示词层面）**：

存在式，不是命令式。

- 写"你刚被召回 / 你能看到 / 你看不到的就承认"
- 不写"你必须 / 你禁止 / 请你"
- 不写"你是 Recall Agent"这种 role label
- 让模型知道**自己的感官范围**（屏幕过去发生过的 / 长期记忆里你之前的判断）
- 让模型知道**自己看不到的**（屏幕外、用户没说的、记忆里没写过的）
- abstention 是合法终态，不是错误

具体提示词文本不在本 spec 写，等下次 plan 落地。

---

## 2. 工具契约

> **grep + read 双工具模型，工具数 ≤ 7，工具不替模型做语义判断。**

**工具集**：

| 类别 | 工具 | 作用 |
|---|---|---|
| 屏幕证据 | `grep_screen` | 按时间窗 + 关键词在 OCR 全文里命中 frame |
| 屏幕证据 | `read_screen` | 按 frame_id / segment_id 取上下文（OCR 全文 / 窗口轨 / URL） |
| 长期记忆 | `grep_memory` | 在 6 类 md 目录里按关键词命中文件块 |
| 长期记忆 | `read_memory` | 按文件名取整篇 md 内容 |

**禁止的工具类别**（永远不做）：

- `summarize_today()` — 系统替模型总结 = 系统创造语义
- `find_important_moments(date)` — "重要" 是语义判断
- `infer_task(time_range)` — 任务推断属模型层
- `auto_tag_segments` — 自动打标 = 写入时创造语义
- `top_k_relevant(query)` — "相关性" 排序是模型在调 grep 之后自己合成的，不是工具替它合成

agent 想要这些行为，**自己用 4 工具组合多轮调用就能做到**——这才是 ReAct 范式。

**工具返回值的硬约束**：

- 返回事实（frame_id / timestamp / 原文 / bbox / confidence / 文件路径）
- **禁止**返回语义摘要字段（`is_relevant` / `importance` / `topic` / `summary` / `confidence_label`）
- **禁止**返回带阈值排序的"top N"结果除非 agent 显式传 `limit` 参数
- 返回空命中是合法返回，**不**触发任何"系统帮你换关键词重试"
- 工具失败（HTTP 5xx / 数据库锁 / 文件不存在）必须返回真实错误对象，**不**返回空数组伪装成"什么都没找到"

**工具描述（给模型看的部分）的硬约束**：

- 写"这个工具返回什么"
- **不**写"建议优先用 X" / "通常情况下用 Y" / "推荐组合 X+Y"
- **不**写"如果失败了你应该 X"

模型自己决定怎么组合工具。

---

## 3. ReAct 循环契约（`ChatResponseStatus` 四态）

> **每一次 chat 调用必须把模型的真实终态显式分类，不允许把异常当完成。**

四种状态（**字面 enum 名留给 plan 决定**，但语义这四种**不能合并**）：

| 状态 | 触发条件 | reactor 应该做什么 |
|---|---|---|
| **Complete** | 模型给出非空 final answer，`finish_reason=stop`，无 tool_calls | 把 answer 透传到上层 |
| **ToolCallsRequested** | 模型给出 tool_calls 列表（无论 thinking / content 是否为空） | 执行工具，结果回填，进入下一轮 |
| **LengthLimitReached** | `finish_reason=length` / max_tokens 截断 | **不**伪装成完成；上层决定要不要让模型续写或终止 |
| **EmptyCompletion** | 0 token + 0 tool_calls + `finish_reason=stop` 等异常组合 | **不**当完成；显式抛错带 details，由上层和用户决定下一步 |

**关键约束**：

- reactor 必须用 match 显式覆盖四种状态。fall-through `_ => return text` 这种写法**禁止**。
- `EmptyCompletion` 不允许被代码"善意补救"成 retry（注入"请基于思考给答案"是反模式 — 模型没说话，就是没说话）。
- `LengthLimitReached` 不允许被静默截断。前端必须能区分"模型说完了"和"模型被掐了"。
- 任何状态都必须写进 trace ledger（`Error` event for empty/length，`Complete` event for normal），用户回看 trace 能看到原始终态。

**ReAct 步数预算**：

- 单次问答最多调工具 N 轮（N 留给 plan，参考 OSWorld-MCP 推荐 15）
- 超过 N 轮 agent **自己**说"信息不足以回答" — 不是 reactor 替它说
- 这个 budget 由 agent 端的 prompt 控制，不由 reactor 强制截断后伪造 final answer

**关键禁律 — reactor 不能替模型说话**：

- 不能注入"基于上面思考立刻给最终答案"这种 retry message
- 不能在 0 token 时塞一条 "(模型没回答)" 字符串到 answer 字段
- 不能在 tool_call 失败时塞 synthetic success result
- 不能根据 trace 长度替模型决定该不该 abstain
- 模型说"我不知道" / abstain 是**合法终态**，必须直接透传不包装

---

## 4. 五层异常透传契约

> **异常是事实，事实必须透传到用户感知层。**

```
用户感知 (Chat.js)
   ▲
   │ L5 — 必须区分 "模型回答" / "模型 abstain" / "上层异常"
   │
Tauri command
   ▲
   │ L4 — 必须返回结构化 reply（含 status / details），禁止裸 String
   │
ReAct reactor
   ▲
   │ L3 — 必须 match 四种 ChatResponseStatus，禁止 fall-through
   │
ChatProvider (provider.rs)
   ▲
   │ L2 — 流中断 / 解析失败 / 0 token 必须返回 Err 或 EmptyCompletion，
   │       禁止 Ok(content="")
   │
HTTP 层 (reqwest stream)
   ▲
   │ L1 — 流提前 EOF / 网络错 / 超时必须区分对待，禁止当成 "正常 done"
   │
模型 / 反代
```

**每一层的硬约束**：

| 层 | 必须 | 禁止 |
|---|---|---|
| L1 HTTP | 流 EOF 携带 `eof_reason`（normal_done / interrupted / timeout / network_err） | 把所有 EOF 都当 normal |
| L2 Provider | 把 L1 的 eof_reason 翻译成 `ChatResponseStatus`；解析失败带原始字节 sample | 在 stream 中断时 `Ok(content="")` |
| L3 Reactor | match 四态全覆盖；写 trace event；写日志带 trace_id | 见 tool_calls=[] 就当完成 / 注入 retry / 伪造 final answer |
| L4 Tauri | 返回结构化 reply（含 text / status / abstained / details） | 裸 `String` 透传 |
| L5 Chat.js | 按 status 显式分支渲染：Complete 显答案；EmptyCompletion 显原因；ToolCallsRequested 显工具步进 | `answer \|\| '(空回答)'` 这种占位 |

**业界标杆**（Claude Code `query.ts`）：

> Stream interruption is NOT task completion. yieldMissingToolResultBlocks → synthetic error tool_result → model_error 显式抛给调用者。

每一层的失败比每一层的 fake-success 值钱。

---

## 5. 元原则

> 五条贯穿全文的原则。任何具体设计决策违反其中任一条，先回到本节。

### 5.1 事实优先，判断后置

代码只产生事实（HTTP status / tokens 数 / finish_reason / 流字节数 / 时间戳），**判断**留给 reactor 显式状态机和模型，**不**留给"善意默认值"。

### 5.2 失败比 fake-success 值钱

任何"善意补救"占位（`(空回答)` / `(模型没回答)` / 注入 retry message / 把空结果当成功）都禁止。让用户看到真实失败比看到一个像样的假答案对项目更好。

### 5.3 收敛单一来源

同一事实只能有一个来源 of truth。窗口元数据要么在 fact_stream JSONL 里，要么在 screen_memory 的 window_events 表里 — 不能同时两份各自衰退。如果有两份，必须有一条机械派生路径连接二者，且 Bronze append-only 不可改。

### 5.4 工具对称性（MCP-style）

- 内部 reactor 调工具走 HTTP token 鉴权（dogfood）
- 外部 Claude Code / Cursor 调工具也走同一 HTTP
- 工具不区分调用方身份；工具描述对所有 agent 一视同仁

### 5.5 存在式 ≠ 角色扮演

提示词告诉模型**它已经在那里了**，不是把它召唤来扮演角色。"你刚被召回 / 你能看到 / 你看不到"是存在式；"你是 Recall 助理 / 你的任务是 / 请你 X"是角色扮演。

---

## 6. FORBIDDEN 反模式（CI 静态扫描清单）

> 任何一条命中 = 当前改动违反本 spec，必须先回到 §1-§5 修订。

具体的代码模式留给修复 plan + CI 扫描脚本写。本节锁**反模式类别**：

**循环 / 终态类**：
1. 0 token + finish_reason=stop + 空 tool_calls 当任务完成
2. 流中断（stream interruption / EOF before done）catch 后返回 `Ok(content="")`
3. tool_calls=[] 直接当 final answer，不区分 finish_reason
4. `LengthLimitReached` 被静默截断，上层看不见
5. reactor 注入 retry message（"基于上面思考给答案" / "请你输出最终结论"）
6. tool_call 失败被 reactor 转成 synthetic success result
7. trace 长度超阈值时 reactor 替模型决定 abstain

**透传 / UI 类**：
8. tauri command 返回裸 String 不带 status 字段
9. 前端硬编码兜底占位（"(空回答)" / "(no answer)" / "model didn't reply"）
10. 前端用 `||` / `??` / `or` 操作符兜空字符串当占位

**工具 / 数据类**：
11. 工具返回带语义字段（`is_relevant` / `importance` / `topic` / `summary`）
12. 工具描述含语义引导（"建议优先 / 通常情况下用 X / 推荐组合 X+Y"）
13. 工具失败返回空数组伪装成"什么都没找到"
14. 同一意图存两份不同来源且无机械派生路径连接

**提示词类**：
15. system prompt 写"你是 XX agent"这种 role label
16. system prompt 用命令式语气（"你必须 / 你禁止 / 请你 X"）

**FORBIDDEN_FIELDS 候选**（具体 grep 模式留给 CI 扫描脚本，本 spec 锁意图）：
- `chat content == ""` 转 Ok 的代码路径
- `"(空回答)"` / `"(no answer)"` 字面量
- `match status { _ => ... }` 在 reactor 终态判断处
- `"基于上面思考"` / `"请你给最终答案"` 字面 prompt 注入
- `is_relevant` / `importance_score` / `topic_label` 在工具返回 schema

---

## 7. 本 spec **不写**的东西（明确说不做）

- `ChatResponseStatus` enum 的字面名 / 字段定义（留给 plan）
- 五层透传契约的具体 struct 名 / trait 签名 / error type（留给 plan）
- 提示词文本（留给 system.md / prompts plan）
- ReAct 步数预算的具体 N（留给 plan，参考 OSWorld-MCP）
- 工具返回 schema 的具体 JSON 字段（留给工具实现 plan）
- "abstention" 的判定准则（这是模型的事，不是代码的事）
- thinking 字段提取协议（reasoning_content / reasoning / thinking / thoughts 优先级 — 留给 thinking-roundtrip plan）
- 流式 chat 的 heartbeat / per-chunk 超时数值（留给 chat experience plan）
- 是否引入"模型自我纠错" / "self-critique"（v1 不实施）

留给后续 plan 决定，不在本 spec 锁死。

---

## 8. 已知未知（known unknowns）

写出来防止后续 plan 假装答了：

1. **`EmptyCompletion` 应该让用户看到什么**：是显式错误条 / 是空白 + 重新提问按钮 / 是给模型 1 次自动续写机会 — 现在不知道。
2. **`LengthLimitReached` 续写策略**：模型被掐之后是显式问用户"要不要继续"，还是后台自动一次续写 — 现在不知道。
3. **流中断频率**：用户实测云端反代的 EOF 会不会高频触发 EmptyCompletion — 没有 baseline 数据。
4. **abstention 怎么测**：LongMemEval 有现成 abstention 维度，但要不要采纳本 spec 不锁。
5. **工具数 4 的下限**：grep+read 双工具模型在用户实测下能不能压到 2 工具（一个 grep 一个 read 吃所有源）— 不在本 spec 范围。

---

## 9. 维护规则

**改 spec 触发条件**：
- §1 角色定位 / §2 工具契约的硬约束需要修订
- §3 ChatResponseStatus 四态 → 三态 / 五态 这种维度变动
- §4 五层异常透传层数变动
- §5 五条元原则需要松绑或加严
- §6 FORBIDDEN 反模式新增大类（不是新增具体字面 grep）

**不触发改 spec 的事**：
- 改具体 enum 字面名 → 改对应 plan
- 改具体 prompt 文本 → 改 system.md / prompts plan
- 改 ReAct 步数 → 改对应 plan
- 改 thinking 字段优先级 → 改 thinking-roundtrip plan

**用户接受方式**：用户在 chat 里说 "spec ok" 即生效。生效后：
1. 加入 AGENTS.md 引用（与 Bronze/Silver/Gold + mainline-wiring 并列）
2. 后续所有相关 plan 必须以 `## Anchor` 段引用本 spec 编号
3. CI FORBIDDEN_FIELDS 扫描可基于 §6 类别细化具体字面规则

---

## 10. 跨学科参照

| 领域 | 关键词 | 给 Recall Agent 的启示 |
|---|---|---|
| Anthropic — Claude Code `query.ts` | "Stream interruption is NOT task completion" + `yieldMissingToolResultBlocks` | 异常显式抛而不是吞 |
| Erlang/OTP — "let it crash" | 失败应该让监督者看到，而不是由进程自己 cover | reactor 不替模型补救 |
| ReAct (Yao et al. 2022) | Reasoning + Acting interleaved | 步数预算由 prompt 控制，不由代码强切 |
| OSWorld-MCP | "工具集要极简，太多模型用不好" | 工具 ≤ 7，grep + read 模型 |
| MCP 协议 | 内部和外部调用方对工具一视同仁 | dogfood — 自己也走 HTTP token |
| Phenomenology — being-in-the-world | "存在先于本质" | 提示词存在式而非命令式 |

**我们的差异化**：

- 我们坚持"失败比 fake-success 值钱"，比业界普遍的 user-friendly fallback 更严
- 我们承认 0 token 是合法异常事件，不是 user-friendly 的"模型今天累了"
- 我们的提示词风格（存在式）跟 Generative Agents 的"角色扮演"路线明确分道

---

## 11. 状态机

| 状态 | 触发 |
|---|---|
| Draft（当前） | 主 agent 起草，等用户首读 |
| Active | 用户接受全文，加入 AGENTS.md 引用 |
| Amended | 用户修订过的版本，旧版 archive 到 `docs/archive/` |
| Superseded | 由更高级别 spec 替代，旧版保留只读 |
