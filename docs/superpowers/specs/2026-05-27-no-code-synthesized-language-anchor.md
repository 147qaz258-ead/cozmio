# 代码不许合成语言锚点 spec

Date: 2026-05-27
Type: Architectural anchor (顶级硬约束 — 与 Bronze/Silver/Gold / mainline-wiring / loop-tool-fault 同级)
Status: Drafted, awaiting user accept
Anchors:
- `docs/superpowers/specs/2026-05-25-bronze-silver-gold-anchor.md` §2 — 代码不能过滤事实
- `docs/superpowers/specs/2026-05-26-recall-agent-loop-tool-fault-anchor.md` §6 — FORBIDDEN 反模式
- `AGENTS.md` — 语义边界（第一硬约束）

---

## 0. 这份 spec 是什么

**这是项目第四条硬约束。**

> **代码不许合成任何会进入用户视野、或会被审计当成模型/工具输出的人类语言文本。**

不是"少写"。**不许写**。

这条 spec 故意短。短的意义不是简洁，是**让违反它的 PR 在 review 第一秒就被打回**，不需要解释、不需要讨论"是不是有合理例外"。**没有例外**。

---

## 1. 触发本 spec 的事件（事实证据，2026-05-27 00:34）

用户截图（cozmio Chat 面板）：

```
Cozmio
调用失败
✓ 思考完成 (step 0, 15tok)
🔧 调用工具：grep_screen  参数：{"query":""}
↳ grep_screen ok=true 耗时 23ms
✓ 思考完成 (step 1, 0tok)
✗ model 出错: EmptyCompletion: content empty + no tool_calls;
  thinking=0ch, completion_tokens=0, finish_reason=stop

Cozmio
EmptyCompletion: content empty + no tool_calls;
thinking=0ch, completion_tokens=0, finish_reason=stop
```

cozmio.log 同一时段：

```
2026-05-27 00:34:09 [ERROR] reactor.rs:237 | [recall_agent::reactor] step 1
EmptyCompletion: content empty + no tool_calls; thinking=0ch,
completion_tokens=0, finish_reason=stop
2026-05-27 00:34:09 [INFO] commands.rs:74 | recall_send_message
session=... ok abstained=true no_evidence_warning=false text_len=101 steps=1
```

**用户作为人能看到的全部信息只有以上 6 行**。其中：

| 显示文本 | 来源 |
|---|---|
| `调用失败` | Chat.js / reactor 模板字符串 |
| `思考完成 (step 0, 15tok)` | Chat.js / reactor 模板字符串 + token 计数 |
| `调用工具：grep_screen 参数：{"query":""}` | Chat.js 拼接（label 是代码写的） |
| `↳ grep_screen ok=true 耗时 23ms` | Chat.js 拼接 |
| `model 出错: EmptyCompletion: content empty + no tool_calls; thinking=0ch, completion_tokens=0, finish_reason=stop` | reactor `format!` |
| 红色气泡里同一句 | reactor `format!` 又被当 final answer 渲染 |

**模型真正输出了什么**：

- step 0：15 字符 thinking + 1 个 grep_screen tool_call(query="") — **thinking 原文 0 行 log，0 像素 UI 显示**
- step 0 工具返回：grep_screen 真实返回的 hits / 0 hits / SQL 内容 — **0 行 log，0 像素 UI 显示**
- step 1：0 tokens content，0 tool_calls，finish_reason=stop — **原始 SSE NDJSON 0 行 log，0 像素 UI 显示**

**用户当下脑子里只有一件事**：模型到底说了什么？我看不到。**代码替它说了"调用失败""EmptyCompletion: ..."当成它的话给我看**。

---

## 2. 硬约束（不许违反，没有例外）

### 2.1 禁律

> **凡是会被用户、审计者、下游 agent 看成"模型输出 / 工具输出 / agent 输出"的文本，都必须是模型 / 工具 / agent 的字面 raw 输出，不许是代码合成。**

具体禁止：

1. 禁止 `format!("model 出错: {}", e)` / `format!("调用失败")` / `"(空回答)"` / `"EmptyCompletion: ..."` 之类**人话拼接** **进入 ChatResponse / RecallChatReply / RecallProgressEvent / final answer 字段**。
2. 禁止 Chat.js 把 enum / 错误类型 / 状态枚举映射成中文短语（"调用失败" / "思考完成" / "model 出错"），**当成 agent 行为写进 transcript**。
3. 禁止 reactor 因为 status = EmptyCompletion / LengthLimitReached / ToolCallsRequested / Complete 中**任何一个**而**编一段中文/英文当成 agent 的话**。
4. 禁止 provider 在 SSE / NDJSON 异常时（解析失败、断流、空 chunk、HTTP 5xx）拼一段中文/英文 message 给上层，**必须把原始 bytes / 原始行 / HTTP 状态原文透到日志和上层 Result::Err**。
5. 禁止"工具结果"被 Chat.js 摘要成图标 + 短语（`✓` / `↳ grep_screen ok=true 耗时 23ms`）当 transcript 单元，**工具的真实 JSON 必须可见**。
6. 禁止"思考完成 (step N, Mtok)"这种 **代码生成的进度伪标签**。要么显示 thinking 原文，要么不显示，**不许显示总结**。
7. 禁止"abstained=true"这种 boolean 在前端被翻译成中文标签。
8. 禁止 `format!` / template literal / 字符串拼接生成的人话进入 cozmio.log 的 ERROR / WARN 级别**作为 root cause 描述**，**必须** 把模型 / HTTP / DB 的原始 payload 一起带上。

### 2.2 边界（什么允许）

允许的代码字符串只有 **3 种**：

1. **机械事实标签**：列名 / 字段名 / 数字 / ID / 时间戳 / 文件路径。例：`completion_tokens=0` 是允许的（这是机械计数事实）。
2. **静态 UI chrome**：菜单项、按钮文字、设置项标题、分组标题、tab 名 — 这些是 UI 框架文本，不是 agent 输出。
3. **用户自己输入的内容回显**：用户气泡里显示用户自己打的字。

**不允许**的所有"description / explanation / message / status_text / error_summary / progress_text"字段。这些字段的值要么来自模型 raw 输出，要么直接显示 raw 数据结构，**不许由代码合成**。

### 2.3 一句话判定法

> **一段字符串如果在代码里能被搜到 grep 字面量，又会进入用户视野并让用户以为这是模型/工具/agent 在说话 —— 立刻删。**

---

## 3. 为什么这条这么严（不要重新讨论这件事）

用户 2026-04 起反复表达过同一意思（每次用不同表述，已超过 30 次）：
- "我对于代码包装语义零容忍"
- "代码不能承接语义"
- "不要让代码传递意图，要让 Agent 合成事实"
- "代码不允许过滤事实"
- "他奶奶的是不是有毛病整天搞这种东西"

工程上的代价是清楚的：
- 代码合成的人话**让 root cause 隐形**（用户看不到模型真实输出，无法判断是模型 bug、SSE bug、还是上游云端 bug）
- 代码合成的人话**让 agent 的能力上限被锁死**（模型即便能输出 Markdown / Mermaid / 代码块 / 引用，前端拼的"调用失败"四个字盖住一切）
- 代码合成的人话**让用户对项目失去信任**（每次出问题用户看到的是同一种 placeholder，根本不知道哪里坏）
- 代码合成的人话**让 Curator / 长期记忆吃错事实**（"调用失败"被记进 trace，未来 Recall grep 时把这段假话当历史）

**这条不是工程偏好，这是产品定义。** Cozmio 是"AI 进入真实世界的存在层"。如果代码替它说话，它就**不是存在**，是**一个被代码扮演的程序**。这跟 prompt 锚点 spec §3 的"存在式不是角色扮演"是同一件事的两面。

---

## 4. 当前已知违反点（fact snapshot, 2026-05-27）

> 这一节是事实快照。修复时**追加新发现**，不删旧的。

### 4.1 前端 (Chat.js / Settings.js / 任何 .js)

| 编号 | 位置 | 违反内容 |
|---|---|---|
| LANG-F-01 | Chat.js 渲染 progress 事件 | "思考完成 (step N, Mtok)" — 代码合成进度短语 |
| LANG-F-02 | Chat.js 渲染 tool_call_started | "调用工具：{tool_name} 参数：{json}" — "调用工具" 这四字是 label，标签 OK 但要求 raw json 完整不缩短 |
| LANG-F-03 | Chat.js 渲染 tool_call_completed | "↳ {tool_name} ok={bool} 耗时 {ms}ms" — `ok=true` 翻译 boolean 是包装；`耗时` 是 label OK 但 `ok` 必须删 |
| LANG-F-04 | Chat.js 渲染 reactor.error | "✗ model 出错: {raw}" — "model 出错" 是合成；raw 部分如果是 reactor 自己合成的也算违反 |
| LANG-F-05 | Chat.js final answer 气泡 | 把 reactor 合成的 "EmptyCompletion: ..." 当 final answer 渲染 |
| LANG-F-06 | Chat.js | "调用失败" 红 banner — 顶级标题代码合成 |
| LANG-F-07 | Chat.js handleProgress 路径 | thinking 原文 chunk 没渲染（被 step 摘要替代）|

### 4.2 后端 reactor (recall_agent/reactor.rs / memory_curator/reactor.rs)

| 编号 | 位置 | 违反内容 |
|---|---|---|
| LANG-B-01 | recall_agent/reactor.rs:237 | `format!("step {} EmptyCompletion: content empty + no tool_calls; thinking={}ch, completion_tokens={}, finish_reason={}", ...)` 这串文本被前端当 reply 渲染 |
| LANG-B-02 | recall_agent/reactor.rs MaxStepsExceeded 分支 | `MaxStepsExceeded: 已用满 N 步工具调用预算` — 中文短语，代码合成 |
| LANG-B-03 | recall_agent/reactor.rs chat-Err 分支 | `TransportError: {e}` — 前缀代码合成 |
| LANG-B-04 | recall_agent/reactor.rs evidence-warning | (历史已删) `⚠️ 此回答缺少屏幕证据引用，可能不可靠\n\n{}` — 前缀代码合成 |
| LANG-B-05 | recall_agent/commands.rs RecallChatReply.text | text 字段如果是 reactor 合成的就违反 |
| LANG-B-06 | recall_agent/reactor.rs progress emit | 各种 step / status / abstain_reason 的 enum-to-string 映射如果用中文也算 |
| LANG-B-07 | memory_curator/reactor.rs | （需扫描）curator 在 trace / consumption.jsonl 里写"abstain reason"中文短语 |

### 4.3 后端 provider (recall_agent/provider.rs)

| 编号 | 位置 | 违反内容 |
|---|---|---|
| LANG-P-01 | OllamaChatProvider error path | `format!("Ollama not reachable: {e}")` 等中英前缀拼接 — 必须改为透传原始 reqwest::Error 链 + HTTP 状态原文 + body 原文 |
| LANG-P-02 | OpenAICompatibleProvider SSE 异常 | （需扫描）SSE 解析失败 / 断流 / 空 chunk 时是否 format! 一段消息上抛 |
| LANG-P-03 | compute_chat_status | 任何返回 String 的描述字段如果是合成的都算 |
| LANG-P-04 | provider 不 log 原始 NDJSON / SSE 行 | 现状：每行 chunk 不入 cozmio.log。事实层不可见 → 用户/审计无法判断模型究竟说了什么 |

### 4.4 其他散点

| 编号 | 位置 | 违反内容 |
|---|---|---|
| LANG-X-01 | tool_client.rs / agent_query_api 异常路径 | 工具失败时的人话错误描述（需扫描）|
| LANG-X-02 | session.rs warmup_ollama / health_check | "skipping warmup ..." 这类是 INFO 级日志 OK，但**不能进 ChatResponse / RecallChatReply** |
| LANG-X-03 | trace writer | trace 字段里如果存了代码合成的 "abstain_reason" 中文，会污染 Curator |

---

## 5. 修复契约（不写在本 spec — 留给后续 fix plan）

本 spec 不写"怎么修"。本 spec 只写"什么不许"。修复 plan（编号 `2026-05-27-no-code-synthesized-language-fix-plan.md`，由用户接受本 spec 后开写）必须包含：

1. **逐项消除 §4 列出的所有违反**。
2. **改造 cozmio.log**：每个 chat turn 输出至少以下原文行（INFO 级 + truncate 上限 8 KB）：
   - 模型每个 SSE / NDJSON chunk 的原始一行（thinking delta / content delta / tool_calls delta）
   - 模型 finish_reason 字段原文
   - 工具被调用时的 raw args JSON
   - 工具返回的 raw response JSON（HTTP body 截 8 KB）
   - HTTP 错误的 status code + body 原文
3. **改造 RecallChatReply / RecallProgressEvent**：所有"消息"字段必须是 `Vec<RawChunk>` 而非 `String`。`RawChunk` 是 enum：
   - `ThinkingDelta(String)` — 模型 thinking 字段的原文一段
   - `ContentDelta(String)` — 模型 content 字段的原文一段
   - `ToolCallStarted { name: String, args_json: String }` — args_json 是模型给的 raw
   - `ToolCallReturned { name: String, response_json: String }` — response_json 是工具 raw
   - `ProviderEnded { finish_reason: String, completion_tokens: u32, prompt_tokens: u32 }` — 字段是 raw 数字
   - `Error { kind: ErrorKind, raw: String }` — kind 是机械枚举，raw 是 HTTP body / SSE 行 / reqwest::Error::to_string()，**不带任何代码合成的解释**
4. **改造 Chat.js**：
   - thinking 渲染 = ThinkingDelta 原文，按 `<details>` 折叠（user 可展开）
   - content 渲染 = ContentDelta 原文，按 markdown 渲染
   - tool_call_started 渲染 = `name + raw args JSON` 的代码块，不带翻译
   - tool_call_returned 渲染 = `name + raw response JSON` 的代码块（限高 + 滚动），不带翻译
   - finish_reason / 错误渲染 = 机械键值对的代码块（`finish_reason: stop\ncompletion_tokens: 0\n...`），**不许有"调用失败"/"model 出错"任何中文短语**
5. **删除所有 §4 列举的 format! / 字符串模板**，替换为透传或机械键值对。
6. **CI 静态扫描**：新增 `verification/scan_no_synthesized_language.ps1`，规则：
   - `cozmio/src-tauri/src/recall_agent/**/*.rs` 不许出现 `format!("...{中文}.*"` 或 `format!("...{english phrase}.*"` 后跟 `: {}"`
   - `cozmio/src-tauri/src/memory_curator/reactor.rs` 同上
   - `cozmio/src-tauri/src/components/Chat.js` 不许出现 `'调用'` `'思考'` `'失败'` `'出错'` `'完成'` 等中文短语**作为输出文本**（label-only context 通过白名单豁免，需在 PR 描述列出）
   - 白名单文件：`verification/synthesized_language_whitelist.txt`，每行 `<file>:<line>:<reason>`，新增条目必须有 reason

---

## 6. 元设计与既有 spec 的关系

这条 spec 与项目其他三条硬约束**形状相同**：

| Spec | 锁的事 | 反例 |
|---|---|---|
| Bronze/Silver/Gold (2026-05-25) | 代码不能过滤事实 | hamming threshold |
| mainline-wiring (2026-05-26) | 代码不能假装"已接好" | "fact_stream runs independently" 但实际死了 |
| recall-agent-loop-tool-fault (2026-05-26) | 代码不能替模型决策 | retry / 伪造 final answer / 注入 placeholder |
| **no-code-synthesized-language (本 spec)** | **代码不能替模型说话** | "EmptyCompletion: ..." 当 final answer |

四条 spec 都来自同一个根 axiom（AGENTS.md 第一硬约束）：**代码只提供事实边界，语义解释权属于 Agent**。每一条独立可 grep / 可 CI / 可一票否决，**不互相覆盖**。

本 spec 升级到与其他三条同级的硬约束 — 任何 plan 的 verification 段从今往后必须**显式过 4 条 anchor**，不是 3 条。

---

## 7. 维护规则

**改 spec 触发条件**（极少）：
- §2.2 三个边界例外要新增或加严
- §2.3 一句话判定法的措辞要替换

**不触发改 spec 的事**：
- §4 新发现违反点 → 直接追加
- §4 修复 → 删行
- 修复 plan 的具体步骤 → 改 plan
- 静态扫描脚本规则 → 改 ps1 / 加 whitelist

**用户接受方式**：用户在 chat 里说 "spec ok" 或 "我接受锚点 spec" 即生效。生效后：
1. AGENTS.md 加 `### 代码不许合成语言锚点` 章节（与其他三条 anchor 并列）
2. 后续所有 plan / spec / commit message / review 必须以 `## Anchor` 段引用本 spec
3. CI 跑 `scan_no_synthesized_language.ps1`，红了不许 merge
4. 任何 PR 增加白名单条目必须用户单独 approve（不允许"顺手"加白名单）

---

## 8. 本 spec **不写**的东西（明确说不做）

- 怎么修 §4 列出的所有违反点（留给 fix plan）
- 具体 ps1 实现细节（留给 fix plan）
- RawChunk enum 的具体字段顺序 / serde tag（留给 fix plan）
- Chat.js 的具体 CSS / 布局（留给 fix plan）
- "label" 和 "synthesized message" 的边界细节（§2.2 三种 + §4 列举已覆盖；剩下的 corner case 由 fix plan 列白名单）

---

## 9. 状态机

| 状态 | 触发 |
|---|---|
| Draft（当前） | 主 agent 起草，等用户首读 |
| Active | 用户接受全文，AGENTS.md 加锚点引用 + CI 加扫描脚本 |
| Amended | 用户修订过的版本，旧版 archive |
| Superseded | 由更高级别 spec 替代，旧版保留只读 |

---

## 10. 一句话标准

> **代码替模型说话 = bug，不是 feature。每一句"调用失败" / "思考完成" / "EmptyCompletion: ..." 都是 bug。看见就删。**
