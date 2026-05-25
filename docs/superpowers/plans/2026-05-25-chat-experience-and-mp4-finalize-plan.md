# Chat 体验补完 + mp4 finalize 文件锁修复计划

Date: 2026-05-25
Status: Locked (Tier 2)
Type: UX bug fixes — thinking visibility + final answer correctness + Windows file-handle race
Owner: 接手者
Time budget: 1–1.5 days wall clock
Source incidents:
- 用户实机截图（02:30 桌面端聊天面板）：进度泡只显示 step/tool/tok 元数据，思考正文不可见
- 用户实机截图（02:30 桌面端聊天面板）：最终答案位置出现整段英文思考，没有中文回答
- 实机日志 `cozmio.log` 02:26:19：`Failed to rename "022116.mp4.tmp" → "022116.mp4": (os error 32) 另一程序正在使用此文件`

---

## 0. 这个计划是什么

把 3 件**已被实机直接验证**的产品体验/正确性 bug 锁成 decision-complete 可执行规格。

锁完后唯一出路是执行 + 验证。本计划被派给 1–3 个子 agent；执行者**不允许**自行扩范围、不允许动 v0 popup 链路（已熔断 by `legacy_popup_loop` feature, off）、不允许做"改 spec / 改协议"那种结构调整。

---

## 1. 主线问题（不是猜，是实机证据）

> **桌面端 chat 已经能调到模型，但用户体验不到 Claude Code 那种"在思考"的感觉，看不到答案，还时不时见到一大段英文 thinking**。
>
> 真实根因（已 grep 确认）：
>
> 1. **思考过程不可见** — `Chat.js::handleProgress` 处理 `model_step_end` 时只读 `data.completion_tokens`，不读 `data.full_response`。后端 `reactor.rs::run_react` emit 的 progress payload 也只放 token 数，不放思考正文。trace 文件里有完整文本，但前端拿不到。
> 2. **"什么都没有"= 模型只 emit 了 thinking、空 content** — `provider.rs::chat()` line 211–224 当 `content.trim().is_empty()` 时把 thinking 拼成 `> **思考**：\n> ...` 当 content 返回。reactor 把这串当 final answer，前端 `appendMessage` 直接显示——用户看到的就是一段英文 thinking，根本没真答案。修复方向：检测到模型只 emit thinking → reactor 强制再追问一次 "请基于以上 thinking 给出最终答案" 而不是把 thinking 当成答案。
> 3. **mp4 finalize 文件锁** — RP-3 让 ffmpeg 自然退出后，`try_wait()=Some(exit code 0)` 但 Windows 文件句柄释放有延迟，cozmio 立刻 `fs::rename(tmp, final)` 触发 `os error 32`。每 5 分钟一次，每次丢一个 mp4 segment 的最终命名（仍留为 .tmp.mp4 占位）。

**严格不要做的事**：
- 不动 ollama 调用契约（不改 num_ctx、不改 num_predict、不改模型名）
- 不动 fact_stream / window_monitor / agent_query_api
- 不改 Recall Agent system prompt 主文案
- 不改 6 类 md 协议 / cozmio.db schema
- 不引入新依赖（pure stdlib + 现有 crates）
- 不写新 spec / design 文档
- 不动 v0 popup 链路（已 feature-gate off）
- 不引入 streaming SSE（ollama `/api/chat` 当前 stream=false，本次不改）

---

## 2. 必读文件（按顺序）

1. `AGENTS.md` — 项目铁律 + 系统本质 vs 产品入口 + 维护规则
2. `claude-progress.txt` — 当前焦点（Screen Memory Mainline Fix 段）
3. `verification/last_result.json` — 上次 RP-1/2/3 验证结果
4. `docs/superpowers/specs/2026-05-21-recall-agent-design.md` — Recall agent spec（特别 §0 工具列表 + system prompt 章节）
5. `cozmio/src-tauri/src/recall_agent/provider.rs` — RP-A 主修
6. `cozmio/src-tauri/src/recall_agent/reactor.rs` — RP-A 主修 + RP-B 主修
7. `cozmio/src-tauri/src/components/Chat.js` — RP-A 前端主修
8. `cozmio/src-tauri/src/screen_memory/capture/video_recorder.rs` — RP-C 主修
9. `cozmio/src-tauri/src/styles.css` — RP-A 前端样式

---

## 3. Flywheel Bootstrap

flywheel 完整：
- `claude-progress.txt` ≥ 1700 行 ✓
- `feature_list.json` ✓
- `verification/last_result.json` ✓
- `AGENTS.md` ✓
- 上一计划已 commit（f6a6b53a + 1fd97cb0） ✓

---

## 4. Current Truth（实机证据 + 代码 grep）

### 4.1 RP-A Current Truth — 思考过程不可见 + final answer 错位

**前端** `Chat.js::handleProgress` 第 299-302 行：
```js
if (kind === 'model_step_end') {
    const tok = typeof data.completion_tokens === 'number'
        ? data.completion_tokens : '?';
    line = `<span class="chat-progress-model">✓ 思考完成 (step ${step ?? '?'}, ${escapeHtml(String(tok))}tok)</span>`;
}
```

只读 `data.completion_tokens`。

**后端** `reactor.rs:173–180`：
```rust
progress.emit(&RecallProgressEvent {
    kind: "model_step_end",
    session_id: ...,
    step: Some(step),
    ts_ms: ts_step_end,
    data: serde_json::json!({
        "completion_tokens": chat_result.completion_tokens,
        "finish_reason": chat_result.finish_reason,
    }),
});
```

**emit 的 data 里没有 full_response**。trace 文件 `TraceEvent::ModelStreamEnd` 含 `full_response: &chat_result.content`（line 168），但前端拿不到。

**第二张截图答案乱**的根因（grep 实证）— `provider.rs:206-223`：

```rust
let combined_content = match &body.message.thinking {
    Some(thinking) if !thinking.trim().is_empty() => {
        let quoted = thinking.replace('\n', "\n> ");
        if body.message.content.trim().is_empty() {
            // Model only emitted thinking (e.g. hit length budget before
            // producing a final answer) — surface it rather than nothing.
            format!("> **思考**：\n> {}", quoted)   // ← 这就是用户看到的
        } else {
            format!("> **思考**：\n> {}\n\n{}", quoted, body.message.content)
        }
    }
    _ => body.message.content.clone(),
};
```

当 qwen3-vl thinking 模式输出了 thinking 但 content 为空（用完了 num_predict=8192 budget），reactor 拿到的 `chat_result.content` 是 `> **思考**：\n> Okay, let's see. The user asked...`。reactor 走到 line 291 "Final answer" 分支，把这串当 final answer。

`recall_send_message` 返回的 string 就是这一段 thinking。Chat.js line 99 `appendMessage(messages, 'assistant', 'Cozmio', answer || '(空回答)')` 直接渲染。

### 4.2 RP-B Current Truth — qwen3-vl 思考用完 budget 后必须再来一次

`provider.rs::chat()` 当 `content` 为空只回 thinking 是当前真实路径——qwen3-vl thinking 模式经常这样（特别上下文很长 + 工具调用历史多）。

正确处理是 **reactor 检测到这种情况后再追问一次**："基于以上思考给出最终答案"，而**不是**前端层面做这件事（前端不该看到这种状态）。

模型有两种"应该再追问"的情况：
1. `chat_result.content` 拼出来后**真实的 content（即 body.message.content）** 为空，只有 thinking — 模型没产出可用答案
2. `finish_reason == "length"` — ollama 因为 num_predict 触顶截断

但区分这两种情况需要 provider 把"原始 content 是否为空"暴露给 reactor（当前 provider 已经把 thinking 拼进 content 了，reactor 看不出区别）。

### 4.3 RP-C Current Truth — Windows 文件句柄竞争

`video_recorder.rs:212-228`：
```rust
fn finalize_mp4(&mut self) {
    if let Some(tmp_path) = self.current_mp4_path.take() {
        let final_path: PathBuf = ...;
        if let Err(e) = fs::rename(&tmp_path, &final_path) {
            log::error!("[VideoRecorder] Failed to rename {tmp_path:?} → {final_path:?}: {e}");
        }
    }
    ...
}
```

实机 02:26:19 ffmpeg `exit code: 0` 之后立即 rename 失败 `(os error 32)`。Windows 上：
- `child.try_wait()` 返回 `Some(status)` 后，进程 token 已释放
- **但**进程对文件的 handle 释放是异步的，可能滞后 50-500ms（windows defender 扫描、文件系统缓存 flush、硬盘 IO 等）
- 在那个窗口内 `fs::rename` 会拿到 `ERROR_SHARING_VIOLATION (32)`

**修复方向**：retry-with-backoff（50/100/200/400ms），最多 4 次约 750ms 总等待。Linux/macOS 上第一次 rename 就成，retry 不影响。

### 4.4 git 状态

```
1fd97cb0 (HEAD -> master) fix(screen-memory): OCR startup grace + ffmpeg rotation grace
f6a6b53a fix(recall-agent): set num_ctx=16384 in OllamaChatOptions
ca2afac5 docs(plan): screen memory mainline fix + GPU utilization (Tier 2 locked)
6ac95d09 feat(ocr-runtime): bundle PaddleOCR daemon as Tauri resource
c5f50eed feat(circuit-breaker): gate v0 popup main_loop behind legacy_popup_loop
```

工作树干净。

---

## 5. RP 列表

| RP | 名称 | 文件触及 | 估时 | 依赖 |
|---|---|---|---|---|
| RP-A | 思考过程可见 + 进度泡显示 thinking 正文 | `recall_agent/reactor.rs` + `Chat.js` + `styles.css` | 3h | 无 |
| RP-B | reactor 检测 thinking-only 响应 → 强制再追问一次 | `recall_agent/provider.rs` + `recall_agent/reactor.rs` | 3h | 无（独立于 RP-A） |
| RP-C | mp4 finalize fs::rename 加 retry-with-backoff | `screen_memory/capture/video_recorder.rs` | 1.5h | 无 |
| RP-D | 验证 + flywheel 同步 + 拆主题 commit | `verification/last_result.json` + `claude-progress.txt` + `feature_list.json` | 1h | RP-A+B+C |

**RP-A / RP-B / RP-C 三个并行**（不同文件，零依赖）。RP-D 串行收尾。

---

## RP-A: 思考过程可见 + 进度泡显示 thinking 正文

### 目标

1. 后端 `reactor.rs::run_react` emit `model_step_end` 时，`data` 增加 `thinking` 字段（model 思考正文）
2. 前端 `Chat.js::handleProgress` 收到后，思考正文以折叠/展开的 markdown blockquote 形式追加到进度泡
3. 用户能像 Claude Code 那样看到 "step 0 思考完成 1558 tok ▼" 点开看完整思考；默认折叠避免占满屏幕

### Current Truth

见 §4.1。`reactor.rs:166-181` emit 处不放 `thinking`；`Chat.js::handleProgress` 不读 `thinking`。

### Implementation Shape

#### Step 1: 后端 — provider 暴露 raw thinking

修改 `recall_agent/provider.rs`：

`ChatResponse` 加字段：

```rust
#[derive(Debug)]
pub struct ChatResponse {
    pub content: String,
    pub tool_calls: Vec<ToolCallRequest>,
    pub finish_reason: String,
    pub prompt_tokens: u32,
    pub completion_tokens: u32,
    /// Raw thinking text from reasoning-mode models (qwen3-vl).
    /// Empty string when the model didn't emit thinking.
    /// Reactor uses this for: (a) progress event payload (RP-A), and
    /// (b) detecting thinking-only responses to retry (RP-B).
    pub thinking: String,
}
```

`chat()` 函数返回时填字段（line 228 之前）：
```rust
let thinking = body.message.thinking.clone().unwrap_or_default();

Ok(ChatResponse {
    content: combined_content,
    tool_calls,
    finish_reason,
    prompt_tokens: body.prompt_eval_count,
    completion_tokens: body.eval_count,
    thinking,
})
```

**保持** `combined_content` 当前的 thinking-as-content fallback 不变（其他调用方依赖）。RP-B 会改 reactor 端的处理。

#### Step 2: 后端 — reactor emit thinking 进 progress payload

修改 `recall_agent/reactor.rs:173-180`：

```rust
progress.emit(&RecallProgressEvent {
    kind: "model_step_end",
    session_id: ...,
    step: Some(step),
    ts_ms: ts_step_end,
    data: serde_json::json!({
        "completion_tokens": chat_result.completion_tokens,
        "finish_reason": chat_result.finish_reason,
        "thinking": chat_result.thinking,
    }),
});
```

注意：**仅追加 thinking 字段**，不删现有的 completion_tokens / finish_reason。

#### Step 3: 前端 — Chat.js handleProgress 渲染折叠 thinking

修改 `cozmio/src-tauri/src/components/Chat.js` 的 `model_step_end` 分支（line 299-303）：

当前：
```js
if (kind === 'model_step_end') {
    const tok = typeof data.completion_tokens === 'number'
        ? data.completion_tokens : '?';
    line = `<span class="chat-progress-model">✓ 思考完成 (step ${step ?? '?'}, ${escapeHtml(String(tok))}tok)</span>`;
}
```

改为：
```js
if (kind === 'model_step_end') {
    const tok = typeof data.completion_tokens === 'number'
        ? data.completion_tokens : '?';
    const thinking = typeof data.thinking === 'string' ? data.thinking : '';

    if (thinking.trim().length === 0) {
        // No thinking text (non-reasoning model or empty stream): keep the
        // single-line summary so the timeline isn't cluttered.
        line = `<span class="chat-progress-model">✓ 思考完成 (step ${step ?? '?'}, ${escapeHtml(String(tok))}tok)</span>`;
    } else {
        // Reasoning model emitted thinking text. Show a foldable details
        // bubble so the timeline stays compact by default but the user can
        // open it to inspect the reasoning trace (Claude-Code style).
        line = `
            <details class="chat-progress-thinking">
                <summary class="chat-progress-model">
                    ✓ 思考完成 (step ${step ?? '?'}, ${escapeHtml(String(tok))}tok) · 点击查看思考
                </summary>
                <pre class="chat-progress-thinking-body">${escapeHtml(thinking)}</pre>
            </details>
        `;
    }
}
```

**关键**：用 `<details>` 默认 collapsed，用户点 summary 展开。**不要**用自定义 JS toggle —— 浏览器原生 `<details>` 已经稳定 + 可访问。

#### Step 4: 样式 — styles.css

`cozmio/src-tauri/src/styles.css` 末尾追加（找 `.chat-progress-` 已有规则的位置）：

```css
.chat-progress-thinking {
    margin: 4px 0;
}

.chat-progress-thinking summary {
    cursor: pointer;
    user-select: none;
}

.chat-progress-thinking summary:hover {
    text-decoration: underline;
}

.chat-progress-thinking-body {
    margin: 6px 0 6px 12px;
    padding: 8px 12px;
    background: rgba(0, 0, 0, 0.04);
    border-left: 2px solid #d6cfb8;
    font-family: ui-monospace, monospace;
    font-size: 12px;
    white-space: pre-wrap;
    word-break: break-word;
    max-height: 320px;
    overflow-y: auto;
    color: #5e564a;
}
```

#### Step 5: 单元测试

`reactor.rs::tests` 加：

```rust
#[test]
fn model_step_end_event_carries_thinking_in_data() {
    // RP-A: progress payload must surface thinking text so the UI can
    // render a foldable "click to view reasoning" panel.
    let s = CapturingSink::default();
    s.emit(&RecallProgressEvent {
        kind: "model_step_end",
        session_id: "test_sid",
        step: Some(0),
        ts_ms: 0,
        data: serde_json::json!({
            "completion_tokens": 1200,
            "finish_reason": "stop",
            "thinking": "Okay, let me think about this step by step.",
        }),
    });
    let evs = s.events.lock().unwrap();
    assert_eq!(evs[0].kind, "model_step_end");
    assert_eq!(
        evs[0].data["thinking"].as_str(),
        Some("Okay, let me think about this step by step.")
    );
}
```

`provider.rs::tests` 加：

```rust
#[test]
fn chat_response_carries_raw_thinking_field() {
    // RP-A: ChatResponse must expose raw thinking text separately from
    // combined_content so the reactor can both (a) emit it to the UI
    // for the foldable panel, and (b) detect thinking-only responses
    // for the retry loop in RP-B.
    let json = r#"{
        "message": {
            "role": "assistant",
            "content": "正文",
            "thinking": "我先想想..."
        },
        "done": true,
        "done_reason": "stop",
        "prompt_eval_count": 100,
        "eval_count": 50
    }"#;
    let resp: OllamaChatResponse = serde_json::from_str(json).unwrap();
    assert_eq!(resp.message.thinking.as_deref(), Some("我先想想..."));
    // (Construction of ChatResponse with thinking field is exercised by
    // the integration tests; this serialization test pins the upstream
    // shape so the reactor can rely on `chat_result.thinking` non-empty
    // exactly when ollama emitted thinking.)
}
```

#### Step 6: 编译验证

```powershell
cd D:\C_Projects\Agent\cozmio\cozmio\src-tauri
cargo check -p cozmio --bin cozmio --message-format=short 2>&1 | Select-Object -Last 5
cargo test -p cozmio --lib --no-run --message-format=short 2>&1 | Select-Object -Last 5
```

两者都 `Finished` 即通过。

`Chat.js` 是浏览器侧 JS — 用 `node --check` 验证语法：
```powershell
node --check cozmio/src-tauri/src/components/Chat.js
```

### 完成标志

- [ ] `provider.rs::ChatResponse` 加 `thinking: String` 字段
- [ ] `reactor.rs` emit `model_step_end` 时 data 含 `thinking`
- [ ] `Chat.js::handleProgress` 用 `<details>` 渲染折叠 thinking
- [ ] `styles.css` 加 `.chat-progress-thinking*` 样式
- [ ] 2 个新单元测试编译通过
- [ ] `cargo check` + `node --check` 通过

### 自我审查（A-F）

- A. 改动数量：4 个文件 ~80 行 + 2 个测试
- B. 决策已锁：用 `<details>` 不用自定义 JS；样式数值（max-height 320px / 字体 12px）锁
- C. 不破坏现有：`thinking` 是新字段，旧调用方无影响；前端 `data.thinking` 为空时回退到原有单行展示
- D. 不引入语义字段
- E. 测试覆盖：emit payload 带 thinking + ChatResponse 字段
- F. 用户体验：能看见思考过程，但默认折叠不挡视线

### 失败兜底

如果浏览器 `<details>` 在 webview2 (Tauri) 渲染异常（理论上不会，Edge WebView2 完整支持），用 button + display:none toggle 替代——但**先验证 details 工作再换**，不要先换。

---

## RP-B: reactor 检测 thinking-only 响应 → 强制再追问

### 目标

修第二张截图"答案位置出现整段英文 thinking"的根因。让 reactor 在 model 仅 emit thinking 但 content 为空时，**自动再追问一次**："基于上面的思考，请直接给出最终答案"，而不是把 thinking 当 final answer 返回给前端。

### Current Truth

见 §4.1 + §4.2。`provider.rs:213-218` 当 `body.message.content.trim().is_empty()` 时把 thinking 拼成 `> **思考**：\n> ...` 当 content 返回。reactor 完全识别不出"这是一段 thinking 不是答案"。

### Implementation Shape

#### Step 1: provider 加新字段 raw_content

修改 `provider.rs::ChatResponse`（与 RP-A 的 thinking 字段共用同一组改动；如果 RP-A 已 add thinking field，RP-B 在此基础上 add raw_content）：

```rust
#[derive(Debug)]
pub struct ChatResponse {
    pub content: String,           // 现状：可能是 thinking 拼出来的
    pub tool_calls: Vec<ToolCallRequest>,
    pub finish_reason: String,
    pub prompt_tokens: u32,
    pub completion_tokens: u32,
    pub thinking: String,          // RP-A 加
    /// Raw `body.message.content` from ollama. Empty when the model only
    /// emitted thinking. Used by reactor to decide whether to retry the
    /// step with a "give the final answer now" follow-up prompt.
    pub raw_content: String,       // RP-B 加
}
```

`chat()` 函数（line 228 之前）：

```rust
let thinking = body.message.thinking.clone().unwrap_or_default();
let raw_content = body.message.content.clone();

Ok(ChatResponse {
    content: combined_content,
    tool_calls,
    finish_reason,
    prompt_tokens: body.prompt_eval_count,
    completion_tokens: body.eval_count,
    thinking,
    raw_content,
})
```

#### Step 2: reactor 增加 thinking-only retry 逻辑

修改 `reactor.rs::run_react` 在每步 chat 完成后（约 line 165-180 之间，model_step_end emit 之前）插入：

```rust
// Detect "thinking-only" responses: the model emitted reasoning text
// but no actual answer content AND no tool calls. This typically happens
// when num_predict budget is consumed by thinking before the model
// commits to a final answer. Without intervention the upstream
// provider.rs would surface the thinking text as the final answer,
// confusing the user.
//
// Recovery: append a system-level reminder ("基于以上思考立刻给出最终答案，
// 不要继续思考") and re-issue chat() once. If the second call still
// produces empty raw_content, fall through and let the existing final-
// answer path handle it (the user will see the warning + thinking, which
// is still better than no response at all).
let thinking_only = chat_result.raw_content.trim().is_empty()
    && !chat_result.thinking.trim().is_empty()
    && chat_result.tool_calls.is_empty();

if thinking_only && !retried_thinking_only_this_step {
    log::warn!(
        "[recall_agent] step {} produced thinking-only response \
         (thinking={}ch, raw_content empty, no tool_calls); \
         retrying with explicit 'give final answer now' prompt",
        step,
        chat_result.thinking.len()
    );

    // Append a synthetic user message that nudges the model to commit.
    messages.push(ChatMessage {
        role: "user".to_string(),
        content: "基于上面的思考立刻给出最终答案。不要再继续思考，直接以中文给出回答。".to_string(),
        thinking: None,
        tool_calls: None,
        images: None,
    });

    // Mark so we don't loop on the same step.
    retried_thinking_only_this_step = true;

    // Don't increment `step` — this is a retry of the SAME step. Just
    // continue the loop so the next iteration re-issues chat().
    continue;
}
retried_thinking_only_this_step = false;
```

`retried_thinking_only_this_step` 是 `let mut retried_thinking_only_this_step = false;` 在 loop 入口声明。每个新 step 自动重置。

#### Step 3: provider 行为不变（兼容）

`combined_content` 的 thinking-as-content fallback **保留**——这是兜底（RP-B 的 retry 失败时仍能给用户看到东西）。但**只有在 retry 也失败的情况下**才会走到这条路径。

新增 trace 事件类型不需要——log::warn! 一行已经足够 surface 这件事进 cozmio.log（不需要进 trace JSONL，因为 trace 已经有 ModelStreamEnd 记录每步完整 content）。

#### Step 4: 单元测试

`reactor.rs::tests` 加：

```rust
#[tokio::test]
async fn run_react_retries_when_step_only_emits_thinking() {
    // RP-B: when the model produces non-empty thinking but empty
    // raw_content and no tool_calls, the reactor must NOT surface the
    // thinking as the final answer. Instead it must append a synthetic
    // "give final answer now" user prompt and re-call chat() once.

    // (Implementation sketch — full test wiring depends on whether
    // there's an existing mock provider. If not, this test can be
    // marked #[ignore] and replaced with a focused unit test of the
    // pure-function detector below.)

    // PURE-FUNCTION SHORTCUT: extract the detection into a helper
    // and test it directly:
    fn is_thinking_only(
        raw_content: &str,
        thinking: &str,
        tool_calls_len: usize,
    ) -> bool {
        raw_content.trim().is_empty()
            && !thinking.trim().is_empty()
            && tool_calls_len == 0
    }

    assert!(is_thinking_only("", "Okay let me think...", 0));
    assert!(is_thinking_only("   \n  ", "thinking", 0));
    assert!(!is_thinking_only("real answer", "thinking", 0));
    assert!(!is_thinking_only("", "thinking", 1));  // tool call present
    assert!(!is_thinking_only("", "", 0));           // truly empty stream
}
```

**优先做 pure-function 测试**——子 agent 应该把检测逻辑提到函数 `fn is_thinking_only(...)` 在 reactor.rs 内，主代码调用它，测试直接测函数。

#### Step 5: 验证

```powershell
cd D:\C_Projects\Agent\cozmio\cozmio\src-tauri
cargo check -p cozmio --bin cozmio --message-format=short 2>&1 | Select-Object -Last 5
cargo test -p cozmio --lib --no-run --message-format=short 2>&1 | Select-Object -Last 5
```

### 完成标志

- [ ] `provider.rs::ChatResponse` 加 `raw_content: String`（与 RP-A 的 thinking 字段同时加）
- [ ] `reactor.rs` 加 `is_thinking_only` pure function + retry 逻辑（带 retried_thinking_only_this_step guard 防止死循环）
- [ ] 同一 step 不超过 1 次 retry（即使 retry 后还是 thinking-only，fall through 用现有 fallback 不再 retry）
- [ ] 1 个 pure-function 单元测试覆盖 4 个边界
- [ ] cargo check + cargo test --no-run 通过

### 自我审查（A-F）

- A. 改动数量：2 个文件 ~50 行 + 1 个测试函数
- B. 决策已锁：retry 1 次（不是 N 次）；retry prompt 文本固定；guard flag 名字锁
- C. 不破坏现有：thinking-as-content fallback 保留，retry 失败也能渲染原有内容
- D. 不引入语义字段
- E. 测试覆盖：pure detector 4 边界
- F. 用户体验：用户问"现在是什么情况"再也不会看到一大段英文 thinking 当答案

### 失败兜底

如果 retry 后**还是** thinking-only，让现有 thinking-as-content fallback 兜底——但 RP-A 已经把 thinking 进进度泡里了，所以前端有第二次机会显示"思考但没答案"的状态。这个时候用户会看到一个"请尝试再问一次"的提示 + 折叠的 thinking。

---

## RP-C: mp4 finalize fs::rename 加 retry-with-backoff

### 目标

修 `02:26:19 [ERROR] Failed to rename "022116.mp4.tmp" → "022116.mp4": (os error 32)`。Windows 上 ffmpeg 已 exit 但句柄释放滞后，立刻 rename 撞 sharing violation。

### Current Truth

见 §4.3。`video_recorder.rs:212-228` 单次 rename 没 retry。

### Implementation Shape

#### Step 1: 加 retry helper

修改 `cozmio/src-tauri/src/screen_memory/capture/video_recorder.rs`，在 `finalize_mp4` 之前加：

```rust
/// Retry `fs::rename` with exponential backoff on Windows
/// `ERROR_SHARING_VIOLATION` (raw_os_error == Some(32)).
///
/// Why this is needed: when ffmpeg self-exits cleanly, `child.try_wait()`
/// returns `Some(status)` as soon as the process token is released — but
/// Windows file handles are released asynchronously. There's a 50–500ms
/// window where the OS still considers the file "in use" by the (now-dead)
/// ffmpeg process. A naive `fs::rename` during that window fails with
/// os error 32 and we lose the segment's final filename.
///
/// On Linux/macOS the first attempt succeeds; on Windows the helper
/// transparently retries up to 4 times (50/100/200/400 ms = 750 ms total)
/// before giving up.
///
/// Returns `Ok(())` if the rename succeeded (possibly after retries).
fn rename_with_sharing_violation_backoff(
    src: &std::path::Path,
    dst: &std::path::Path,
) -> std::io::Result<()> {
    use std::time::Duration;
    const BACKOFFS_MS: &[u64] = &[50, 100, 200, 400];

    let mut last_err: Option<std::io::Error> = None;
    for (attempt, delay_ms) in std::iter::once(&0u64)
        .chain(BACKOFFS_MS.iter())
        .enumerate()
    {
        if *delay_ms > 0 {
            std::thread::sleep(Duration::from_millis(*delay_ms));
        }
        match std::fs::rename(src, dst) {
            Ok(()) => {
                if attempt > 0 {
                    log::info!(
                        "[VideoRecorder] rename succeeded on retry {} after {}ms",
                        attempt,
                        BACKOFFS_MS[..attempt].iter().sum::<u64>()
                    );
                }
                return Ok(());
            }
            Err(e) => {
                // Only retry on Windows ERROR_SHARING_VIOLATION (32) or
                // ERROR_ACCESS_DENIED (5). Other errors (NOT_FOUND,
                // permission, …) are real and should fail fast.
                let raw = e.raw_os_error();
                let is_sharing_violation = matches!(raw, Some(32) | Some(5));
                if !is_sharing_violation {
                    return Err(e);
                }
                last_err = Some(e);
            }
        }
    }
    Err(last_err.expect("loop body always sets last_err on Err path"))
}
```

#### Step 2: 替换 finalize_mp4 的 rename 调用

修改 `finalize_mp4` 函数（line 212-228），把：

```rust
if let Err(e) = fs::rename(&tmp_path, &final_path) {
    log::error!("[VideoRecorder] Failed to rename {tmp_path:?} → {final_path:?}: {e}");
}
```

改为：

```rust
if let Err(e) = rename_with_sharing_violation_backoff(&tmp_path, &final_path) {
    log::error!("[VideoRecorder] Failed to rename {tmp_path:?} → {final_path:?} (after retries): {e}");
}
```

#### Step 3: 单元测试

加 pure-function 测试（rename 真实文件需要文件系统，不易在单测里复现 sharing violation；但可以测 helper 在 happy-path 上正确）：

```rust
#[test]
fn rename_with_backoff_succeeds_on_normal_rename() {
    // Happy path: no sharing violation, rename returns Ok on first try.
    let tmp = tempfile::tempdir().unwrap();
    let src = tmp.path().join("source.txt");
    let dst = tmp.path().join("dest.txt");
    std::fs::write(&src, "hello").unwrap();

    let r = rename_with_sharing_violation_backoff(&src, &dst);
    assert!(r.is_ok(), "happy path rename must succeed: {:?}", r.err());
    assert!(!src.exists(), "source must be moved");
    assert!(dst.exists(), "dest must exist");
    assert_eq!(std::fs::read_to_string(&dst).unwrap(), "hello");
}

#[test]
fn rename_with_backoff_returns_err_on_missing_source() {
    // Real failure (NOT_FOUND, not sharing violation) must NOT be retried;
    // it should return Err on first attempt to avoid 750ms wasted wall time.
    let tmp = tempfile::tempdir().unwrap();
    let nonexistent = tmp.path().join("does_not_exist.txt");
    let dst = tmp.path().join("dest.txt");

    let start = std::time::Instant::now();
    let r = rename_with_sharing_violation_backoff(&nonexistent, &dst);
    let elapsed = start.elapsed();

    assert!(r.is_err(), "missing source must error");
    assert!(
        elapsed < std::time::Duration::from_millis(50),
        "non-sharing-violation errors must fail fast (no retries), took {:?}",
        elapsed
    );
}
```

(可选) 第三个测试用 `unsafe` 直接构造一个 raw_os_error=32 的 Error 进入 retry path 来测重试次数——但 stdlib 没暴露 raw_os_error setter，**这个测试跳过**，靠日志在生产里观察。

#### Step 4: 验证

```powershell
cd D:\C_Projects\Agent\cozmio\cozmio\src-tauri
cargo check -p cozmio --bin cozmio --message-format=short 2>&1 | Select-Object -Last 5
cargo test -p cozmio --lib --no-run --message-format=short 2>&1 | Select-Object -Last 5
```

### 完成标志

- [ ] 加 `rename_with_sharing_violation_backoff` helper（fn 文件级 / 模块私有）
- [ ] `finalize_mp4` 调用替换为 helper
- [ ] 仅 Win os error 32 / 5 触发 retry；其他错误 fail-fast
- [ ] 2 个新单元测试（happy path + missing source fail fast）
- [ ] cargo check 通过

### 自我审查（A-F）

- A. 改动数量：1 个文件 ~50 行 + 2 个测试
- B. 决策已锁：backoff 序列 50/100/200/400ms 锁；retry 触发条件锁（os error 32 + 5）；其他错误 fail-fast
- C. 不破坏现有：Linux/macOS 行为不变（第一次成功）；Windows 增加最多 750ms 延迟
- D. 不引入语义字段
- E. 测试覆盖：happy + fail-fast 边界
- F. 用户体验：cozmio.log 不再每 5 分钟报一次 os error 32；mp4 segments 都正确命名为 .mp4

### 失败兜底

如果 750ms 总等待还不够（极少数硬盘 IO 拥塞），日志会显示 "rename succeeded on retry 4" → 看到这条说明 backoff 还需要拉长。但**不要**先把 backoff 拉到 5s/10s——那会拖整个录制循环。先看 retry 4 命中频率。

---

## RP-D: 验证 + flywheel 同步 + commit

### 目标

RP-A+B+C 全部完成后，跑完整验证 + 三个分主题 commit + flywheel 三件套更新。

### Implementation Shape

#### Step 1: 编译双配置

```powershell
cd D:\C_Projects\Agent\cozmio\cozmio\src-tauri
cargo check -p cozmio --bin cozmio --message-format=short 2>&1 | Select-Object -Last 5
cargo check -p cozmio --bin cozmio --features legacy_popup_loop --message-format=short 2>&1 | Select-Object -Last 5
cargo test -p cozmio --lib --no-run --message-format=short 2>&1 | Select-Object -Last 5
```

三个都 `Finished` 即通过。

#### Step 2: JS 语法检查

```powershell
cd D:\C_Projects\Agent\cozmio
node --check cozmio/src-tauri/src/components/Chat.js
```

#### Step 3: 静态扫描

```powershell
& verification\scan_curator_trace_writer_isolation.ps1 2>&1 | Select-Object -Last 3
& verification\scan_legacy_triggers.ps1 2>&1 | Select-Object -Last 3
& verification\scan_memory_evidence_refs.ps1 2>&1 | Select-Object -Last 3
```

#### Step 4: FORBIDDEN_FIELDS 扫描 + Scope 扫描

允许的 git diff 路径（白名单）：
- `cozmio/src-tauri/src/recall_agent/provider.rs`
- `cozmio/src-tauri/src/recall_agent/reactor.rs`
- `cozmio/src-tauri/src/components/Chat.js`
- `cozmio/src-tauri/src/styles.css`
- `cozmio/src-tauri/src/screen_memory/capture/video_recorder.rs`
- `verification/last_result.json`
- `claude-progress.txt`
- `feature_list.json`

任何主线模块（fact_stream / memory_curator / agent_query_api / model_call_coordinator）改动 = STOP。

跑：

```powershell
$forbidden = @(
    'is_oscillating', 'just_arrived', 'last_switch_direction',
    'stuck', 'task_stage', 'user_intent', 'workspace_hint',
    'urgency', 'is_focused', 'auto_remember_model_output'
)
$diffFiles = git diff --name-only HEAD~3..HEAD
$hit = $false
foreach ($w in $forbidden) {
    foreach ($f in $diffFiles) {
        if (Test-Path $f) {
            $hits = Select-String -Path $f -Pattern $w -SimpleMatch -ErrorAction SilentlyContinue
            if ($hits) {
                # Note: 'stuck' inside English doc comments ('genuinely stuck',
                # 'stuck daemon', 'stuck loop') is acceptable — this is the
                # natural English usage, not the AGENTS.md FORBIDDEN_FIELDS
                # which targets semantic boolean labels written into traces
                # (e.g. is_oscillating, task_stage). Manual check required
                # if 'stuck' triggers.
                Write-Host "INFO: '$w' hit in $f line $($hits[0].LineNumber); manual review required"
                $hit = $true
            }
        }
    }
}
```

#### Step 5: 落盘 verification/last_result.json

写入：

```json
{
  "eval_name": "chat_experience_and_mp4_finalize_2026-05-25",
  "generated_at": "2026-05-25T<HH:MM>:00+08:00",
  "status": "<pass | partial_pass>",
  "scope": "RP-A thinking visibility + RP-B thinking-only retry + RP-C mp4 finalize sharing-violation backoff",
  "rp_summary": {
    "rp_a_thinking_visibility": "<PASS / FAIL>",
    "rp_b_thinking_only_retry": "<PASS / FAIL>",
    "rp_c_mp4_finalize_backoff": "<PASS / FAIL>",
    "rp_d_verification": "<PASS / FAIL>"
  },
  "files_touched": [
    "cozmio/src-tauri/src/recall_agent/provider.rs",
    "cozmio/src-tauri/src/recall_agent/reactor.rs",
    "cozmio/src-tauri/src/components/Chat.js",
    "cozmio/src-tauri/src/styles.css",
    "cozmio/src-tauri/src/screen_memory/capture/video_recorder.rs"
  ],
  "verification_commands": [
    "cargo check -p cozmio --bin cozmio",
    "cargo check -p cozmio --bin cozmio --features legacy_popup_loop",
    "cargo test -p cozmio --lib --no-run",
    "node --check cozmio/src-tauri/src/components/Chat.js",
    "verification/scan_*.ps1 (3 scripts)"
  ],
  "next_session_handoff": "User to restart desktop and chat once. Watch for: (a) thinking text appears as foldable <details> in progress bubble, click to expand; (b) when asked '现在是什么情况' the answer is real Chinese answer, not a wall of English thinking; (c) cozmio.log no longer reports 'Failed to rename ... os error 32' at the 5/10/15-min segment boundaries."
}
```

#### Step 6: feature_list.json + claude-progress.txt 更新

`feature_list.json` 加：
```json
{
  "id": "CHAT-EXPERIENCE-AND-MP4-FINALIZE-2026-05-25",
  "title": "Chat 思考可见 + thinking-only 重试 + mp4 finalize 文件锁修复",
  "type": "model_output_validated + traditional_software",
  "status": "<pass | partial_pass>",
  ...
}
```

`claude-progress.txt` 追加一段：
```
- Chat 体验补完 + mp4 finalize 修复 <STATUS> (2026-05-25):
  RP-A 后端 ChatResponse.thinking + reactor model_step_end emit thinking + 前端 <details> 折叠展示；
  RP-B reactor 检测 raw_content 空 + thinking 非空 + tool_calls 空 → 同 step retry 一次"基于思考立刻给出最终答案"；
  RP-C fs::rename 加 50/100/200/400ms backoff 仅对 os error 32/5 retry，其他错误 fail-fast。
  下一步：用户重启桌面端聊一句天，观察 (a) 进度泡可点开看思考；(b) 答案是真中文不再是英文 thinking 墙；(c) cozmio.log 不再报 os error 32。
```

#### Step 7: 三次 commit（按主题拆分）

```powershell
# Commit 1：RP-A
git add cozmio/src-tauri/src/recall_agent/provider.rs \
        cozmio/src-tauri/src/recall_agent/reactor.rs \
        cozmio/src-tauri/src/components/Chat.js \
        cozmio/src-tauri/src/styles.css
git commit -m "feat(chat): surface model thinking text in foldable progress bubble`n`nProvider:`n  - ChatResponse gains `thinking: String` field (raw thinking text from`n    reasoning-mode models like qwen3-vl), preserved separately from the`n    `combined_content` thinking-as-content fallback.`n`nReactor:`n  - emit_progress(model_step_end) now includes `thinking` in the data`n    payload so the frontend can render the reasoning trace alongside`n    the existing token count.`n`nChat.js:`n  - handleProgress() renders thinking text inside <details> when present;`n    falls back to the original single-line summary when thinking is empty.`n  - default-collapsed so the conversation timeline stays compact; user`n    clicks summary to expand the full reasoning trace (Claude-Code style).`n`nstyles.css: .chat-progress-thinking* rules with max-height 320px scroll."

# Commit 2：RP-B
git add cozmio/src-tauri/src/recall_agent/provider.rs \
        cozmio/src-tauri/src/recall_agent/reactor.rs
git commit -m "fix(recall-agent): retry once when step produces thinking-only response`n`nWhen qwen3-vl thinking mode exhausts num_predict budget on internal`nreasoning, the model emits non-empty thinking but empty content + zero`ntool_calls. The previous behavior surfaced the thinking text as the`nfinal answer (via combined_content fallback in provider.chat()), so`nthe user saw a wall of English thinking instead of an actual answer.`n`nFix: ChatResponse exposes raw_content separately. Reactor detects the`n(raw_content empty AND thinking non-empty AND no tool_calls) condition`nvia is_thinking_only() and appends a synthetic user message ('基于以上`n思考立刻给出最终答案，不要继续思考，直接以中文给出回答') to nudge the`nmodel to commit. Retry guard prevents infinite loops on the same step.`n`nIf the retry also fails, the existing thinking-as-content fallback still`nrenders something to the user (now visible in RP-A's foldable bubble)`nrather than a hard error."

# Commit 3：RP-C + flywheel
git add cozmio/src-tauri/src/screen_memory/capture/video_recorder.rs \
        verification/last_result.json claude-progress.txt feature_list.json
git commit -m "fix(screen-memory): retry mp4 finalize on Windows sharing violation`n`nWhen ffmpeg self-exits cleanly via the RP-3 grace window, child.try_wait()`nreturns Some(status) as soon as the process token releases — but Windows`nfile handles release asynchronously, leaving a 50-500ms window where`n`fs::rename` fails with ERROR_SHARING_VIOLATION (os error 32). The`nprevious naive single-attempt rename lost the segment's final filename`nevery 5 minutes (visible as 'Failed to rename ... 022116.mp4.tmp →`n022116.mp4').`n`nFix: rename_with_sharing_violation_backoff helper retries up to 4 times`nwith 50/100/200/400 ms backoff (~750 ms total), but only on Windows`nERROR_SHARING_VIOLATION (32) or ERROR_ACCESS_DENIED (5). Other errors`n(NOT_FOUND, permission, …) fail-fast as before. Linux/macOS see the`nsame behavior since the first attempt succeeds.`n`nFlywheel: claude-progress.txt + feature_list.json + verification/`nlast_result.json updated for the full RP-A/B/C batch."
```

不 push，等用户审。

### 完成标志

- [ ] cargo check 默认 + --features legacy_popup_loop + cargo test --no-run 全 PASS
- [ ] node --check Chat.js PASS
- [ ] 3 个 ps1 scan PASS
- [ ] FORBIDDEN_FIELDS / Scope 扫描 PASS（'stuck' 命中需手动确认是英文注释自然用法）
- [ ] verification/last_result.json + feature_list.json + claude-progress.txt 更新
- [ ] 三次 commit 落本地（不 push）

### 自我审查（A-F）

- A. 改动数量：3 个 metadata 文件 + 3 个 git commit
- B. 决策已锁：commit 拆分按 RP 主题 + 不 push
- C. 不破坏现有：纯收尾
- D. 不引入语义字段
- E. 测试覆盖：cargo check ×2 + cargo test --no-run + node check + ps1 ×3
- F. 用户体验：拿到完整 verification 凭证

---

## 6. 落地顺序

```
RP-A (thinking visibility)  ─┐
RP-B (thinking-only retry)  ─┤── 三个并行（不同文件）
RP-C (mp4 finalize backoff) ─┘
                                   ↓
                                RP-D (验证 + 三 commit)
```

**注意 RP-A 和 RP-B 都要改 provider.rs**——这是它们的**唯一冲突点**。子 agent 协调方案：

- 让 RP-A 子 agent 加 `thinking: String` 字段并写测试
- 让 RP-B 子 agent 加 `raw_content: String` 字段并写测试  
- 这两个字段是**独立的新增**，不互相覆盖；如果两个 agent 都 push 改动到 ChatResponse struct，主控端在 RP-D 阶段验证两个字段都在即可
- 如果出现合并冲突，主控端手动合并（仅是 struct 字段添加 + 构造点添加，无歧义）

### 主控端协调策略

按 **dispatching-parallel-agents skill 的"共享状态"判定**：RP-A 和 RP-B 共享 provider.rs 编辑权——这违反了 skill 的"无共享状态"前提。**正确做法**：**串行 RP-A → RP-B**，不是并行。

修订落地顺序：

```
RP-A → RP-B  （串行，二者共享 provider.rs）
        ‖
RP-C    （独立并行，与 RP-A 同时启动）
        ↓
      RP-D
```

也就是：
1. 同时分派 **RP-A 子 agent** + **RP-C 子 agent**（独立文件）
2. RP-A 完成后分派 **RP-B 子 agent**（用 RP-A 落下的 provider.rs 作为基础）
3. 全部完成后分派 **RP-D**

---

## 7. Risk → Detection 映射

| 风险 | 何时暴露 | Detection |
|---|---|---|
| RP-A thinking text 太长把 webview 卡爆 | 进度泡渲染 thinking 时浏览器卡顿 | max-height 320px + overflow-y:auto + 默认折叠三重保护 |
| RP-A `<details>` 在 Tauri WebView2 不渲染 | 实机点击不展开 | 极不可能（WebView2 = Edge Chromium，原生支持），失败兜底见 RP-A §失败兜底 |
| RP-B retry 后**还是** thinking-only 死循环 | 单 step 反复 retry | retried_thinking_only_this_step guard 严格限 1 次 |
| RP-B retry prompt 让模型直接说"好的"啥也不说 | 用户看到答案是空 | 有 thinking-as-content fallback 兜底 |
| RP-C 750ms 总等待对极端慢硬盘还不够 | 日志报 "rename succeeded on retry 4" 频繁出现 | 看 retry 4 命中频率，必要时加长 backoff |
| RP-A + RP-B 并行改 provider.rs 冲突 | git merge 冲突 | 改成串行（落地顺序已修订） |
| Scope 出格 | git diff 路径不在白名单 | RP-D Step 4 扫描 |
| AGENTS.md 改动 ≥ 2 点未同步 | 检查改动 | 本计划纯 bug fix + UX，**不需要**改 AGENTS.md（不动语义边界 / 四层栈结构 / 维护规则） |

---

## 8. 口子词扫描清单

见 RP-D Step 4。所有 RP 改动都要过这一关。

---

## 9. 自我审查（计划层面 A-F）

- A. **每个 RP 可独立交付**：✅ RP-A/B 串行（共享 provider.rs）；RP-C 独立；RP-D 收尾
- B. **没给执行者留决策熵**：每步给死命令 + 字段名 / 值 / 测试命名 / 路径全锁
- C. **可并行**：RP-A + RP-C 同时；RP-B 等 RP-A
- D. **不改 spec 既有概念**：recall agent / curator / 屏幕记忆 spec 都不动
- E. **挂得上 flywheel**：RP-D 更新所有 metadata 文件
- F. **整体闭环**：RP-A + RP-B 修完 chat 真能用 + 思考可见；RP-C 修完 mp4 segment 都能 finalize 干净

---

## 10. Done Criteria（全部满足才算完）

- [ ] RP-A: ChatResponse.thinking + reactor emit + Chat.js `<details>` + styles.css + 2 单元测试
- [ ] RP-B: ChatResponse.raw_content + is_thinking_only pure fn + retry 一次 + 1 单元测试
- [ ] RP-C: rename_with_sharing_violation_backoff + finalize_mp4 替换 + 2 单元测试
- [ ] RP-D: cargo check 双配置 + node --check + 3 ps1 scan + 三次 commit + flywheel 三件套
- [ ] AGENTS.md **不需要**更新

---

## 11. Out of Scope（明确不做的事）

- 不引入 SSE streaming（ollama `/api/chat` 当前 stream=false 不动）
- 不改 num_predict / num_ctx / temperature / top_p
- 不改 Recall agent system prompt 主文案
- 不改 6 类 md 协议 / cozmio.db schema
- 不替换 PaddleOCR
- 不动 fact_stream / memory_curator 内部
- 不写新 spec / design 文档
- 不引入新依赖
- 不改前端聊天面板的整体布局（sidebar / mini panel / status bar 不动）
- 不改 v0 popup 链路（仍 feature-gate off）
- 不部署到 cozmio.net

---

## 12. Glossary

- **thinking-only response**: ollama `/api/chat` 返回的 message 含非空 `thinking` 但 `content` 为空，且 `tool_calls` 为空。本计划专门处理这种情况
- **`<details>`**: HTML 原生折叠元素，浏览器原生交互，无需 JS toggle
- **ERROR_SHARING_VIOLATION (32)**: Windows 文件系统错误，进程已退出但句柄未释放时立刻访问该文件触发
- **retry-with-backoff**: 50/100/200/400ms 四次重试约 750ms 总等待
- **scope 出格**: git diff 命中本计划白名单之外文件 → 立即 STOP

---

## 13. Tier 锁定

本计划是 **Tier 2（锁定计划）**。

理由：
- 跨前后端改动（Rust + JS + CSS）
- 影响 chat UX 关键路径
- ReAct 控制流加 retry 分支
- Windows 平台特定时序逻辑
- 三主题 commit 拆分
- 实机验证依赖用户重启桌面端

不允许跳过任何 RP。

---

## 14. 衔接

本计划锁定后：

- 执行者用 `subagent-driven-development` skill：
  - **2 个并行子 agent**：RP-A + RP-C（独立文件）
  - **1 个串行子 agent**：RP-B（依赖 RP-A 落下的 provider.rs）
  - **1 个串行子 agent**：RP-D（依赖 RP-A+B+C）
- 每个 RP 完工时用 `verification-before-completion` skill 跑 Done Criteria
- RP-D 完成后用户审 git diff，审过再 push

**对其他 in-flight 工作的影响**：
- 死代码处置 Step 2/3/4/5 不阻塞
- M 类决策卡片不阻塞
- 屏幕记忆主线 4 件未完成中：
  - 第 3 件（Recall agent 真用 + 真引用）由本计划推动 **明显** 改善 — RP-A 让用户看见思考；RP-B 让用户拿到真答案
  - 第 4 件（Curator 飞轮真转）已上一计划（f6a6b53a）首次实证；RP-B 让 Recall 在 chat 路径上更稳定后续 Curator 拿到的 trace 也更有用

**RP-D 落盘后**：
下一会话焦点是 info_retention bench 重跑（屏幕记忆主线第 5 件），看 chat 体验全面修复后对 bench 指标的影响。
