# Claude Code 风格消息渲染实施计划

Date: 2026-05-28
Spec: `docs/superpowers/specs/2026-05-28-claudecode-style-message-rendering-design.md`
Tier: 2（多文件 UI 改造 + 新 registry + 设置项 + 显示模式系统）

---

## Flywheel Bootstrap

- `claude-progress.txt`: 存在，当前焦点 Phase 1 bugs + diagnostics
- `feature_list.json`: 存在，113+ features
- `verification/last_result.json`: 存在

---

## Acceptance Evidence（来自 spec §9 一句话标准）

### 主路径 → 验收证据

- **画面**：用户问"你还记得我们之前看过什么"，屏幕上看到：灰色斜体 thinking（`∴` 标识，默认展开）、一行 `● Grep(2026-05-28.*active_window_changed) ⎿ 0 matches in 2 files`、一段 markdown 渲染的中文回答。**屏幕上 0 个后端字段名**。
- **证据**：
  - 命令：`node --check cozmio/src-tauri/src/components/Chat.js`
  - 命令：`node --check cozmio/src-tauri/src/components/tool_registry.js`
  - 命令：`node --check cozmio/src-tauri/src/components/error_registry.js`
  - 命令：`cargo check -p cozmio --bin cozmio`
  - 静态扫描：`verification/scan_chat_no_field_names.ps1` — 检查 Chat.js 渲染产物中不含 `raw` / `kind` / `thinking_delta` / `content_delta` / `tool_call_started` / `tool_call_returned` / `provider_raw_line` / `provider_ended` / `error_kind` / `[DONE]` 字符串作为 UI label
  - M1：master 有此次改动的 commit
  - M2：Chat.js 被 App.js 或 index.html 引用（已存在）
  - M3：用户重启 cozmio.exe，chat 面板可见新渲染

### Property 1 屏幕字符可指认 → 验收证据

- **证据**：`verification/scan_chat_no_field_names.ps1` exit 0 — 扫描 Chat.js 源码中 renderChunk / appendDelta 函数，确认不包含 `chunk.kind` 当 label 的路径（除了 match dispatch 本身）

### Property 2 后端字段名 0 暴露 → 验收证据

- **证据**：同上扫描脚本。逐项检查：`provider_ended` / `error_kind` / `raw` / `thinking_delta` / `content_delta` / `tool_call_started` / `tool_call_returned` / `provider_raw_line` / `[DONE]` 不出现在任何 `.textContent` 赋值或 `createElement` 后的文本节点中

### Property 3 thinking 默认展开且视觉弱化 → 验收证据

- **证据**：CSS 检查 — `.rc-thinking-body` 存在 `color: #888` 或 `opacity: 0.6` + `font-style: italic`；`∴` 出现在 thinking prefix 中；无 `<details>` 包裹（默认模式）

### Property 4 模型 content 走 markdown → 验收证据

- **证据**：Chat.js 中 content 渲染路径调用 markdown 渲染函数（非纯 `textContent` 赋值）

### Property 5 tool 渲染是 polymorphic → 验收证据

- **证据**：`tool_registry.js` 存在且导出 `TOOL_RENDERERS`，包含 `read` / `grep` / `glob` 三个注册项 + `fallbackRenderer`

### Property 6 ProviderEnded / ProviderRawLine 在 quiet 模式不渲染 → 验收证据

- **证据**：Chat.js `renderChunk` 中 `provider_raw_line` / `provider_ended` 分支有 `if (displayMode === 'quiet') return;` 守卫

---

## Current Truth（从仓库读出）

### 前端文件

| 文件 | 行数 | 当前状态 |
|---|---|---|
| `cozmio/src-tauri/src/components/Chat.js` | 444 行 | v3 raw-passthrough，renderChunk 按 chunk.kind dispatch，无 tool/error registry，无显示模式 |
| `cozmio/src-tauri/src/components/styles.css` | 2580 行 | rc-* 前缀样式已存在（2397-2579），thinking 用 `※` 前缀 |
| `cozmio/src-tauri/src/components/Settings.js` | ~600 行 | 无 thinking_display_mode / chat_display_mode 设置项 |
| `cozmio/src-tauri/src/components/App.js` | 存在 | 引用 Chat.js |

### 后端数据契约（不变）

| 文件 | 关键类型 |
|---|---|
| `recall_agent/raw_chunk.rs` | `RawChunk` 8 variants（serde tag="kind", rename_all="snake_case）, `ErrorKind` 10 variants |
| `recall_agent/reactor.rs` | `RecallStreamSink` emit `raw_chunks` events |
| `recall_agent/commands.rs` | `RecallChatReply { chunks, abstained, no_evidence_warning, steps_used }` |
| `recall_agent/provider.rs` | `ChatResponse`, `ChatResponseStatus`, `ToolCallRequest` |

### 当前工具（ALLOWED_TOOLS）

| 内部名 | 参数 | 当前 UI 显示 |
|---|---|---|
| `read` | `path`, `offset`, `limit` | `● read({"path":"~/.cozmio/world/current.md"})` |
| `grep` | `pattern`, `path` | `● grep({"pattern":"2026-05-28.*active_window_changed"})` |
| `glob` | `pattern` | `● glob({"pattern":"~/.cozmio/world/days/*.md"})` |

### 当前 Chat.js renderChunk 已有问题（逐行审计）

| chunk.kind | 当前渲染（Chat.js:行号） | 问题 |
|---|---|---|
| `thinking_delta` | `※ Thinking...` 前缀 (380-403) | 符号应为 `∴`；无设置项控制折叠/隐藏 |
| `content_delta` | `textContent += delta` (380-403) | 无 markdown 渲染 |
| `tool_call_started` | `● name(args_json)` 原样显示 (306-318) | 无 tool registry 投影 |
| `tool_call_returned` | `⎿ name` + `<pre>response_json</pre>` (319-329) | 无 renderResultSummary；显示原始 JSON |
| `provider_raw_line` | `▸ raw` + `<pre>chunk.raw</pre>` (330-338) | quiet 模式应完全不渲染 |
| `provider_ended` | `▸ provider_ended` + finish_reason/prompt_tokens/completion_tokens (339-352) | quiet 模式应完全不渲染；显示了字段名 |
| `error` | `● error_kind` + `<pre>chunk.raw</pre>` (353-363) | `error_kind` 是后端字段名 |
| `retry` | `⟳ retry N/M` (364-376) | 基本正确，glyph 可改为 `↻` |

---

## RP 列表

### RP-1：Tool Registry + Error Registry（新建两个 JS 模块）

**Current Truth**
- 文件不存在：`cozmio/src-tauri/src/components/tool_registry.js` — 需新建
- 文件不存在：`cozmio/src-tauri/src/components/error_registry.js` — 需新建
- 当前工具只有 3 个：`read` / `grep` / `glob`（tool_client.rs:10-17）
- 当前 ErrorKind 有 10 个：http_status / http_transport / stream_heartbeat / stream_read_failed / parse_failed / tool_not_in_whitelist / tool_http / max_steps_exceeded / empty_completion / unknown（raw_chunk.rs:137-169）

**Implementation Shape**

```js
// cozmio/src-tauri/src/components/tool_registry.js
export const TOOL_RENDERERS = {
  read: {
    userFacingName: 'Read',
    renderInput(args) {
      const p = args.path || '?'
      const short = p.replace(/^.*[\\/]/, '')  // 机械提取文件名
      return args.offset ? `${short}:${args.offset}-${(args.offset||0)+(args.limit||2000)}` : short
    },
    renderResultSummary(responseJson) {
      try {
        const r = typeof responseJson === 'string' ? JSON.parse(responseJson) : responseJson
        const lines = (r.content || '').split('\n').length
        return `${lines} lines`
      } catch { return `${String(responseJson).length} bytes` }
    },
  },
  grep: {
    userFacingName: 'Grep',
    renderInput(args) { return args.pattern || '(empty pattern)' },
    renderResultSummary(responseJson) {
      try {
        const r = typeof responseJson === 'string' ? JSON.parse(responseJson) : responseJson
        const lines = (r.output || '').split('\n').filter(Boolean)
        return `${lines.length} matches`
      } catch { return `${String(responseJson).length} bytes` }
    },
  },
  glob: {
    userFacingName: 'Glob',
    renderInput(args) { return args.pattern || '(empty pattern)' },
    renderResultSummary(responseJson) {
      try {
        const r = typeof responseJson === 'string' ? JSON.parse(responseJson) : responseJson
        const files = Array.isArray(r.files) ? r.files : []
        return `${files.length} files`
      } catch { return `${String(responseJson).length} bytes` }
    },
  },
}

export function getToolRenderer(name) {
  return TOOL_RENDERERS[name] || {
    userFacingName: name,
    renderInput(args) { return JSON.stringify(args).slice(0, 80) },
    renderResultSummary(responseJson) { return `${String(responseJson).length} bytes` },
  }
}
```

```js
// cozmio/src-tauri/src/components/error_registry.js
export const ERROR_RENDERERS = {
  http_status:          { chrome: '⚠ Upstream error' },
  http_transport:       { chrome: '⚠ Network error' },
  stream_heartbeat:     { chrome: '⚠ Model unresponsive' },
  stream_read_failed:   { chrome: '⚠ Stream read failed' },
  parse_failed:         { chrome: '⚠ Parse failed' },
  tool_not_in_whitelist:{ chrome: '⚠ Tool not allowed' },
  tool_http:            { chrome: '⚠ Tool error' },
  max_steps_exceeded:   { chrome: '⚠ Step budget reached' },
  empty_completion:     { chrome: '(no response)' },
  unknown:              { chrome: '⚠ Error' },
}

export function getErrorRenderer(kind) {
  return ERROR_RENDERERS[kind] || ERROR_RENDERERS.unknown
}
```

**Key Path Tracing**
```
Chat.js renderChunk → import { getToolRenderer } from tool_registry.js
                    → import { getErrorRenderer } from error_registry.js
                    → tool_call_started: getToolRenderer(name).userFacingName + renderInput(args)
                    → tool_call_returned: getToolRenderer(name).renderResultSummary(responseJson)
                    → error: getErrorRenderer(kind).chrome
```

**Risk → Detection**
| 风险 | 怎么发现 |
|---|---|
| tool_registry 导出名与 Chat.js import 不匹配 | node --check 报错 |
| 新增后端工具未注册前端 registry | fallbackRenderer 显示 `Unknown(args)`，开发者可见 |
| renderResultSummary JSON parse 失败 | fallback 到 `${len} bytes` |

**口子词扫描**：无

**Acceptance Evidence**
- [ ] `node --check cozmio/src-tauri/src/components/tool_registry.js` exit 0
- [ ] `node --check cozmio/src-tauri/src/components/error_registry.js` exit 0
- [ ] 文件存在且导出 `TOOL_RENDERERS` / `getToolRenderer` / `ERROR_RENDERERS` / `getErrorRenderer`

---

### RP-2：Chat.js 渲染重构（renderChunk 用 registry + 显示模式 + 去字段名）

**Current Truth**
- `Chat.js:290-378` renderChunk 函数 — 当前按 chunk.kind switch，每种 variant 有独立渲染
- `Chat.js:306-318` tool_call_started — 显示原始 `name(args_json)`
- `Chat.js:319-329` tool_call_returned — 显示原始 `response_json` 在 `<pre>` 中
- `Chat.js:330-338` provider_raw_line — 总是折叠显示
- `Chat.js:339-352` provider_ended — 总是折叠显示，暴露 `finish_reason` / `prompt_tokens` / `completion_tokens`
- `Chat.js:353-363` error — 暴露 `error_kind` 字符串
- `Chat.js:380-403` appendDelta — thinking 用 `※` 前缀，content 用纯 textContent

**Implementation Shape**

核心改动在 renderChunk 函数（Chat.js:290-378）和 appendDelta 函数（Chat.js:380-403）：

```js
// 顶部新增 import
import { getToolRenderer } from './tool_registry.js'
import { getErrorRenderer } from './error_registry.js'

// 新增：显示模式状态（从 localStorage 或 Settings 读取）
let displayMode = localStorage.getItem('cozmio_chat_display_mode') || 'quiet'
// quiet: ProviderRawLine/ProviderEnded 不渲染；Tool response 只显示 summary
// verbose: 折叠显示 Tool response / Provider stream / Provider end
// debug: 所有折叠节点默认 open

let thinkingMode = localStorage.getItem('cozmio_thinking_display_mode') || 'dim'
// dim: 灰色斜体，默认展开（推荐）
// fold: <details> 折叠
// hide: display:none
// normal: 与 content 相同样式
```

renderChunk 改动要点：

1. **tool_call_started**（原 306-318）：
   ```js
   const tool = getToolRenderer(chunk.name)
   // 替换原始 name(args_json) 为：
   // ● Grep(2026-05-28.*active_window_changed)
   el.innerHTML = `<span class="rc-glyph">●</span> <span class="rc-tool-name">${esc(tool.userFacingName)}</span><span class="rc-paren">(</span><span class="rc-args">${esc(tool.renderInput(JSON.parse(chunk.args_json || '{}')))}</span><span class="rc-paren">)</span>`
   ```

2. **tool_call_returned**（原 319-329）：
   ```js
   const tool = getToolRenderer(chunk.name)
   const summary = tool.renderResultSummary(chunk.response_json)
   // 安静模式：只显示 ⎿ summary
   // verbose/debug：折叠显示 response_json
   if (displayMode === 'quiet') {
     el.innerHTML = `<span class="rc-glyph-indent">⎿</span> <span class="rc-tool-summary">${esc(summary)}</span>`
   } else {
     // <details> with summary and pre body
   }
   ```

3. **provider_raw_line**（原 330-338）：
   ```js
   if (displayMode === 'quiet') return  // 完全不渲染
   // verbose: 折叠
   // debug: <details open>
   ```

4. **provider_ended**（原 339-352）：
   ```js
   if (displayMode === 'quiet') return  // 完全不渲染
   // verbose/debug: 折叠，显示 finish_reason + token counts 作为机械键值对
   ```

5. **error**（原 353-363）：
   ```js
   const errRenderer = getErrorRenderer(chunk.error_kind || chunk.kind)
   // 替换 error_kind 字符串为 chrome label
   summary.innerHTML = `<span class="rc-glyph-error">⚠</span> <span class="rc-error-chrome">${esc(errRenderer.chrome)}</span>`
   ```

6. **retry**（原 364-376）：
   ```js
   // glyph 从 ⟳ 改为 ↻（与 design chrome 白名单一致）
   ```

**Key Path Tracing**
```
Tauri event "raw_chunks" → handleProgress → renderChunk(stream, chunk, turn)
  → chunk.kind === 'tool_call_started'
    → getToolRenderer(chunk.name) → { userFacingName, renderInput }
    → createElement div.rc-tool-call with ● Name(input)
  → chunk.kind === 'tool_call_returned'
    → getToolRenderer(chunk.name) → { renderResultSummary }
    → quiet: ⎿ summary only
    → verbose/debug: <details> with summary + pre response_json
  → chunk.kind === 'provider_raw_line'
    → quiet: return (skip)
    → verbose: <details folded>
    → debug: <details open>
  → chunk.kind === 'error'
    → getErrorRenderer(chunk.error_kind) → { chrome }
    → ⚠ chrome label + <details> raw body
```

**Risk → Detection**
| 风险 | 怎么发现 |
|---|---|
| JSON.parse(args_json) 失败（模型输出非法 JSON） | try/catch fallback 到 args_json.slice(0,80) |
| displayMode 读取时机早于 Settings 初始化 | localStorage fallback 到 'quiet' |
| 流式期间 tool_call_started 先到、renderInput 用到的 args 字段缺失 | renderInput 内 fallback 到 '(empty)' |

**口子词扫描**：无

**Acceptance Evidence**
- [ ] `node --check cozmio/src-tauri/src/components/Chat.js` exit 0
- [ ] Chat.js 中 `chunk.kind` 仅用于 match dispatch，不出现在任何 `textContent` / `innerHTML` 赋值中作为用户可见文本
- [ ] `provider_raw_line` / `provider_ended` 在 quiet 模式下有 early return
- [ ] `error_kind` 字符串不出现在 UI label 中（替换为 getErrorRenderer().chrome）
- [ ] tool_call_started 使用 getToolRenderer().userFacingName 而非原始 chunk.name

---

### RP-3：Thinking 视觉弱化 + `∴` 符号 + Content Markdown 渲染

**Current Truth**
- `Chat.js:380-403` appendDelta 函数 — thinking 用 `※ Thinking...` 前缀，content 用纯 `textContent +=`
- `styles.css:2416-2428` `.rc-thinking` 样式 — 已有灰色斜体
- 无 markdown 渲染器引入

**Implementation Shape**

1. **thinking 前缀 `※` → `∴`**（Chat.js appendDelta）：
   ```js
   // 原：※ Thinking...
   // 新：∴
   prefixSpan.className = 'rc-thinking-prefix'
   prefixSpan.textContent = '∴'
   ```

2. **thinking 显示模式**（基于 thinkingMode 变量）：
   ```js
   function applyThinkingMode(container, bodySpan, prefixSpan) {
     switch (thinkingMode) {
       case 'dim':  // 默认：灰色斜体，展开可见
         container.classList.add('rc-thinking-dim')
         break
       case 'fold': // 折叠
         const details = document.createElement('details')
         const summary = document.createElement('summary')
         summary.textContent = '∴ Thinking'
         summary.className = 'rc-thinking-summary'
         details.appendChild(summary)
         details.appendChild(bodySpan)
         container.replaceChildren(prefixSpan, details)
         break
       case 'hide': // 隐藏
         container.style.display = 'none'
         break
       case 'normal': // 与 content 同样式
         container.classList.add('rc-thinking-normal')
         break
     }
   }
   ```

3. **Content markdown 渲染**（轻量级，不引入外部库）：
   ```js
   function renderMarkdown(text) {
     // 转义 HTML
     let html = escapeHtml(text)
     // 代码块 ```...```
     html = html.replace(/```(\w*)\n([\s\S]*?)```/g, '<pre><code>$2</code></pre>')
     // 行内代码 `...`
     html = html.replace(/`([^`]+)`/g, '<code>$1</code>')
     // 粗体 **...**
     html = html.replace(/\*\*(.+?)\*\*/g, '<strong>$1</strong>')
     // 斜体 *...*
     html = html.replace(/(?<!\*)\*(?!\*)(.+?)(?<!\*)\*(?!\*)/g, '<em>$1</em>')
     // 链接 [text](url)
     html = html.replace(/\[([^\]]+)\]\(([^)]+)\)/g, '<a href="$2">$1</a>')
     // 列表项 - xxx 或 * xxx
     html = html.replace(/^[-*] (.+)$/gm, '<li>$1</li>')
     html = html.replace(/(<li>.*<\/li>\n?)+/g, '<ul>$&</ul>')
     // 段落（双换行）
     html = html.replace(/\n\n/g, '</p><p>')
     // 单换行
     html = html.replace(/\n/g, '<br>')
     return `<p>${html}</p>`
   }
   ```

   content 渲染改为：
   ```js
   // 原：contentBody.textContent += delta
   // 新：累积 raw text，最终用 markdown 渲染
   // 流式期间：textContent 显示纯文本（性能），on provider_ended 或 finalize 时切换为 markdown
   contentBody.textContent += delta
   // 在 finalizeAssistantTurn 中：
   const rawText = contentBody.textContent
   contentBody.innerHTML = renderMarkdown(rawText)
   ```

**Key Path Tracing**
```
ThinkingDelta → appendDelta(stream, thinkingByStep, 'thinking', chunk.raw)
  → 创建 div.rc-thinking + span.rc-thinking-prefix('∴') + span.rc-thinking-body
  → applyThinkingMode(container, bodySpan, prefixSpan)
    → dim: 加 .rc-thinking-dim class
    → fold: 包进 <details>
    → hide: display:none
    → normal: 加 .rc-thinking-normal class

ContentDelta → appendDelta(stream, contentByStep, 'content', chunk.raw)
  → 创建 div.rc-content + span.rc-content-body
  → textContent += delta（流式阶段）

finalizeAssistantTurn(turn, 'success')
  → 遍历 turn 内所有 .rc-content-body
  → 取 textContent → renderMarkdown() → 设置 innerHTML
```

**Risk → Detection**
| 风险 | 怎么发现 |
|---|---|
| renderMarkdown 在流式半截 markdown 时整段空白 | 手动测试：发送后观察中间态 |
| thinkingMode 未从 Settings 同步 | 切换设置后 thinking 不变 |
| markdown 渲染 XSS（escapeHtml 遗漏） | escapeHtml 在 renderMarkdown 最先调用 |

**口子词扫描**：无

**Acceptance Evidence**
- [ ] `node --check cozmio/src-tauri/src/components/Chat.js` exit 0
- [ ] Chat.js 中 `※` 不出现在任何字符串字面量中
- [ ] `∴` 出现在 thinking prefix 赋值中
- [ ] `.rc-content-body` 在 finalize 后 innerHTML 包含 `<strong>` / `<code>` / `<ul>` 等 markdown 标签
- [ ] styles.css 中 `.rc-thinking-dim` 存在且包含 `color: #888` 或等效灰色 + `font-style: italic`

---

### RP-4：CSS 更新 + Settings 设置项 + 静态扫描

**Current Truth**
- `styles.css:2416-2428` — `.rc-thinking` 样式存在但无 dim/fold/hide/normal 变体
- `styles.css:2524` — `.rc-error-kind` 显示 error_kind 字符串（需改为 `.rc-error-chrome`）
- `Settings.js` — 无 thinking_display_mode / chat_display_mode 设置项
- 无 `verification/scan_chat_no_field_names.ps1` 扫描脚本

**Implementation Shape**

1. **CSS 新增 / 修改**（styles.css）：
   ```css
   /* thinking 变体 */
   .rc-thinking-dim { color: #888; font-style: italic; }
   .rc-thinking-dim .rc-thinking-prefix { color: #aaa; font-style: italic; margin-right: 6px; }
   .rc-thinking-normal { color: inherit; font-style: normal; }
   .rc-thinking-summary { cursor: pointer; user-select: none; color: #888; font-style: italic; }

   /* tool result summary（替代 pre dump） */
   .rc-tool-summary { color: #6a6a63; font-size: 13px; }

   /* error chrome（替代 error_kind） */
   .rc-error-chrome { color: #c0392b; font-weight: 600; }

   /* markdown content */
   .rc-content-body code { background: #f0ebe3; padding: 1px 4px; border-radius: 3px; font-size: 0.9em; }
   .rc-content-body pre { background: #f5f1eb; padding: 8px; border-radius: 4px; overflow-x: auto; }
   .rc-content-body pre code { background: none; padding: 0; }
   .rc-content-body ul { margin: 4px 0; padding-left: 20px; }
   .rc-content-body a { color: #8b6914; text-decoration: underline; }
   ```

   删除 / 重命名：
   - `.rc-error-kind` (2524) → 保留但不再使用，新增 `.rc-error-chrome`

2. **Settings.js 新增设置项**：
   ```html
   <!-- 在 Settings 面板的"聊天显示"分区 -->
   <div class="settings-group">
     <label>Thinking 显示模式</label>
     <select id="thinking-display-mode">
       <option value="dim">视觉弱化（推荐）</option>
       <option value="fold">折叠</option>
       <option value="hide">隐藏</option>
       <option value="normal">正常显示</option>
     </select>
   </div>
   <div class="settings-group">
     <label>聊天显示模式</label>
     <select id="chat-display-mode">
       <option value="quiet">简洁（推荐）</option>
       <option value="verbose">详细</option>
       <option value="debug">调试</option>
     </select>
   </div>
   ```

   保存逻辑：
   ```js
   // 读取
   thinkingDisplayModeSelect.value = config.thinking_display_mode || 'dim'
   chatDisplayModeSelect.value = config.chat_display_mode || 'quiet'
   // 保存
   config.thinking_display_mode = thinkingDisplayModeSelect.value
   config.chat_display_mode = chatDisplayModeSelect.value
   // 同步到 localStorage（Chat.js 读取）
   localStorage.setItem('cozmio_thinking_display_mode', config.thinking_display_mode)
   localStorage.setItem('cozmio_chat_display_mode', config.chat_display_mode)
   ```

3. **Config.rs 新增字段**（如果需要持久化到 config.json）：
   ```rust
   #[serde(default = "default_thinking_display_mode")]
   pub thinking_display_mode: String,
   #[serde(default = "default_chat_display_mode")]
   pub chat_display_mode: String,
   ```

4. **静态扫描脚本**（verification/scan_chat_no_field_names.ps1）：
   ```powershell
   # 扫描 Chat.js 源码
   # 检查：不包含以下字符串作为 UI label（排除 match dispatch 和 import）
   $forbidden = @('provider_ended', 'error_kind', 'thinking_delta', 'content_delta',
                  'tool_call_started', 'tool_call_returned', 'provider_raw_line', '[DONE]')
   # 扫描 .textContent = 和 innerHTML = 赋值行
   # 如果这些行包含 forbidden 字符串 → FAIL
   ```

**Key Path Tracing**
```
Settings.js → save_config → config.thinking_display_mode / config.chat_display_mode
  → localStorage.setItem('cozmio_thinking_display_mode', ...)
  → localStorage.setItem('cozmio_chat_display_mode', ...)

Chat.js → localStorage.getItem('cozmio_chat_display_mode') → displayMode
        → localStorage.getItem('cozmio_thinking_display_mode') → thinkingMode
        → renderChunk 用 displayMode 决定 provider/tool 行为
        → appendDelta 用 thinkingMode 决定 thinking 折叠/隐藏/弱化
```

**Risk → Detection**
| 风险 | 怎么发现 |
|---|---|
| Settings 保存后 Chat.js 不实时生效（需刷新页面） | 手动测试：切换设置后观察已有 turn |
| Config.rs 新字段没有 serde default | cargo check 报错 |
| 扫描脚本误报（注释中的字符串） | 扫描只查 .textContent / innerHTML 赋值行 |

**口子词扫描**：无

**Acceptance Evidence**
- [ ] `node --check cozmio/src-tauri/src/components/Settings.js` exit 0
- [ ] Settings.js 包含 `thinking-display-mode` 和 `chat-display-mode` select 元素
- [ ] `pwsh -NoProfile -ExecutionPolicy Bypass -File verification/scan_chat_no_field_names.ps1` exit 0
- [ ] `cargo check -p cozmio --bin cozmio` exit 0
- [ ] styles.css 包含 `.rc-thinking-dim` / `.rc-error-chrome` / `.rc-tool-summary` / `.rc-content-body code`

---

## RP 执行顺序

```
RP-1 (tool_registry.js + error_registry.js)  ← 无依赖，可立即开始
    ↓
RP-2 (Chat.js renderChunk 重构)              ← 依赖 RP-1 的 import
    ↓
RP-3 (thinking ∴ + markdown 渲染)            ← 依赖 RP-2 的 renderChunk 结构
    ↓
RP-4 (CSS + Settings + 扫描)                 ← 依赖 RP-2/3 的 class 名
```

RP-1 和 RP-4 的 CSS 部分可部分并行（CSS 新增 class 不依赖 JS），但 RP-2/3/4 的 Settings 部分必须串行。

---

## 静态 UI chrome 字符白名单（来自 design §5）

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
"⚠ Upstream error" / "⚠ Network error" / "⚠ Model unresponsive" / "⚠ Stream read failed"
"⚠ Parse failed" / "⚠ Tool not allowed" / "⚠ Tool error" / "⚠ Step budget reached" / "⚠ Error"
```

---

## M1 / M2 / M3 接线证据

| 层 | 证据 |
|---|---|
| **M1** | `git log master --since=2026-05-28 -- cozmio/src-tauri/src/components/Chat.js cozmio/src-tauri/src/components/tool_registry.js cozmio/src-tauri/src/components/error_registry.js cozmio/src-tauri/src/components/styles.css cozmio/src-tauri/src/components/Settings.js` 非空 |
| **M2** | Chat.js 被 App.js 引用（已存在路径，不需改 main.rs） |
| **M3** | 用户重启 cozmio.exe → chat 面板输入一句话 → 屏幕上无 `raw` / `provider_ended` / `error_kind` / `※` 字样；thinking 用 `∴` + 灰色斜体；tool 显示 `Grep(pattern)` 而非 `grep({"pattern":"..."})` |

---

## 不在本 plan 范围

- **后端 RawChunk / ChatProviderError / ReactorResult 数据契约** — 不动
- **system prompt / 模型选择 / 工具白名单** — 不动
- **多 turn 历史压缩 / context_editing** — 不动
- **mobile 适配 / 大字号 / 高对比度** — 后续 spec
- **i18n** — chrome 字符中英混合，i18n 单独 spec
- **anchor §2.1 #9 / §2.2 #4 最终措辞** — 由 anchor 修订单独走
- **图像 / 截图 attachment 渲染** — 已有路径
- **tool registry 扩展机制（plugin / dynamic 注册）** — 一期写死 3 个 tool
- **键盘快捷键体系** — 后续
- **完整 markdown 渲染器**（表格、脚注等高级语法） — 一期支持粗体/斜体/代码/链接/列表即可

---

## 自我审查 A-F

**A. Spec 输入完整？**
- [x] 已读 spec（`docs/superpowers/specs/2026-05-28-claudecode-style-message-rendering-design.md`）
- [x] Success Picture §9 翻译为 Acceptance Evidence（上方）
- [x] Property 1-6 全部翻译为验收证据
- [x] Reframing 讨论（§3.0 模型是常量，UI 是变量）被尊重 — 0 处需要改 prompt

**B. Current Truth 真实？**
- [x] 每个 RP 的 Current Truth 从仓库代码读出（Chat.js 行号、tool_client.rs ALLOWED_TOOLS、raw_chunk.rs ErrorKind）
- [x] 引用的行号 / 文件名对得上当前 HEAD

**C. 数据流闭环？**
- [x] RP-1: tool_registry.js → Chat.js import → renderChunk 使用
- [x] RP-2: Tauri event → handleProgress → renderChunk → registry → DOM
- [x] RP-3: ThinkingDelta → appendDelta → applyThinkingMode → CSS; ContentDelta → appendDelta → finalize → renderMarkdown → innerHTML
- [x] RP-4: Settings → localStorage → Chat.js 读取 → 实时生效

**D. 风险都映射到了检测？**
- [x] JSON.parse 失败 → try/catch fallback
- [x] 新增工具未注册 → fallbackRenderer 显示 Unknown
- [x] markdown 半截 → 流式期间 textContent，finalize 时切 innerHTML
- [x] Settings 不实时 → localStorage + 手动测试

**E. 口子词清零？**
- [x] 全文 grep 无口子词

**F. 验证可机械执行？**
- [x] 所有 Acceptance Evidence 是命令 / 文件存在 / exit code
- [x] M1/M2/M3 三层证据齐
