# Claude Code 风格消息渲染 design

Date: 2026-05-28
Type: Design (UI 渲染层目标态描述)
Status: **Drafted**, awaiting user accept
Anchors:
- `docs/superpowers/specs/2026-05-27-no-code-synthesized-language-anchor.md` — 代码不许替模型说话
- `docs/superpowers/specs/2026-05-27-no-code-synthesized-language-fix-design.md` — RawChunk 透传管道（数据契约层，已落地）

---

## 0. 这份 design 是什么

回答**"chat 面板上一个 turn 应该长什么样、怎么交互"**。

不回答**"哪个 file:line 怎么改"**——那是后续 plan（`2026-05-28-claudecode-style-rendering-plan.md`，等本 design 接受后再起）的事。

不回答**"后端数据契约怎么定"**——`RawChunk` / `ChatProviderError` / `ReactorResult` 在 `2026-05-27-no-code-synthesized-language-fix-design.md` 已经定下来并落地，本 design 把它当输入，不动。

本 design 的核心断言：

> **数据契约（RawChunk）干净，不等于 UI 干净。**
>
> 现状是后端把每个 RawChunk variant 序列化成 JSON 后，前端用一个无差别遍历器把 `kind` 字段当 label、把 `raw` 字段当内容平铺渲染。屏幕上出现的"raw"、"provider_ended"、"thinking_delta" 这种英文短词，**不是模型说的、不是工具说的、不是用户输入的，是前端把后端协议字段名暴露给了用户**。
>
> 这违反**用户原话**："我是不希望暴露程序化的内容的"。

---

## 1. 当前事实快照（fact snapshot, 2026-05-28）

**用户截图证据**（两张，2026-05-27 早晨）。同一个 chat turn，模型已经流畅回答了一段中文话——但屏幕上看到的是：

```
Cozmio
  · raw
  · raw
  · raw
● grep({"pattern": "2026-05-28.*active_window_changed"})
  · provider_ended
● grep({"pattern": "2026-05-28.*active_window_changed"})
  ⎿ grep
    raw
      [{"output":"(grep pattern=\"2026-05-28.*active_window_changed\" mode=\"files_with_matches\"...)
        /\\n"}]
  · raw
  · raw
  [DONE]
  · provider_ended

Cozmio
  · raw
  根据目前的检索结果，我看到今天 (2026-05-28) 你主要在处理与
  · raw
  上周看了什么"和"今天用了哪些 app"相关的查询。在更早的记录中，我注意到
  · raw
  你询问过关于"你还记得我们之前看过什么"的问题。
  · raw
  ...
  · raw
  {"id":"03ANxe6QAzrs694PIvxgwQI", "object":"chat.completion.chunk", "created":1779904720,
   "model":"gemini-3-flash-preview", "choices":[{"index":0, ...}]}
```

**屏幕上能数得出来的 41 个 "raw" / "provider_ended" / "grep" / "[DONE]" 字样，全部是后端协议字段名**：

| 屏幕字符 | 实际来源 | 用户视角 |
|---|---|---|
| `raw` | `RawChunk::ThinkingDelta { raw: String }` 字段名 | 看不懂 |
| `raw` | `RawChunk::ContentDelta { raw: String }` 字段名 | 看不懂 |
| `raw` | `RawChunk::ProviderRawLine { raw: String }` 字段名 | 看不懂 |
| `provider_ended` | `RawChunk::ProviderEnded` enum tag | 看不懂、且本来就**不该渲染**（design §6 明文写"无 chrome，仅入 cozmio.log"） |
| `grep` | `RawChunk::ToolCallReturned.name` 二次出现（与 ToolCallStarted 重复） | 冗余 |
| `[DONE]` | OpenAI SSE 流末尾 sentinel 字面 | 不该出 UI |

**root cause**：`2026-05-27-no-code-synthesized-language-fix-design.md` §6 写了正确的视觉规则（`※ Thinking…` / `● {name}({args_json})` / `⎿ {response_json}` / ProviderEnded 不渲染 / Error 红圆点）——但 Chat.js 的渲染路径**没真正按 §6 落地**，退化成了"按 chunks 顺序遍历，每个 chunk 打 `kind` 当 label，再 dump `raw` 字段"。

design §6 → 实施的传递链断了。**RP-9（v3 视觉）没真正交付**，或者交付了但被一个临时 dump 实现盖掉。

---

## 2. 参照系：Claude Code 怎么做

主 agent 已读 `D:\C_Projects\Agent\claude-code\src\components\messages\` 下三个核心组件源码：`AssistantTextMessage.tsx` / `AssistantThinkingMessage.tsx` / `AssistantToolUseMessage.tsx`。下面摘记每段的形状特征——**屏幕上 0 个字符是后端字段名 / enum tag**。

### 2.1 AssistantTextMessage —— 直接 markdown，无 label

```tsx
return (
  <Box flexDirection="row">
    {shouldShowDot && (
      <NoSelect fromLeftEdge minWidth={2}>
        <Text color={isSelected ? 'suggestion' : 'text'}>{BLACK_CIRCLE}</Text>
      </NoSelect>
    )}
    <Box flexDirection="column">
      <Markdown>{text}</Markdown>
    </Box>
  </Box>
)
```

模型 content 是一个完整字符串 `text`，直接喂给 `<Markdown>`。屏幕上只有：

```
●  根据目前的检索结果，我看到今天 (2026-05-28) 你主要在处理…
```

一个 `●` chrome 圆点 + markdown 渲染过的正文。**没有"raw"、没有"content_delta"、没有"choices[0]"**。

特殊 case（rate limit / context overflow / API timeout / token revoked / credit too low / org disabled / user abort）走专门组件 `RateLimitMessage` / `InvalidApiKeyMessage` / `InterruptedByUser` 等——**不是裸 dump 错误字段**。

### 2.2 AssistantThinkingMessage —— 视觉弱化显示

```tsx
const shouldShowFullThinking = isTranscriptMode || verbose
const label = '∴ Thinking'

if (!shouldShowFullThinking) {
  return (
    <Box marginTop={addMargin ? 1 : 0}>
      <Text dimColor italic>
        {label} <CtrlOToExpand />
      </Text>
    </Box>
  )
}

return (
  <Box flexDirection="column" gap={1}>
    <Text dimColor italic>{label}…</Text>
    <Box paddingLeft={2}>
      <Markdown dimColor>{thinking}</Markdown>
    </Box>
  </Box>
)
```

Claude Code 的默认状态用户**只看到一行灰色斜体**：

```
∴ Thinking [Ctrl+O to expand]
```

**Cozmio 的差异**：Thinking 是模型推理过程，虽然是"程序化的内容"，但 Cozmio 选择**默认展开但视觉弱化**——用灰色 + 斜体 + `∴` 符号标识，让用户能看到模型在想什么，但不喧宾夺主。用户可通过设置项选择折叠或隐藏。

### 2.3 AssistantToolUseMessage —— polymorphic tool registry

```tsx
const tool = findToolByName(tools, param.name)
const input = tool.inputSchema.safeParse(param.input)
const data = input.success ? input.data : undefined

const userFacingToolName = tool.userFacingName(data)
const renderedToolUseMessage = tool.renderToolUseMessage(data, ...)

return (
  <Box flexDirection="row">
    <ToolUseLoader shouldAnimate={...} isUnresolved={...} isError={...} />
    <Text bold backgroundColor={...}>{userFacingToolName}</Text>
    {renderedToolUseMessage !== '' && <Text>({renderedToolUseMessage})</Text>}
    {tool.renderToolUseTag?.(data)}
  </Box>
)
```

**`Tool` 接口本身就是 polymorphic 渲染对象**：

```ts
interface Tool {
  name: string                                      // 'Bash'（内部 id）
  userFacingName(input): string                     // 'Bash' / 'Read' / 'Edit'
  renderToolUseMessage(input): string               // 'npm install' / 'src/foo.ts:42-58'
  renderToolUseProgressMessage(messages): ReactNode // 流式进度
  renderToolUseQueuedMessage(): ReactNode           // 排队中
  renderToolUseTag?(input): ReactNode               // 边角 tag（timeout / model / resume id）
}
```

屏幕上看到的是：

```
●  Bash(npm install)
   ⎿  Done (3.2s)
```

不是：

```
●  tool_call_started
   {"name":"Bash","args_json":"{\"command\":\"npm install\"}"}
```

每个 tool 自己**翻译自己**。代码不是替模型说话——`Bash` 这个名字不是 agent 的话，是 tool 的标识；`(npm install)` 是从 tool input 里**机械提取**的字段，不是新合成的句子。

### 2.4 三个组件的共同特征

1. 屏幕上每一个英文 / 中文字符要么是 **`<Markdown>` 渲染过的模型 raw bytes**，要么是 **静态 UI chrome**（`●` `∴` `⎿` 字体颜色 italic dim CSS 类），要么是**每个 Tool 自己提供的 polymorphic userFacingName / renderInput**。
2. 后端协议字段名（`thinking` / `text` / `tool_calls[i].input` / `finish_reason` / `usage.completion_tokens`）**0 字符出现在 UI 上**。
3. Thinking 默认隐藏，要主动展开。
4. 错误按类型路由专用组件，不平铺数据结构。

这就是用户说的"正常的一段话"。

---

## 3. 设计原则

### 3.0 设计哲学（顶级约束）

> **模型是常量，工具/UI 是变量。**

Cozmio 跑第三方模型（gemini-3-flash-preview / qwen3-vl / 未来可能接入的其他模型），**模型是外部常量，不可训练**。这与 Claude Code 的闭环（Anthropic 自己训练 Claude + 自己设计工具 + 自己写 UI）不同。

这意味着设计取向必须严格：

| 层 | 角色 | 约束 |
|---|---|---|
| **模型** | 常量 | 选已经擅长 markdown + structured tool_calls + reasoning 的模型；不试图改它的天性 |
| **Prompt** | Enabling | 告诉模型"有哪些工具、它们做什么"是 enable；告诉模型"回答时要用 markdown 列表"是 constrain（且经常无效） |
| **工具/UI** | 变量 | 名字、schema、registry、chrome、折叠规则全部为模型自然输出服务 |

**判定标准**：任何 design 条款 / plan RP 如果需要"prompt 让模型配合 X"才能成立，那个条款/RP 就该被打回。

**具体到本 design**：

| 现象 | 模型迎合 UI（❌ 禁止） | UI 迎合模型（✅ 本 design） |
|---|---|---|
| content 是 markdown | prompt 加 "请用 markdown 回答" | UI 直接走 markdown 渲染器（模型默认 markdown） |
| thinking 默认折叠 | prompt 让模型 "thinking 部分简短" | UI 把 thinking 包进 `<details>` |
| 工具显示成 `Grep(pattern)` | prompt 让模型 "调工具时先说 'I will search...'" | tool registry 把 `grep_screen.name + args.pattern` 投影成 `Grep(pattern)` |
| 错误显示 `(no response)` | prompt 让模型 "无法回答时说 '没有数据'" | UI 看到 `EmptyCompletion` chunk 渲染静态 chrome label |

本 design §4 所有条款都走右边一列。**0 处需要改 prompt 让模型配合**。

**out of scope（但相关）**：backend tool 的命名本身（`grep_screen` vs `Grep`、`get_screenshot` vs `Screenshot`）是否对模型友好——这是另一个 spec 的事（"agent_query_api tool naming review"），不在本 design 范围。但如果之后做，是值得做的——`grep_screen` 这种 compound name，模型每多想一步推断"在 screen 上 grep 什么"，就少一点自然。

**§3.0 审计确认**：本 design §4 / §5 所有条款经逐项检查，**0 处需要模型通过 prompt 配合**。所有视觉规则（thinking 折叠 / tool registry / error routing / chrome 字符）都是前端单方面实施，模型只需要继续输出它已经擅长的 markdown + structured tool_calls + reasoning。

### 3.1 与 anchor 关系（约束 A / B 拆分）

把 anchor `2026-05-27-no-code-synthesized-language-anchor.md` 的禁律拆开来重读，会发现 anchor 实际锁的是两个**正交**约束，但 anchor 文本只显式写了第一条：

| 约束 | 内容 | anchor 现状 |
|---|---|---|
| **A. 代码不替模型说话** | 屏幕上凡是看起来像"模型 / 工具 / agent 在说话"的句子，必须是模型 / 工具 / HTTP 字面字节 | anchor §2.1 显式写了 |
| **B. 代码不暴露后端数据结构给用户** | 屏幕上凡是被用户看到的 label / chrome / 标签，不许是后端协议的字段名 / enum tag / 类型名 | anchor 没写 |

A 约束**内容字符的来源**（必须是 raw bytes）；B 约束**chrome 字符的形态**（必须是 UI 设计的产物，不是数据结构泄漏）。

现在的 bug 卡在 B：RawChunk variant 的 `kind` 序列化值（`"thinking_delta"` / `"content_delta"` / `"provider_ended"` / `"tool_call_started"`）和字段名（`"raw"` / `"args_json"` / `"response_json"`）被前端原样当 UI label 渲染。**这不违反 A**——前端没合成新句子，纯粹是把后端 enum tag 平铺出来——**但显然违反产品意图**。

### 3.1 anchor 应该补一条（建议，本 design 不直接改 anchor）

> **§2.1 #9（建议新增）**：禁止把后端协议层的字段名 / enum 标签 / 类型名 / kind 字符串渲染到用户视野作为 UI label。包括但不限于 `raw` / `kind` / `content_delta` / `thinking_delta` / `tool_call_started` / `tool_call_returned` / `provider_raw_line` / `provider_ended`。这些是机器读的字段名，不是给人看的标签。

> **§2.2 #4（建议新增）**：允许 **polymorphic UI 投影**——每个 Tool 在前端 registry 注册自己的 `userFacingName` / `renderInput` / `renderResultSummary`；每个 ErrorKind 在前端 registry 注册自己的静态 chrome label。registry 的字符串属于 §2.2 #2 静态 UI chrome 的扩展，不属于"代码合成模型语言"。

最终措辞由 anchor 修订单独走（不在本 design 内）。本 design 在 §4 / §5 假定这两条已经接受。

### 3.2 polymorphic UI 投影 vs 代码合成的边界

**允许**（属 polymorphic UI 投影）：

- `Bash` 是 `bash_tool` 的 userFacingName（一个标识，不是合成句子）
- `(npm install)` 是从 `args.command` 字段机械提取的字面字符串
- `12 matches` 是从 `response.matches.length` 机械计数得到的（一个数字 + 一个静态名词 chrome）
- `(no response)` 是 `ErrorKind::EmptyCompletion` 的静态 chrome label
- `∴ Thinking` 是 thinking 折叠时的静态 summary 文字

**禁止**（属代码合成模型语言）：

- "用户希望搜索关键词 'foo'" — 把 args 翻译成意图描述
- "找到 12 个匹配，看起来都是日志文件" — 给数字加性质判断
- "模型暂时没回应，可能是网络问题，建议重试" — 给错误编故事
- "我们刚才一起讨论了..." — 模型口吻的旁白

界限：**机械提取字段 / 计数 / 字面常量 → 允许**；**给数据加形容 / 解释 / 推断 → 禁止**。

---

## 4. 期望的视觉与行为

### 4.1 一个完整的 turn 长什么样

用户问 "你还记得我们之前看过什么"，模型先思考、调一次 grep，再回答。期望屏幕（**默认 quiet 模式**）：

```
你
  你还记得我们之前看过什么

Cozmio
  ∴ 我准备先 grep 一下窗口切换记录，看看用户最近活跃的应用是
    什么。grep_screen 工具应该可以做这件事。pattern 用日期前缀
    + active_window_changed 应该能命中。
    
  ● Grep(2026-05-28.*active_window_changed)
     ⎿ 0 matches in 2 files

  根据目前的检索结果，我看到今天 (2026-05-28) 你主要在处理与
  "上周看了什么" 和 "今天用了哪些 app" 相关的查询。在更早的
  记录中，我注意到你询问过关于"你还记得我们之前看过什么"的
  问题。

  由于我的长期记忆目前是空的（`~/.cozmio/memory/` 下暂无文件），
  我只能通过屏幕记录（`~/.cozmio/world/`）来追溯你的行为。目前
  屏幕记录显示我们刚刚讨论了时间范围过滤和活动窗口查询。
```

数一下屏幕字符：

- `∴` `●` `⎿` 是静态 chrome
- `∴` 后的 thinking 内容用**灰色 + 斜体**显示（视觉弱化，但默认可见）
- `Grep` 是 grep_screen tool 的 `userFacingName`（registry 注册）
- `2026-05-28.*active_window_changed` 是 `args.pattern` 的字面字符
- `0 matches in 2 files` 是 grep_screen 的 `renderResultSummary` 机械计数（来自 response_json 的 `matches` 数组长度 + `files_searched` 字段）
- 中文正文是模型 ContentDelta 累积后通过 markdown 渲染

**没有 `raw` / `provider_ended` / `thinking_delta` / `[DONE]` 任何字段名**。

期望屏幕（**verbose 模式**，用户在设置里打开）：

```
你
  你还记得我们之前看过什么

Cozmio
  ∴ 我准备先 grep 一下窗口切换记录...
  
  ● Grep(2026-05-28.*active_window_changed)
     ⎿ 0 matches in 2 files
     ▸ Tool response (2.1 KB)
  ▸ Provider stream (8 lines)

  根据目前的检索结果，我看到今天…
```

`▸` 是 `<details>` 折叠标记。Tool response JSON 全文 / Provider 每行 NDJSON 都在折叠节点里，用户点开才看到。Thinking 在 verbose 模式下与 quiet 模式显示相同（默认展开，视觉弱化）。

期望屏幕（**debug 模式**，仅开发者）：

```
你
  你还记得我们之前看过什么

Cozmio
  ∴ 我准备先 grep 一下窗口切换记录，看看用户最近活跃的应用是
    什么。grep_screen 工具应该可以做这件事。pattern 用日期前缀
    + active_window_changed 应该能命中。
    
  ● Grep(2026-05-28.*active_window_changed)
     ⎿ 0 matches in 2 files
     ▾ Tool response
        {"output":"(grep pattern=\"2026-05-28.*active_window_changed\"
                   mode=\"files_with_matches\" root=\"\\\\\\\\?\\\\C:\\\\Users\\\\…\")"
        }
  ▾ Provider stream (8 lines)
        {"id":"03ANxe6QAzrs694PIvxgwQI","object":"chat.completion.chunk",
         "created":1779904720,"model":"gemini-3-flash-preview",
         "choices":[{"index":0,"delta":{"role":"assistant","content":"根"}}],
         "reasoning_content":null,"tool_calls":null,"finish_reason":null,
         "native_finish_reason":null,"usage":{"prompt_tokens":0}}
        … 7 more
  ▾ Provider end
        finish_reason: stop
        prompt_tokens: 1566
        completion_tokens: 181
        total_tokens: 1747

  根据目前的检索结果…
```

debug 模式下连 ProviderEnded 也展示（折叠起来）——但仍然不是裸 enum tag，是机械键值对。Thinking 在所有模式下都默认展开显示。

### 4.2 RawChunk → UI 渲染表

按 RawChunk variant 列每种 chunk 在三种模式下的行为：

| RawChunk variant | quiet（默认） | verbose | debug |
|---|---|---|---|
| `ContentDelta` | 累积到 turn-scoped 字符串 → markdown 渲染，**无 label** | 同 quiet | 同 quiet |
| `ThinkingDelta` | 累积到 turn-scoped 字符串 → 灰色斜体 markdown 渲染，`∴` 符号标识，**默认展开可见** | 同 quiet | 同 quiet |
| `ToolCallStarted` | tool registry → `● {userFacingName}({renderInput})` 一行 | 同 quiet | 同 quiet |
| `ToolCallReturned` | tool registry → `⎿ {renderResultSummary}` 一行 | quiet + 折叠 `Tool response` 显示 response_json | 同 verbose（默认 open） |
| `ProviderRawLine` | **完全不渲染** | 折叠 `Provider stream (N lines)` | `<details open>` 显示每行 |
| `ProviderEnded` | **完全不渲染** | 折叠 `Provider end` | `<details open>` 显示机械键值对 |
| `Error` | 按 ErrorKind 路由专用组件（§4.5） | 同 quiet + 多展示 raw 折叠 | 同 verbose（默认 open） |
| `Retry` | 一行静态 chrome `↻ retrying… (attempt N/M, wait Ks)` | 同 quiet | 同 quiet |

**核心不变量**：

- ContentDelta 的多个 delta 必须**合并到同一个 markdown 块**——不是每个 delta 一个独立段落。
- ThinkingDelta 同理合并，渲染为灰色斜体 markdown，`∴` 符号在 thinking 区域开始处标识。
- 一个 turn 内多次 ToolCallStarted / ToolCallReturned 各自独立成行，按到达顺序排列。
- ProviderRawLine / ProviderEnded 在 quiet 模式不消耗任何屏幕行（也不留空行）。
- 错误**永远**不和 content 混在同一段——错误是独立 turn-trailing 元素。

### 4.3 Tool Registry 形状（前端）

每个 tool 在前端注册自己的渲染契约：

```js
// src/components/chat/tool_registry.js
export const TOOL_RENDERERS = {
  grep_screen: {
    userFacingName: 'Grep',
    renderInput(args) {
      // 机械提取关键字段；其余字段通过 verbose 折叠显示
      return args.pattern || '(empty pattern)'
    },
    renderResultSummary(responseJson) {
      // 机械计数；解析失败 fallback 到字节数
      try {
        const r = JSON.parse(responseJson)
        const lines = (r.output || '').split('\n').filter(Boolean)
        return `${lines.length} matches`
      } catch {
        return `${responseJson.length} bytes`
      }
    },
  },

  get_screenshot: {
    userFacingName: 'Screenshot',
    renderInput(args) {
      return `frame_id=${args.frame_id || '?'}`
    },
    renderResultSummary(responseJson, rawChunk) {
      // get_screenshot 后续会被注入为 ChatMessage.images，response_json 通常较小
      try {
        const r = JSON.parse(responseJson)
        return r.ok === false ? '(failed)' : `(${r.bytes || '?'} bytes)`
      } catch {
        return '(image)'
      }
    },
  },

  read_segment: {
    userFacingName: 'Read',
    renderInput(args) {
      return `${args.segment_id || '?'}:${args.start_line || 0}-${args.end_line || 0}`
    },
    renderResultSummary(responseJson) {
      try {
        const r = JSON.parse(responseJson)
        const lineCount = (r.content || '').split('\n').length
        return `${lineCount} lines`
      } catch {
        return `${responseJson.length} bytes`
      }
    },
  },

  grep_memory: {
    userFacingName: 'GrepMemory',
    renderInput(args) {
      return args.pattern || '(empty pattern)'
    },
    renderResultSummary(responseJson) {
      try {
        const r = JSON.parse(responseJson)
        const hits = (r.matches || []).length
        return `${hits} hits`
      } catch {
        return `${responseJson.length} bytes`
      }
    },
  },
}

// fallback：tool name 不在 registry
export function fallbackRenderer(name) {
  return {
    userFacingName: name,
    renderInput(args) {
      return JSON.stringify(args).slice(0, 80)
    },
    renderResultSummary(responseJson) {
      return `${responseJson.length} bytes`
    },
  }
}
```

**registry 字符串约束**：

- `userFacingName`：单 word，首字母大写，与 tool name 语义一致（不许"找文件" / "搜索器"这种意译）
- `renderInput`：从 args 字段**机械提取**——字面字符串、数字、ID、文件路径、时间戳。**禁止**返回包含动词的句子（"准备搜索 X" / "正在读取 Y"）。
- `renderResultSummary`：从 response_json 字段**机械提取或机械计数**——数字 + 静态名词（"12 matches" / "0 hits" / "3 lines" / "1.2 KB"）。**禁止**返回带性质判断的短语（"找到了一些有用的内容" / "结果不错" / "失败了"）。

不在 registry 的 tool 走 fallback，UI 出现 `Unknown(args_first_80_chars)`，开发者会立刻发现并补 registry——这是 design 的**有意失败模式**，不是 bug。

### 4.4 Thinking 视觉弱化与设置项

**默认行为（quiet / verbose / debug 模式共通）**：

Thinking 内容**默认展开可见**，但通过视觉样式弱化：

```html
<div class="msg-assistant">
  <div class="thinking">
    <span class="chrome">∴</span>
    <div class="thinking-body markdown dim italic">
      <!-- ThinkingDelta 累积后 markdown 渲染 -->
    </div>
  </div>
  <div class="content markdown">
    <!-- ContentDelta 累积后 markdown 渲染 -->
  </div>
  <!-- tool calls / errors / retries 按到达顺序 -->
</div>
```

CSS 样式：
- `.thinking-body` 使用灰色（`color: #888` 或 `opacity: 0.6`）
- `.thinking-body` 使用斜体（`font-style: italic`）
- `∴` 符号标识 thinking 区域开始
- thinking 与 content 之间有适当间距（`margin-bottom: 0.5em`）

**设置项**：用户可在 Settings 面板选择 Thinking 显示模式：

| 模式 | 行为 | 默认 |
|---|---|---|
| **视觉弱化**（推荐） | thinking 展开可见，灰色斜体 | ✓ 是 |
| **折叠** | thinking 包在 `<details>` 内，summary 显示 `∴ Thinking`，用户需点击展开 | 否 |
| **隐藏** | thinking 完全不渲染（`display: none`） | 否 |
| **正常显示** | thinking 展开可见，与 content 相同样式（无灰色/斜体） | 否 |

设置项路径：Settings → "聊天显示" → "Thinking 显示模式"

切换后所有 turn 实时重渲染（不需要刷新页面）。

**设计理由**：

- Thinking 是模型推理过程，属于"程序化的内容"，但 Cozmio 选择**透明化而非隐藏**
- 视觉弱化（灰色斜体）让 thinking 不喧宾夺主，用户一眼能区分"模型在想"和"模型在答"
- 设置项让不同偏好的用户都能找到适合自己的模式
- 默认"视觉弱化"是信息透明与视觉清晰的平衡点

**禁止**：

- thinking 在任何模式下显示 truncate 前 N 字符 + "..." 的半截形态（要么全显示，要么折叠，要么隐藏）
- thinking 在 quiet 模式下以任何方式与 content 混在同一段落（必须视觉区分）
- 用 in-chat 命令（如 `/hide-thinking`）切换模式（设置项是唯一入口）

### 4.5 Error 路由（按 ErrorKind）

每个 ErrorKind 在前端 registry 注册自己的 chrome label + 渲染策略：

```js
export const ERROR_RENDERERS = {
  http_status: {
    chrome: '⚠ Upstream error',
    render(rawChunk, mode) {
      // raw = "<status_code>\n<body>"
      const [statusLine, ...bodyLines] = rawChunk.raw.split('\n')
      return {
        chrome: `⚠ Upstream error ${statusLine}`,
        body: bodyLines.join('\n'),     // 折叠
      }
    },
  },

  http_transport: {
    chrome: '⚠ Network error',
    render(rawChunk) {
      return { chrome: '⚠ Network error', body: rawChunk.raw }
    },
  },

  stream_heartbeat: {
    chrome: '⚠ Model unresponsive',
    render(rawChunk) {
      const secs = rawChunk.raw.trim()
      return { chrome: `⚠ Model unresponsive (${secs}s)`, body: '' }
    },
  },

  stream_read_failed: {
    chrome: '⚠ Stream read failed',
    render: r => ({ chrome: '⚠ Stream read failed', body: r.raw }),
  },

  parse_failed: {
    chrome: '⚠ Parse failed',
    render: r => ({ chrome: '⚠ Parse failed', body: r.raw }),
  },

  tool_not_in_whitelist: {
    chrome: '⚠ Tool not allowed',
    render: r => ({ chrome: `⚠ Tool not allowed: ${r.raw}`, body: '' }),
  },

  tool_http: {
    chrome: '⚠ Tool error',
    render(r) {
      const [statusLine, ...body] = r.raw.split('\n')
      return { chrome: `⚠ Tool error ${statusLine}`, body: body.join('\n') }
    },
  },

  max_steps_exceeded: {
    chrome: '⚠ Step budget reached',
    render: r => ({ chrome: '⚠ Step budget reached', body: r.raw }),
  },

  empty_completion: {
    chrome: '(no response)',
    render: r => ({ chrome: '(no response)', body: r.raw }),
  },

  unknown: {
    chrome: '⚠ Error',
    render: r => ({ chrome: '⚠ Error', body: r.raw }),
  },
}
```

DOM：

```html
<div class="error error-{kind}">
  <span class="chrome">{rendered.chrome}</span>
  {rendered.body && (
    <details class="error-body">
      <summary>raw response</summary>  <!-- 这里 "raw response" 是 §2.2 #2 chrome -->
      <pre>{rendered.body}</pre>
    </details>
  )}
</div>
```

**关键差别 vs 旧实现**：

- 旧：`error_kind: empty_completion` `raw: "<NDJSON 最后一行>"` 平铺
- 新：`(no response)` 一行 chrome + 折叠的 raw 上游响应

`(no response)` 是静态 chrome label——属 §2.2 #2，不是替模型说话。它表达的事实"模型没产生 content"是**机械事实**，等价于 `completion_tokens=0` 这个数字标签。

### 4.6 显示模式（quiet / verbose / debug）

通过设置项切换，**不通过 in-chat 命令**：

| 模式 | 受众 | 影响范围 | 默认 |
|---|---|---|---|
| quiet | 普通用户 | ProviderRawLine / ProviderEnded 不渲染；Tool response 只显示 summary | 是 |
| verbose | power user / 写文章 / debug 别人提供的 reproducible 现象 | Tool response / Provider stream / Provider end 折叠可展开 | 否 |
| debug | 开发者 / 自查 | 所有折叠节点默认 open | 否 |

**注意**：Thinking 的显示行为**不受** quiet / verbose / debug 模式影响，由独立的"Thinking 显示模式"设置项控制（§4.4）。

切换路径：Settings 面板 → "聊天显示模式" → 三选一。切换后所有 turn 实时重渲染（不需要刷新）。

**禁止**：

- 在 chat 输入框打 `/verbose` 这种 slash command 切换模式（chat 是给模型用的，不是给前端用的）
- 在 turn 内的某个气泡上加 "show more" 按钮把单 turn 升级到 verbose（要么全局，要么不切——避免一个 chat 内多种模式视觉混乱）

### 4.7 流式期间的视觉

模型流式输出时（ContentDelta / ThinkingDelta 一段段到达），UI 必须做到：

- ContentDelta 在同一个 markdown 容器内**增量追加**（不是每段独立段落），用户看到的是文字一段段流出
- ThinkingDelta 在同一个 thinking 容器内**增量追加**，灰色斜体样式实时应用
- markdown 渲染器必须支持 partial input（最后一段可能停在 `**bold** unfini` 这种半截位置——渲染器要么 graceful 降级到 plain text，要么显示半截 markdown 标记，**不许整段空白**）
- ToolCallStarted 一到达就立刻渲染整个 `● {name}({input})` 行，不等 ToolCallReturned
- ToolCallReturned 渲染时把对应行的 `⎿ {summary}` 补上

**禁止**：

- 流式期间显示一个旋转 spinner + "thinking…" 文字盖住整个 turn（这是合成提示，不是模型在说"thinking"）
- 流式 token 计数 `(15 tokens)` 显示在屏幕上（机械事实可入 cozmio.log，但 UI 不显示）
- ThinkingDelta 流式期间显示 loading 状态或占位符（直接增量追加即可）

### 4.8 一个 turn 的"完成态"

turn 完成的判定来自后端 `RecallChatReply.steps_used / abstained`，UI 不需要自己识别。完成时：

- 如果 turn 包含 `Error` chunk → 错误组件可见，content 部分照常渲染（如果有）
- 如果 turn 没有 `Error` chunk 且 `abstained=false` → 视觉上和流式期间一致，只是流式停止
- 如果 turn `abstained=true` 且没有 Error chunk（罕见）→ 显示 `(no response)` chrome（来自后端 `RawChunk::Error { kind: EmptyCompletion }`，按 §4.5 路由）

**禁止**：

- 显示"已完成" / "弃答" / "调用成功" / "生成完毕" 任何中文短语作为 turn 末尾标签
- 显示 `steps_used: 3` 这种机械事实在 UI（同上，可入 cozmio.log）

### 4.9 §4 审计确认（模型配合需求 = 0）

本节所有视觉规则（§4.1-§4.8）经逐项检查，**0 处需要模型通过 prompt 配合**：

| 条款 | 模型需要配合？ | 理由 |
|---|---|---|
| §4.1 完整 turn 视觉 | ❌ 否 | markdown / thinking / tool_calls 都是模型已有能力 |
| §4.2 RawChunk → UI 渲染表 | ❌ 否 | 所有渲染规则都是前端单方面实施 |
| §4.3 Tool Registry | ❌ 否 | registry 从 `args_json` / `response_json` 机械提取字段，模型只需输出标准 tool_calls |
| §4.4 Thinking 视觉弱化与设置项 | ❌ 否 | 视觉弱化（灰色斜体）是 CSS 样式，设置项是前端行为，模型无感知 |
| §4.5 Error 路由 | ❌ 否 | 错误来自 HTTP / 协议层，模型不参与 |
| §4.6 显示模式切换 | ❌ 否 | 设置项纯前端，模型无感知 |
| §4.7 流式视觉 | ❌ 否 | 增量追加是前端 DOM 操作，模型只管输出 delta |
| §4.8 完成态 | ❌ 否 | 完成判定来自 `RecallChatReply.steps_used / abstained`，模型无感知 |

**结论**：本 design 所有条款都属于"UI 迎合模型"（§3.0 右列），不存在"模型迎合 UI"（§3.0 左列）的情况。实施本 design **不需要改任何 system prompt**。

---

## 5. Correctness Properties

### Property 1: 屏幕字符可指认

**Validates**: anchor §2.1 #1 + 本 design §3 约束 B

任何被渲染到 chat 面板的字符，必须属于以下之一：

1. `RawChunk::ContentDelta.raw` 经 markdown 渲染后的输出
2. `RawChunk::ThinkingDelta.raw`（折叠节点内）经 markdown 渲染后的输出
3. `RawChunk::ToolCallStarted.args_json` 字段经 tool registry `renderInput` 提取后的字面字符
4. `RawChunk::ToolCallReturned.response_json` 字段经 tool registry `renderResultSummary` 提取 / 计数后的字面字符或数字
5. `RawChunk::Error.raw` 字段（折叠节点内）原文
6. `RawChunk::Retry` 的 `attempt` / `max_retries` / `wait_secs` 字段值
7. 静态 UI chrome 字符表（白名单，§5 末尾给）
8. 用户自己输入的字符（用户气泡）

**判定方法**：取一次 chat 的 DOM 快照，逐字符回溯。遇到任何字符无法对应到上面 8 类 → 违反。

### Property 2: 后端字段名 0 暴露

**Validates**: 本 design §3 约束 B

以下字符串在 chat 面板渲染产物（DOM textContent + innerText，不含 attribute / class name）中**0 出现**：

- `raw`
- `kind`
- `thinking_delta`
- `content_delta`
- `tool_call_started`
- `tool_call_returned`
- `provider_raw_line`
- `provider_ended`
- `error_kind`
- `[DONE]`

CSS class name 可以用 `chat-thinking` `chat-tool-call` 这类——属 DOM 内部约定，用户 textContent 看不到。

### Property 3: thinking 默认展开且视觉弱化

**Validates**: 本 design §4.4

DOM 里所有 `.thinking` 容器节点必须满足（默认"视觉弱化"模式）：

- thinking-body 文本默认可见（不在 `<details>` 内，或 `<details open>`）
- thinking-body 应用灰色样式（`color: #888` 或 `opacity: 0.6`）
- thinking-body 应用斜体样式（`font-style: italic`）
- `∴` 符号在 thinking 区域开始处标识

用户选择"折叠"模式时：
- thinking 包在 `<details>` 元素内
- 默认 `open` 属性 false
- summary 显示 `∴ Thinking`

用户选择"隐藏"模式时：
- thinking 容器 `display: none`

### Property 4: 模型 content 走 markdown

**Validates**: 本 design §4.2

`.content` 容器内的 textContent 必须经过 markdown 渲染器处理（即支持 `**bold**` / 链接 / 代码块 / 列表）。**禁止**直接 `.textContent = ContentDelta.raw` 拼接。

### Property 5: tool 渲染是 polymorphic

**Validates**: 本 design §4.3

每个出现在 chat 面板的 tool 名都必须在前端 `TOOL_RENDERERS` registry 注册。registry miss → 走 fallback `Unknown(args_first_80_chars)`，且控制台 warn。

新增 backend tool 但未注册前端 registry → CI 检查（plan 阶段定义 ps1 脚本）报错。

### Property 6: ProviderEnded / ProviderRawLine 在 quiet 模式不渲染

**Validates**: 本 design §4.2

quiet 模式下 DOM 不存在任何对应 `RawChunk::ProviderEnded` / `RawChunk::ProviderRawLine` 的可见节点。verbose / debug 下存在，且必须在 `<details>` 内（折叠形态）。

### 静态 UI chrome 字符白名单

```
●     U+25CF   tool/action 标识
∴     U+2234   thinking 区域标识
⎿     U+23BF   tool result 缩进
▸ ▾   U+25B8 / U+25BE   折叠展开标识
↻     U+21BB   retry 标识
⚠     U+26A0   error 标识
```

文字 chrome：

```
"Tool response"      — tool 结果折叠 summary
"Provider stream"    — verbose 模式 provider 折叠 summary
"Provider end"       — verbose 模式 provider end 折叠 summary
"raw response"       — error raw body 折叠 summary
"matches" "hits" "lines" "bytes" "files" — tool 结果机械计数单位
"(empty pattern)" "(empty)" "(failed)" "(image)" "(no response)" — 机械空值占位
"⚠ Upstream error"
"⚠ Network error"
"⚠ Model unresponsive"
"⚠ Stream read failed"
"⚠ Parse failed"
"⚠ Tool not allowed"
"⚠ Tool error"
"⚠ Step budget reached"
"⚠ Error"
```

**注意**：移除了 `"Thinking"` / `"Ctrl+O 展开"` 文案，因为 Thinking 默认展开不需要这些提示文字。`∴` 符号本身就是 thinking 标识。

新增 chrome 字符 / 文案需要在 plan 阶段加入白名单文件并由用户单独 approve（仿 anchor §7 现行流程）。

---

## 6. 范围 / 范围外

### In scope

- 前端 Chat.js（或后续重写为 React 组件）的渲染策略
- 引入 `tool_registry.js` + `error_registry.js` + chrome 字符白名单
- thinking 默认折叠
- error 按 ErrorKind 路由专用 chrome
- 显示模式 quiet / verbose / debug 设置项
- 流式期间的 markdown 增量渲染契约
- ContentDelta / ThinkingDelta 的 turn-scoped 合并

### Out of scope（明确不做）

- **后端 RawChunk / ChatProviderError / ReactorResult 数据契约**——`2026-05-27-no-code-synthesized-language-fix-design.md` 已定型，本 design 不动
- **system prompt / 模型选择 / 工具白名单**——与渲染层正交
- **多 turn 历史压缩 / context_editing**
- **mobile 适配 / 大字号 / 高对比度模式**——可放后续无障碍 spec
- **i18n**——chrome 字符当前是中英混合（"Thinking" / "Ctrl+O 展开"），i18n 单独 spec
- **anchor §2.1 #9 / §2.2 #4 的最终措辞**——本 design 提出建议（§3.1），由 anchor 修订单独走（用户接受本 design 同时即可决定是否同步改 anchor）
- **图像 / 截图 attachment 渲染**——`get_screenshot` 工具结果当前注入为 ChatMessage.images，UI 已有处理路径，本 design 不重写
- **tool registry 的扩展机制**（plugin / dynamic 注册）——一期写死 4 个 tool 即可
- **键盘快捷键体系**（Ctrl+O 之外其他快捷键）

### 显式不做的事（避免误解）

- 不引入 React 重写整个 Chat.js（除非 plan 阶段独立讨论）——本 design 的契约纯 DOM，可用现有 vanilla JS 实施
- 不限制后端 RawChunk 的语义——本 design 改的是"前端怎么消费它"
- 不要求所有 tool 立刻支持流式 progress 渲染——一期 ToolCallStarted 一行 + ToolCallReturned 一行即可

---

## 7. 与 anchor / 已有 design 的关系

### 7.1 与 `2026-05-27-no-code-synthesized-language-anchor.md`

- 本 design 完全继承 anchor 的禁律（§2.1 #1-#8）
- 本 design 揭示 anchor 的覆盖盲区（暴露字段名）；建议 anchor 补 §2.1 #9 + §2.2 #4
- anchor §10 一句话标准 "代码替模型说话 = bug" → 本 design 加一条 "代码暴露字段名给用户 = bug"

### 7.2 与 `2026-05-27-no-code-synthesized-language-fix-design.md`

- 旧 design §6 写过 chrome 字符表（`※/●/⎿`）和 "ProviderEnded 不渲染" —— 与本 design §4.2 一致
- 旧 design §6 没写 tool registry / thinking 默认折叠 / error 按 kind 路由 —— 本 design 显式写
- 旧 design §6 用的是 `※`（U+203B），本 design 用 `∴`（U+2234）——后者与 Claude Code 一致，更适合 thinking 语义。**本 design 取代旧 design 的 chrome 字符选择**
- 旧 plan `2026-05-27-no-code-synthesized-language-fix-plan.md` 的 RP-9（Chat.js v3 视觉）显然没真正落地。后续 plan（基于本 design）应该**重写**前端那一段，而不是 patch RP-9——因为现状是 RP-9 退化成了 dump 实现

### 7.3 与 Claude Code（外部参照）

本 design §2 引用的是 Claude Code v0.x 的桌面端 React/Ink 渲染层（不是 web）。两边 stack 不同（Cozmio 是 Tauri webview），但**视觉规范和 polymorphic Tool 接口可以原样借**。具体借点见 §2 / §4。

---

## 8. 状态机

| 状态 | 触发 |
|---|---|
| **Draft**（当前） | 主 agent 起草，等用户首读 |
| Active | 用户接受全文 → 进入 plan 阶段（`2026-05-28-claudecode-style-rendering-plan.md`） |
| Amended | 用户修订过的版本，旧版 archive |
| Superseded | 由更高级别 spec 替代 |

**用户接受方式**：在 chat 里说 "design ok" 或 "我接受 claude code 风格 design" 即生效。生效后：

1. 主 agent 起 plan（按本 design §4 / §5 拆 RP）
2. 同时（如用户同意）发起 anchor 修订单独 PR，往 `2026-05-27-no-code-synthesized-language-anchor.md` 加 §2.1 #9 + §2.2 #4

---

## 9. 一句话标准

> 改完之后用户问"你还记得我们之前看过什么"。屏幕上看到的是：一段灰色斜体的 thinking（`∴` 符号标识，默认展开可见）、一行 `● Grep(2026-05-28.*active_window_changed) ⎿ 0 matches in 2 files`、然后是一段 markdown 渲染的中文回答。**屏幕上 0 个字符是后端字段名**——`raw` `kind` `provider_ended` `thinking_delta` `content_delta` `tool_call_started` `[DONE]` 全部消失。用户可通过设置项选择折叠或隐藏 thinking；要看 NDJSON raw line 需要切到 verbose；要看 token 计数需要切到 debug。
