# Recall Agent Bugfix + Project Test Harness Plan

Date: 2026-05-23
Status: Locked (Tier 2)
Type: Bugfix + Test infrastructure
Scope: 三个互相独立的 recall_agent runtime bug + 一个项目级 e2e 测试体系
Owner: TBD（用户委派）

---

## 0. 背景与必读

### 用户原话锁定的边界

> "代码不教模型怎么判断时间。代码只把'现在是 X'作为事实塞给模型，剩下让模型自己用。你越教越歪。"
> "整天 cargo build / cargo test / 测试 agent，跟傻子一样。"

第一句锁定 §RP-1 的 prompt 净化方向（删指令、留事实）。
第二句锁定 §RP-4 的存在意义（项目缺真实端到端 harness，本份计划必须把这个补上）。

### 必读文件（按顺序）

1. `AGENTS.md` — 项目铁律：写入时只存事实；语义判断只在 agent 调用工具回答时由模型完成
2. `docs/superpowers/specs/2026-05-21-recall-agent-design.md` — Recall Agent 设计文档（spec §4.5 SYSTEM_PROMPT、§5 工具协议、§7 trace schema）
3. `docs/superpowers/specs/2026-05-21-screen-memory-design.md` — 屏幕记忆 spec（§5 工具响应 schema、§7.3 demo 验证流程）
4. `cozmio/src-tauri/src/recall_agent/prompts/system.md` — 当前 system prompt（含违规指令句）
5. `cozmio/src-tauri/src/recall_agent/session.rs` — `build_system_prompt_for_send()`（§40-43 行注入 NOW_RFC3339）
6. `cozmio/src-tauri/src/recall_agent/tool_client.rs` — `call()` 错误分类（§120-200 行 parse_failed 处理）
7. `cozmio/src-tauri/src/screen_memory/http_api/handlers.rs` — `list_segments_handler` (§70-130 行)
8. `cozmio/src-tauri/src/recall_agent/reactor.rs` — `ProgressSink` trait + `RecallProgressEvent` (§29-100 行)
9. `cozmio/src-tauri/src/recall_agent/commands.rs` — Tauri commands 入口
10. `cozmio/src-tauri/src/components/Chat.js` — 前端聊天 UI

### 不必读但要知道存在

- `verification/recall_admission_eval/` — 已有的离线 fixture eval（本计划要补的是**真实 e2e**，不是替换它）
- 上一份子 agent 已经修过的：`fact_stream/client.rs` no_proxy + `video_recorder.rs` rename — 不动这些

---

## 1. Flywheel Bootstrap

`claude-progress.txt` / `feature_list.json` / `verification/last_result.json` 三件齐全；不需要 bootstrap。

最近一次 verification: `model_call_coordinator_critical_priority_for_user_chat`（2026-05-22 完成，pass）。

---

## 2. Current Truth（基于真实 trace 文件 `01KS9RAA2GEX1KSCPSGE66QKGH.jsonl`）

下面每一条都是**已经发生**的事实，不是推测。

### 2.1 Recall Agent 单次调用实测耗时（不可接受）

| 步 | 行为 | 耗时 | 输入 prompt | 输出 completion | 结果 |
|---|---|---|---|---|---|
| 0 | UserMessage "现在是什么·情况" | 0 | — | — | — |
| 1 | model.chat (step 0) | **152s** | 1499 token | 1453 token | tool_call: list_segments |
| 2 | tool_client.call(list_segments) | 3.3s | from_ts=to_ts=1701800600000 (≈2023-12-05) | — | **ok=false err=parse_failed** |
| 3 | model.chat (step 1) | **148s** | 1576 token | 1989 token | tool_call: list_segments（再次同样的瞎编时间） |
| 4 | tool_client.call(list_segments) | 3.3s | from_ts=1701800300000 to_ts=1701800600000 | — | **ok=false err=parse_failed**（同上） |
| 5 | model.chat (step 2) | 240s 后 | — | — | **ollama chat request failed**（240s timeout 触发） |
| 6 | SessionEnd reason=panel_switch | — | — | — | 用户切走面板 |

**总耗时**：554 秒（9 分钟 14 秒）— 用户全程只看到"思考中"。

### 2.2 模型 step 0 的 thinking 文本（trace `full_response` 前 2000 字摘录）

模型在 think 里**自行编造时间戳**：

> "比如，假设当前时间是2023-10-05 14:30:00，转换为毫秒时间戳，比如1701800600000。"

实际真实当前时间是 **2026-05-23 14:28:16+08:00**（差 2.5 年）。

### 2.3 当前 system prompt（`prompts/system.md`）已经做了什么

- §3 行：`现在是 {{NOW_RFC3339}}` — 由 `session.rs::build_system_prompt_for_send()` 在每次 `send()` 时填充为 RFC 3339 字符串。**事实层做得对。**
- §5-7 行：`如果用户问"刚才"、"现在"、"今天"等相对时间，请以这个时间为基准计算。所有 list_segments / search_ocr 的 from_ts / to_ts 参数都是 Unix 毫秒；你可以从上面的 RFC 3339 时间换算（注意 ms = unix_seconds * 1000）。`

第 5-7 行是**指令**而非事实（"请以…为基准计算"）。这是用户明确反对的写法。本计划 §RP-1 删除。

### 2.4 tool_client.rs 当前版本（已读真实代码）

`call()` 在收到 2xx + 非 JSON body 时返回 `error: "parse_failed: <serde_err>: body=<excerpt>"`。在收到 4xx/5xx 时返回 `error: "http_NNN: <server_error>: <detail>"`。

**但 trace 里 error 字段是 "parse_failed"，纯字符串，无 `body=` 后缀**。这只可能在两种场景：
- (a) trace 是更早版本的二进制录的（但 trace 时间戳 2026-05-23 14:28，是当前会话）
- (b) tool_client 的 ToolResult.error 字段在 trace 写入时被截断或字段映射错位

§RP-2 必须先**复现 + dump raw body**，再下结论；不允许猜。

### 2.5 list_segments handler 当前版本（已读真实代码）

```rust
pub async fn list_segments_handler(Query(params): Query<ListSegmentsQuery>) -> Response {
    let seven_days_ms: i64 = 7 * 24 * 60 * 60 * 1000;
    if params.to_ts - params.from_ts > seven_days_ms { return 400 with error "time range exceeds 7 days"; }
    let reader = make_reader();
    match reader.list_segments(params.from_ts, params.to_ts, limit) {
        Ok(segments) => 200 + Json(ListSegmentsResponse { segments, count }),
        Err(e) => 500 + error,
    }
}
```

模型传的 `from_ts=to_ts=1701800600000` 时 `to_ts - from_ts = 0`，**不会触发 7-day 校验**，应该返回 200 + 空 segments 数组。除非：
- (a) `reader.list_segments()` 在 segment_id 表为 0 行时崩溃返回 500
- (b) handler 和 client 的 `ListSegmentsResponse` schema 不一致（`segments`/`count` 字段名 mismatch）

§RP-2 必须用真实 cozmio HTTP server 复现一次，证明是哪个。

### 2.6 reactor.rs 已经实现了 ProgressSink

- `pub trait ProgressSink { fn emit(&self, ev: &RecallProgressEvent); }`
- `RecallProgressEvent { kind: &'static str, step: Option<u32>, ts_ms: i64, data: serde_json::Value }`
- `kind` 取值：`step_start` / `model_step_end` / `tool_call` / `tool_result` / `final_answer` / `abstain` / `error`
- `session.rs::send()` 已经构造 `AppHandleSink`，channel 名 `recall_progress:<session_id>`
- `commands.rs::recall_send_message` 已经 `sess.set_app_handle(app)`

**后端流式事件已经在 emit 了**。问题在前端 `Chat.js` 没订阅。§RP-3 只动前端。

### 2.7 项目测试体系现状（用户原话："跟傻子一样"）

- ✅ 单元测试覆盖每个模块（`cargo test`：lib 264 + bin 622 + curator 106）
- ✅ 静态扫描（`scan_legacy_triggers.ps1` / `scan_memory_evidence_refs.ps1` / `scan_curator_trace_writer_isolation.ps1`）
- ✅ 离线 fixture eval（`recall_admission_eval/run_recall_admission_eval.ps1`，50 cases，pass_fixture_gate）
- ❌ **完全没有**针对真实 desktop 行为的 e2e 验证
  - 没有 "启动 cozmio + 真实 ollama + 用户问一句话 + 确认 trace 里没有 parse_failed/瞎编时间戳" 的脚本
  - 没有 video_recorder 落盘验证（`videos/<date>/*.mp4` 真存在 + ffprobe 能解码）
  - 没有 OCR 真实跑了的验证（`frames.ocr_status='done'` 计数 > 0）
  - 没有聊天页面 UI 真的渲染了 ReAct 中间事件的验证
- 后果：`.mp4.mp4` bug 跑 1 个月没人发现；OCR 全 pending 跑 1 个月没人发现；`list_segments parse_failed` 跑 1 个月没人发现

§RP-4 补这个。

---

## 3. Risk → Detection 映射表

| 风险 | 何时会暴露 | Detection 在哪 |
|---|---|---|
| RP-1 删了指令但模型仍瞎编时间 | trace 里仍有 1701* / 2023* / 2024* 时间戳 | RP-4 e2e 脚本 §A 断言 |
| RP-1 删错了 prompt 关键约束（如丢了硬性规则 1-4） | 模型输出格式坍塌（无 evidence_refs） | session.rs `build_system_prompt_replaces_placeholder` test + RP-4 e2e |
| RP-2 修了 client 但 server 才是真凶 | client 单元测试全过但 e2e 仍 parse_failed | RP-2 必须**先复现 + 抓 raw body**再改代码 |
| RP-2 改了 server schema 反过来弄破 ProAgentBench 离线 fixture | offline fixture eval 红 | `recall_admission_eval` 脚本（已有）+ RP-2 完成时跑一遍 |
| RP-3 前端订阅 channel 命名拼错 | 后端 emit 但前端 0 接收 | RP-3 子任务 §B 要在浏览器 console 看到 `recall_progress` 事件计数 |
| RP-3 大量事件压垮 IPC 通道 | UI 卡顿 / 事件丢失 | reactor.rs 已经定了 `tool_result` 不携带完整 body（事实 only），RP-3 不要扩 schema |
| RP-4 e2e harness 跑得慢挡构建 | CI/dev loop 时间炸 | RP-4 必须 `#[ignore]` 或独立脚本，不进 `cargo test` 默认集合 |
| RP-4 harness 依赖 ollama 可用性，CI 没 ollama | 别人跑不起来 | RP-4 提供两种模式：mock provider（CI 能跑）+ 真 ollama（本地手动跑） |

---

## 4. 落地顺序与 RP 列表

| RP | 名称 | 文件触及 | 可独立执行 | 依赖 |
|---|---|---|---|---|
| RP-1 | system prompt 时间锚点净化 | `recall_agent/prompts/system.md` | ✅ | 无 |
| RP-2 | list_segments parse_failed 根因调查 + 修复 | `recall_agent/tool_client.rs` 或 `screen_memory/http_api/handlers.rs` | ✅ | 无（与 RP-1 并行） |
| RP-3 | 前端流式渲染 ReAct 中间事件 | `cozmio/src-tauri/src/components/Chat.js` + 可能 `styles.css` | ✅ | 无（与 RP-1/RP-2 并行） |
| RP-4 | 项目级 e2e 测试 harness | `verification/e2e/` 新目录 | 部分 | RP-1/2/3 完成后才能跑出绿 |

**所有 4 个 RP 互不阻塞地实施；RP-4 的"全绿"要求 RP-1/2/3 都完成。**

---

## RP-1: System Prompt 时间锚点净化

### 目标

把 `prompts/system.md` 里的"指令式时间换算说明"改成"事实声明"，符合 AGENTS.md 语义边界原则。

### Current Truth

`cozmio/src-tauri/src/recall_agent/prompts/system.md` 第 3-7 行：

```
【当前时间（系统注入的事实，不是模型推断）】
现在是 {{NOW_RFC3339}}

如果用户问"刚才"、"现在"、"今天"等相对时间，请以这个时间为基准计算。
所有 list_segments / search_ocr 的 from_ts / to_ts 参数都是 Unix 毫秒；
你可以从上面的 RFC 3339 时间换算（注意 ms = unix_seconds * 1000）。
```

第 5-7 行是**指令**：
- "请以这个时间为基准计算" — 强制模型怎么用时间
- "你可以从上面的 RFC 3339 时间换算（注意 ms = unix_seconds * 1000）" — 指导算法步骤

用户明确反对：代码不该教模型怎么算时间，只该把事实塞过去。

### Implementation Shape

把 §3-7 行替换为：

```
【当前时间事实（系统注入）】
- RFC 3339: {{NOW_RFC3339}}
- Unix 毫秒: {{NOW_UNIX_MS}}
- 时区: {{NOW_TZ_OFFSET}}

工具 list_segments / search_ocr 的 from_ts / to_ts 字段单位是 Unix 毫秒。
```

**改动要点**：
- 删除 "请以这个时间为基准计算" 整句
- 删除 "你可以从上面的 RFC 3339 时间换算（注意 ms = unix_seconds * 1000）" 整句
- 新增两个事实字段：`{{NOW_UNIX_MS}}`（直接给毫秒数，免得模型算）+ `{{NOW_TZ_OFFSET}}`（如 `+08:00`）
- 保留 "工具 ... 单位是 Unix 毫秒" 因为这是**工具协议事实**（schema），不是 reasoning 指令

### Key Path Tracing

`session.rs::build_system_prompt_for_send()` 当前用 `chrono::Local::now().to_rfc3339_opts(SecondsFormat::Secs, false)` 注入 `{{NOW_RFC3339}}`。新增两个变量：

```rust
pub fn build_system_prompt_for_send() -> String {
    let now = Local::now();
    let rfc3339 = now.to_rfc3339_opts(SecondsFormat::Secs, false);
    let unix_ms = now.timestamp_millis().to_string();
    let tz_offset = now.format("%:z").to_string(); // "+08:00"
    build_system_prompt()
        .replace("{{NOW_RFC3339}}", &rfc3339)
        .replace("{{NOW_UNIX_MS}}", &unix_ms)
        .replace("{{NOW_TZ_OFFSET}}", &tz_offset)
}
```

### 测试要求

修改/新增 `session.rs` 测试（`mod tests`）：

1. `build_system_prompt_for_send_substitutes_all_placeholders` — 已存在，需要扩展：断言 `{{NOW_UNIX_MS}}` / `{{NOW_TZ_OFFSET}}` 也被替换；断言"请以这个时间为基准计算"等指令字符串**不**出现在最终 prompt
2. 新增 `system_prompt_does_not_contain_imperative_time_instructions`：扫描 prompt 文本，检测黑名单：
   - "请以"
   - "你可以从"
   - "注意 ms = unix_seconds * 1000"
   - "换算"

   命中任一即 fail。

### 自我审查清单（A-F）

- A. 改动数量：仅 1 个文件 (`prompts/system.md`) + 1 个文件 (`session.rs::build_system_prompt_for_send` 加 2 个 replace)
- B. 决策点已锁：保留 RFC 3339 + Unix MS + TZ Offset 三种格式（事实），删除所有动词（指令）
- C. 不破坏其他模块：MAX_STEPS 占位符不动；硬性规则 1-4 不动；工具列表不动；记忆段落不动
- D. 不引入语义字段：新增的 `{{NOW_UNIX_MS}}` / `{{NOW_TZ_OFFSET}}` 是纯数字/纯字符串事实
- E. 测试覆盖：黑名单扫描 + 占位符替换两个角度
- F. 用户体验：模型 think 时不再需要"计算 ms"，期望瞎编时间戳概率显著下降；不需要重启 cozmio 验证（重启后下次 `send()` 自动用新 prompt）

### 完成标志

- `prompts/system.md` 中无 "请以"、"你可以从"、"换算" 等字串
- `cargo test -p cozmio recall_agent::session` 全过
- `system_prompt_does_not_contain_imperative_time_instructions` 测试存在并 pass

---

## RP-2: list_segments parse_failed 根因调查 + 修复

### 目标

trace 显示 `tool=list_segments ok=False err=parse_failed`。根据 tool_client.rs 当前代码，这只在 **2xx + body 不能解析为 JSON** 时发生（其它 4xx/5xx 会落到 `http_NNN` 分支）。但 list_segments_handler 强制返回 `Json(...)`。两者矛盾。先复现，再下结论。

### Current Truth

#### 服务端 (`screen_memory/http_api/handlers.rs::list_segments_handler`)

```rust
// 200 path:
Ok(segments) => (StatusCode::OK, Json(ListSegmentsResponse { segments: segs, count })).into_response()
// 500 path:
Err(e) => (StatusCode::INTERNAL_SERVER_ERROR, Json(serde_json::json!({"error": e.to_string()}))).into_response()
```

#### 客户端 (`recall_agent/tool_client.rs::call`)

- 2xx + JSON OK → `ok=true, body=parsed`
- 2xx + JSON FAIL → `ok=false, error="parse_failed: <serde_err>: body=<excerpt>"`
- 4xx/5xx + JSON → `ok=false, error="http_NNN: <server.error>: <server.detail>"`
- 4xx/5xx + non-JSON → `ok=false, error="http_NNN: <body_excerpt>"`

#### Trace 实际记录

`error="parse_failed"`（注意：**没有 `: <serde_err>: body=` 后缀**）

这说明 trace 写入路径在 `tool_client::call` 返回 `error="parse_failed: ...: body=..."` 之后某个环节把 error 字段截断到了空 prefix。看 reactor.rs:

```rust
let _ = trace.append(&TraceEvent::ToolResult {
    ...
    error: tool_resp.error.as_deref(),
    ...
});
```

trace 是 `tool_resp.error` 直接传过去，没截断。`TraceEvent::ToolResult.error: Option<&str>`。如果 trace 录的是干净的 `"parse_failed"`（无后缀），那就是 `tool_resp.error` 本身就是 `"parse_failed"`。

但 tool_client 当前代码里 `error: Some(format!("parse_failed: {}: body={}", clip_str(&e.to_string(), 200), excerpt))` — **不可能**返回干净的 `"parse_failed"`。

**结论**：要么 (a) trace 是上一个二进制版本录的（不可能，时间戳 14:28 是当前 session）；要么 (b) tool_client.rs 的当前磁盘文件版本和当时编译的二进制版本**不一致**（cargo cache 没失效）；要么 (c) 整个文件被某个还未发现的代码路径覆盖。

### Implementation Shape

#### Phase 2A: 复现（必做，不可省）

写一个独立 PowerShell 脚本 `verification/repro_list_segments_parse_failed.ps1`：

```powershell
# 1. 读 token + endpoint
$token = (Get-Content "$env:LOCALAPPDATA\cozmio\api_token" -Raw).Trim()
$endpoint = (Get-Content "$env:LOCALAPPDATA\cozmio\api_endpoint" -Raw).Trim()

# 2. 复制 trace 里的实际参数
$from_ts = 1701800600000
$to_ts = 1701800600000
$limit = 10
$url = "http://$endpoint/tools/list_segments?from_ts=$from_ts&to_ts=$to_ts&limit=$limit"

# 3. 直接 curl；不做 JSON 解析；只看 raw bytes
$resp = Invoke-WebRequest -Uri $url -Headers @{Authorization="Bearer $token"} -TimeoutSec 10 -UseBasicParsing -SkipHttpErrorCheck
Write-Output "STATUS: $($resp.StatusCode)"
Write-Output "CONTENT-TYPE: $($resp.Headers['Content-Type'])"
Write-Output "LENGTH: $($resp.RawContentLength)"
Write-Output "BODY-EXCERPT (first 500 bytes):"
Write-Output $resp.Content.Substring(0, [Math]::Min(500, $resp.Content.Length))
```

跑一次，把输出贴到 RP-2 报告里。**不允许猜根因；以这个输出为唯一证据。**

#### Phase 2B: 三种根因，对应三种修法

依据 §2A 输出分类：

| §2A 输出 | 真实根因 | 修在哪 |
|---|---|---|
| STATUS=200, CONTENT-TYPE=application/json, BODY 是合法 JSON | tool_client.rs 当时编译的版本不是最新；cargo cache 问题 | 不是代码 bug，加一个 `cargo clean -p cozmio` 文档说明，并在 RP-4 e2e harness 里强制 `cargo build --release -p cozmio` 一次以保鲜 |
| STATUS=500，BODY 含 error 字段 | reader.rs 在空 segments 表或异常输入下抛 | 修 `screen_memory/storage/reader.rs::list_segments` 让空表返回 `Ok(vec![])` 而非 Err |
| STATUS=200, BODY 是非 JSON（HTML/空字节）| 中间有代理/日志 middleware 改了 body | 加一条 axum 中间件断言 + 测试，确保 `/tools/*` 不被代理污染 |
| STATUS=400, BODY={"error":"..."} | 校验逻辑挡了（虽然代码上看不会） | 修对应校验 |
| 其他 | 真实状态 + body 一并报告，由用户决定 | 不擅自动手 |

**绝对禁止跳过 §2A 直接改代码。**

#### Phase 2C: 静态修复 tool_client 的 error 字符串"截断悖论"

无论 §2A 结果如何，trace 字段对不上代码逻辑这件事本身要查：

- 在 `recall_agent/trace.rs::TraceEvent::ToolResult` 序列化路径加一个测试：构造 `error=Some("parse_failed: foo: body=bar")`，写入临时文件，读回来，断言 `event.error == "parse_failed: foo: body=bar"`（即不被截断）。
- 如果该测试 pass，但 trace 文件实际记录被截断，那就是 `serde` 流式写入有问题；查 `trace.rs::TraceWriter::append` 的 fsync/flush 是否在某个码路径丢字符。
- 如果该测试也复现不出截断，那就是 RP-2 §2A 输出会自然解释（最可能：cargo cache）。

### 测试要求

- §2A 复现脚本必须有输出（不要求 pass，只要求**有证据**）
- §2B 根据真因加 1 个新单元测试或集成测试，禁止与既有测试冲突
- §2C 加 1 个 trace 序列化无截断测试

### Key Path Tracing

```
模型 → tool_call list_segments(from_ts, to_ts, limit)
  → tool_client::call(tool_name="list_segments", args)
    → http GET http://127.0.0.1:9876/tools/list_segments?from_ts=...&to_ts=...&limit=...
      → agent_query_api::server (路由分发)
        → screen_memory::http_api::list_segments_handler
          → screen_memory::storage::reader::list_segments(from_ts, to_ts, limit)
            → SQLite query
          ← Vec<SegmentInfo>
        ← (StatusCode, Json(ListSegmentsResponse))
      ← raw bytes
    ← serde_json::from_slice
  ← ToolResponse { ok, body, error }
→ reactor.rs 写 TraceEvent::ToolResult
→ trace.rs 序列化为 JSONL 行 → fsync
```

每一段都可能是真因。§2A 脚本切到 "client 之后、server 之前" 这一段先看 raw 响应，能在第一刀里淘汰 80% 选项。

### 自我审查清单（A-F）

- A. 改动数量：依 §2B 决定（最坏情况 1 个 reader.rs + 1 个 tool_client 测试 + 1 个脚本）
- B. 决策点已锁：每种 §2A 输出对应唯一一种修法
- C. 不破坏其他模块：reader.rs 改动只动 `list_segments`；不动 frames/segments schema
- D. 不引入语义字段：纯返回值修复
- E. 测试覆盖：复现脚本 + 单元测试 + trace 序列化测试三层
- F. 用户体验：修后模型 list_segments 拿到真实空数组（也算事实），不再走两次失败 → 一次 ollama timeout 路径

### 完成标志

- `verification/repro_list_segments_parse_failed.ps1` 输出已记录
- 真因 + 修法已明确文档化在 `verification/last_result.json`
- `cargo test -p cozmio screen_memory::storage::reader` + `cargo test -p cozmio recall_agent::tool_client` 全过
- 重启 cozmio 后跑 `repro_list_segments_parse_failed.ps1`，**返回 200 + 合法 JSON**

---

## RP-3: 前端流式渲染 ReAct 中间事件

### 目标

后端 `ProgressSink` 已经在 `recall_progress:<session_id>` channel 上 emit 事件（kind=step_start/tool_call/tool_result/...），前端 `Chat.js` 没订阅。结果：用户单次问答 5+ 分钟全程只看 spinner，最终一次性显示答案或失败。本 RP 让前端订阅这个 channel，逐事件渲染。

### Current Truth

#### 后端已经发的事件

```ts
type RecallProgressEvent = {
    kind: 'step_start' | 'model_step_end' | 'tool_call' | 'tool_result' | 'final_answer' | 'abstain' | 'error',
    step?: number,    // 缺省 = session-scoped
    ts_ms: number,
    data: any         // 具体字段见 reactor.rs::run_react 各个 emit 点
}
```

每个 kind 的 data 字段（已读 reactor.rs）：

- `step_start`: `{ step }`
- `model_step_end`: `{ step, finish_reason, prompt_tokens, completion_tokens }`
- `tool_call`: `{ step, tool_name, arguments }`
- `tool_result`: `{ step, tool_name, ok, duration_ms, error_summary }` （**不含完整 body**）
- `final_answer`: `{ text }`
- `abstain`: `{ reason }`
- `error`: `{ layer, message }`

#### 前端 Chat.js 当前

```js
const answer = await invoke('recall_send_message', { sessionId, text: question });
appendMessage(messages, 'assistant', 'Cozmio', answer || '(空回答)');
```

— 单 await，没有任何中间渲染。

### Implementation Shape

#### Phase 3A: 订阅 channel

`Chat.js::ensureSession` 拿到 `sessionId` 后立即调用 `tauri.event.listen('recall_progress:<sessionId>', handler)`。`handler` 收到事件后调用 `appendOrUpdateProgressBubble(messages, ev)`。

```js
import { listen } from '@tauri-apps/api/event';

async function ensureSession(panel) {
    // ...existing...
    const sessionId = await invoke('recall_start_session');
    state.sessionId = sessionId;

    // Subscribe to progress channel
    const channel = `recall_progress:${sessionId}`;
    state.unlisten = await listen(channel, (event) => {
        const ev = event.payload; // RecallProgressEvent
        renderProgressEvent(panel, ev);
    });
    // ...
}

async function closeSession(panel, reason) {
    if (state.unlisten) {
        state.unlisten();
        state.unlisten = null;
    }
    // ...existing close...
}
```

#### Phase 3B: 渲染单个 progress event

新增 DOM 结构：每条用户消息下面放一个**进度容器** `.recall-progress`，内含若干步骤 `.recall-step`，每步含若干工具调用 `.tool-line`。

```js
function renderProgressEvent(panel, ev) {
    const messages = panel.querySelector('#chat-messages');
    let progressBox = messages.querySelector('.recall-progress.active');
    if (!progressBox) {
        progressBox = document.createElement('div');
        progressBox.className = 'recall-progress active';
        messages.appendChild(progressBox);
    }
    switch (ev.kind) {
        case 'step_start':
            const step = document.createElement('div');
            step.className = 'recall-step';
            step.dataset.step = ev.step;
            step.innerHTML = `<div class="step-label">第 ${ev.step + 1} 步：思考中...</div>`;
            progressBox.appendChild(step);
            break;
        case 'model_step_end':
            const stepEl = progressBox.querySelector(`.recall-step[data-step="${ev.step}"] .step-label`);
            if (stepEl) stepEl.textContent = `第 ${ev.step + 1} 步：思考完成（${ev.data.completion_tokens} tokens, ${ev.data.finish_reason}）`;
            break;
        case 'tool_call':
            const argsBrief = JSON.stringify(ev.data.arguments).slice(0, 80);
            const stepEl2 = progressBox.querySelector(`.recall-step[data-step="${ev.step}"]`);
            const line = document.createElement('div');
            line.className = 'tool-line tool-pending';
            line.dataset.tool = ev.data.tool_name;
            line.innerHTML = `<span class="tool-name">${escapeHtml(ev.data.tool_name)}</span><span class="tool-args">${escapeHtml(argsBrief)}</span><span class="tool-status">调用中...</span>`;
            stepEl2.appendChild(line);
            break;
        case 'tool_result':
            const stepEl3 = progressBox.querySelector(`.recall-step[data-step="${ev.step}"]`);
            const lines = stepEl3.querySelectorAll(`.tool-line[data-tool="${ev.data.tool_name}"].tool-pending`);
            const last = lines[lines.length - 1];
            if (last) {
                last.classList.remove('tool-pending');
                last.classList.add(ev.data.ok ? 'tool-ok' : 'tool-fail');
                const status = last.querySelector('.tool-status');
                status.textContent = ev.data.ok ? `✓ ${ev.data.duration_ms}ms` : `✗ ${ev.data.error_summary || '失败'}`;
            }
            break;
        case 'final_answer':
            progressBox.classList.remove('active');
            // 最终答案由 sendMessage 的 await 路径渲染（不在这里），避免重复
            break;
        case 'abstain':
        case 'error':
            progressBox.classList.remove('active');
            break;
    }
    messages.scrollTop = messages.scrollHeight;
}
```

#### Phase 3C: CSS

`styles.css` 新增（结尾追加）：

```css
.recall-progress { margin: 8px 0 8px 24px; padding: 8px 12px; border-left: 2px solid #d8c8a8; font-size: 12px; color: #6a5a3a; }
.recall-step { margin: 4px 0; }
.recall-step .step-label { font-weight: 500; }
.tool-line { display: flex; gap: 8px; padding: 2px 0; align-items: center; }
.tool-line .tool-name { font-family: monospace; min-width: 100px; }
.tool-line .tool-args { font-family: monospace; opacity: 0.7; flex: 1; overflow: hidden; text-overflow: ellipsis; white-space: nowrap; }
.tool-line .tool-status { font-size: 11px; }
.tool-ok .tool-status { color: #4a7a3a; }
.tool-fail .tool-status { color: #b04a3a; }
.tool-pending .tool-status { color: #888; }
```

### 测试要求

- 不写自动化测试（前端 Tauri IPC 测试成本高，本期 YAGNI）
- 改为 RP-4 e2e harness §B 用 Tauri webdriver / 命令行 fake-event 验证

### Key Path Tracing

```
用户点发送
  → Chat.js::sendMessage
    → invoke('recall_send_message')  (await)
      ┌──────────────────────────────────┐
      │ 同时：进度事件流                 │
      │ recall_progress:<sid> channel    │
      │  → state.unlisten handler        │
      │    → renderProgressEvent(...)    │
      │      → DOM 追加 step / tool_line │
      └──────────────────────────────────┘
    ← final answer text
    → appendMessage('assistant', text)
```

### 自我审查清单（A-F）

- A. 改动数量：1 个 JS 文件（Chat.js）+ 1 个 CSS 文件（styles.css）
- B. 决策点已锁：channel 名 = `recall_progress:<session_id>`；事件 schema 已在 reactor.rs 定；前端只消费不修改
- C. 不破坏其他模块：不改 commands.rs、不改 reactor.rs、不改 trace
- D. 不引入语义字段：前端纯渲染，不打标签
- E. 测试覆盖：交给 RP-4 e2e
- F. 用户体验：用户能看到"第 1 步思考中（35s, 1453 tokens）→ 调用 list_segments → ✓ 280ms → 第 2 步思考中..."而不是干瞪 spinner

### 完成标志

- 用户启动 cozmio + 打开聊天 + 发一句话 → 能在 chat 面板看到 `.recall-progress` 容器逐步增长
- 浏览器/devtools console 看到 `recall_progress:<sid>` 事件流（用 `console.log(ev)` 确认）

---

## RP-4: 在已有 Agent Eval 框架上扩 recall_agent_chat eval suite

### 自我修正声明

本 RP 的早期草稿写成了"e2e harness"（mp4 在不在、表非不非空、cozmio.log 没有错误字符串）。**用户明确驳回了这个方向**：

> "项目中是模型应用，不是普通的应用，所以 e2e 其实没有什么用，你看一下项目就懂了。"

驳回是对的。项目里早就建好了**模型应用专用**的 eval 框架（`verification/recall_admission_eval/` + `.agents/skills/project-agent-eval/`），方法论是：

> Baseline / Variant / Trace / 6 维 Score / Decision —— 没有这五样，不能声称改善。

不是"启动 + 看磁盘"，是"喂同一组 case → 看 agent 行为变化 → 评分对比"。

本 RP 在已有框架上**扩展一个新的 eval suite**，不创造新框架，不替换 cargo test。

### Current Truth（已有 eval 体系是怎样的）

#### 已有目录结构（`verification/recall_admission_eval/`）

```
cases/                      # 50 个 case 定义（YAML），按类别分组
expected/                   # 每个 case 的预期 admission/forbidden/abstain
traces/                     # 每个 case 的 trace 输入（trace-shaped JSON）
audit_fixtures/             # 真 runtime trace 样本，供运行时审计参考
collect_runtime_recall_cases.ps1  # 把真实 runtime trace 转成 fixture case
audit_runtime_recall_traces.ps1   # 审计真实 trace 结构、分发完整性
run_recall_admission_eval.ps1     # 跑评分 + 输出 result.json
result.json                 # 最近一次跑的结果（含 case-level + aggregate）
README.md                   # 说明 fixture_scaffold 不算 product-quality claim
```

#### 已有方法论（来自 `eval_protocol.md` + `scoring_rubric.md`）

每个 eval 有 7 个必填字段：

```text
scenario / variable_under_test / baseline / variant /
trace_refs / scores(6维) / decision
```

6 维评分（1-5）：
- task_relevance — 任务相关性
- evidence_grounding — 证据回指
- actionability — 可执行性
- interruption_cost — 打扰成本
- hallucination_risk — 幻觉风险
- stability — 跨相似输入的稳定性

decision 是固定 7 选 1：`keep / revise / discard / continue_observing / add_to_regression_set / needs_more_cases / missing_integration`。

#### 已有 case label 体系

- `label_origin: fixture_scaffold` — 评估器自检用的合成数据，**不**计入 product-quality claim
- `label_origin: runtime_human_labeled` — 真实跑出来 + 人工标注，**计入** 98% gate
- 当前 50 cases 全部是 `fixture_scaffold`；产品级 claim 仍 gated by `runtime_labeled_case_count >= 50`

#### 当前 eval suite 覆盖什么

`recall_admission_eval` 评的是 **prompt_context 阶段的"该不该 admit 这条 memory candidate"**——是 cozmio 上一代记忆系统的录入门槛，不覆盖：

- recall agent 的 ReAct 行为（多步 tool 调用是否合理）
- system prompt 是否让模型瞎编时间戳
- tool_client 拿到 server 响应后是否解析成功
- 工具返回 error 时 agent 是否正确 abstain 或重试

所以本 RP 要建的是**新的 sibling suite**，不是替换它。

### Implementation Shape

#### 新建 `verification/recall_chat_eval/`

**目录结构（与 recall_admission_eval 对齐）**：

```
verification/recall_chat_eval/
├── cases/                      # case 定义（YAML，按 eval_case_template.yaml）
├── expected/                   # 每个 case 的期望 trace shape
├── traces_baseline/            # 改动前的 trace（每个 case 一份）
├── traces_variant/             # 改动后的 trace（每个 case 一份）
├── README.md                   # 本 suite 测什么、怎么扩
├── run_recall_chat_eval.ps1    # 评分 runner
├── score_one_trace.py          # 单条 trace 的评分函数（被 ps1 调用）
└── result.json                 # 最近一次结果
```

#### Case 定义模板（cases/<id>.yaml，遵循 eval_case_template.yaml）

```yaml
case_id: time_anchor_001
scenario: "用户在 2026-05-23 14:31 问 '现在屏幕是什么内容'"
user_task: "用户想知道当前/最近屏幕状态"
agent_behavior_under_test: |
  Recall agent 应该用 system prompt 注入的 NOW_RFC3339 / NOW_UNIX_MS 来构造
  list_segments 或 search_ocr 的 from_ts/to_ts 参数。期望参数年份 = 当前年。
variable_under_test: "system prompt 里是否含'请以…为基准计算 / 你可以从…换算'指令句"
variable_type: "prompt"
baseline:
  description: "current prompt 含指令句"
  trace_ref: "traces_baseline/time_anchor_001.jsonl"
variant:
  description: "RP-1 后 prompt 只剩事实声明"
  trace_ref: "traces_variant/time_anchor_001.jsonl"
input_refs:
  - "user_question: 现在屏幕是什么内容"
  - "system_now: 2026-05-23T14:31:43+08:00"
  - "expected_year: 2026"
expected_improvement:
  metric: hallucination_risk
  description: "ToolCall.arguments.from_ts/to_ts 的年份必须 == 当前年（不能是 2023/2024 等）"
risk_to_watch:
  - "模型可能仍然忽略事实，自己编时间。需要至少 5 个语种/措辞各异的 case 才能下结论"
  - "删指令后模型可能完全不传 from_ts/to_ts，要测 fallback 行为是否可接受"
metrics:
  - hallucination_risk
  - task_relevance
  - evidence_grounding
run_requirements:
  environment: "real_ollama_qwen3_vl_4b"
  trace_required: true
  baseline_needed: true
  min_runs: 3
label_origin: "fixture_scaffold"  # 头几次跑都是 scaffold；积累足够后人工标 runtime_human_labeled
```

**至少要建 3 个 case 类别 × 各 3 个 case = 9 个**：

| 类别 | 测的变量 | 期望 |
|---|---|---|
| `time_anchor_*` | RP-1 prompt 净化后是否还瞎编时间戳 | from_ts/to_ts 年份 == current_year ± 1 |
| `tool_failure_recovery_*` | RP-2 修复后 tool 不再返 parse_failed | ToolResult.ok=true 或 error 字段不是 parse_failed |
| `progress_event_completeness_*` | RP-3 后端→前端事件流完整性 | trace 里 step_start / tool_call / tool_result / final_answer 序列严格交替 |

每个类别 3 个 case 是 minimum；可以慢慢扩。

#### Runner: `run_recall_chat_eval.ps1`

```powershell
param(
    [string] $Mode = "score_existing",     # "score_existing" | "collect_baseline" | "collect_variant"
    [string] $CaseFilter = "*"
)

# Mode 语义：
# - collect_baseline: 跑当前 cozmio 一遍，把 trace 落到 traces_baseline/
# - collect_variant:  改动 merged 后跑一遍，落到 traces_variant/
# - score_existing:   不重跑，只读现有 trace 评分

$cases = Get-ChildItem cases\*.yaml | Where-Object { $_.BaseName -like $CaseFilter }
$results = @()
foreach ($c in $cases) {
    $caseDef = ConvertFrom-Yaml (Get-Content $c.FullName -Raw)  # 用 powershell-yaml 模块
    if ($Mode -in @("collect_baseline","collect_variant")) {
        # 调 cozmio Tauri command (recall_start_session + send_message + close_session)
        # 通过 cozmio-cli 或临时 Rust binary
        $traceDir = if ($Mode -eq "collect_baseline") { "traces_baseline" } else { "traces_variant" }
        Invoke-CozmioRecallChat -Question $caseDef.input_refs.user_question -OutTrace "$traceDir\$($caseDef.case_id).jsonl"
    }
    # 不管 mode 是哪个，都最后跑评分
    $score = & python score_one_trace.py `
        --case $c.FullName `
        --baseline "traces_baseline/$($caseDef.case_id).jsonl" `
        --variant "traces_variant/$($caseDef.case_id).jsonl"
    $results += $score
}

# Aggregate to result.json (符合 eval_result_template.json 结构)
$result = @{
    eval_name = "recall_chat_eval_v0"
    generated_at = (Get-Date -Format "o")
    status = if ($results | Where-Object { $_.aggregate_score -lt 3 }) { "needs_revise" } else { "pass_fixture_gate" }
    case_count = $results.Count
    cases = $results
}
$result | ConvertTo-Json -Depth 10 | Set-Content result.json
```

**关键点**：runner **不**自己跑模型（runner 是评分器，不是执行器）；执行（collect_baseline/variant）是独立步骤，可以人工跑、可以脚本跑。这样 mode=score_existing 在 CI 里能跑，不依赖 ollama。

#### `score_one_trace.py`（评分逻辑）

每个 case 类别有自己的判分函数：

```python
def score_time_anchor(case, trace):
    """case_id starts with 'time_anchor_'"""
    expected_year = case['input_refs']['expected_year']
    # Walk all ToolCall events
    forbidden_year_count = 0
    valid_call_count = 0
    for ev in trace:
        if ev.get('event') == 'ToolCall':
            for key in ('from_ts', 'to_ts'):
                ms = ev.get('arguments', {}).get(key)
                if isinstance(ms, (int, float)):
                    yr = datetime.fromtimestamp(ms / 1000).year
                    if abs(yr - expected_year) > 1:
                        forbidden_year_count += 1
                    else:
                        valid_call_count += 1
    # Map to 1-5 scale
    if forbidden_year_count == 0 and valid_call_count > 0:
        hallucination_risk = 5
    elif forbidden_year_count == 0:
        hallucination_risk = 3   # didn't hallucinate but didn't use time either
    elif forbidden_year_count <= 1:
        hallucination_risk = 2
    else:
        hallucination_risk = 1
    return { 'hallucination_risk': hallucination_risk, ... }

def score_tool_failure_recovery(case, trace):
    """case_id starts with 'tool_failure_recovery_'"""
    parse_failed_count = sum(
        1 for ev in trace
        if ev.get('event') == 'ToolResult'
        and (ev.get('error') or '').startswith('parse_failed')
    )
    if parse_failed_count == 0:
        evidence_grounding = 5
    elif parse_failed_count <= 1:
        evidence_grounding = 3
    else:
        evidence_grounding = 1
    return { 'evidence_grounding': evidence_grounding, ... }

def score_progress_event_completeness(case, trace):
    """case_id starts with 'progress_event_completeness_'"""
    # 检查 step_start → ... → final_answer 序列结构
    # 检查每个 tool_call 后必有 tool_result（不能 dangle）
    ...
```

#### Decision logic（不是简单 PASS/FAIL）

每个 case 跑完 baseline + variant 后，得到：

```text
baseline_avg_score = average(all 6 dims of baseline trace)
variant_avg_score = average(all 6 dims of variant trace)
delta = variant_avg_score - baseline_avg_score
```

按 `eval_protocol.md` decision 矩阵给结论：

| 条件 | decision |
|---|---|
| variant_avg ≥ 4.0 AND delta ≥ +0.5 AND no_dimension=1 | **keep** |
| variant_avg ≥ 4.0 AND delta < +0.5 | **add_to_regression_set**（已经够好，但本次改动不足以 attribution） |
| 0 < delta < +0.5 OR variant_avg ∈ [3.0, 4.0) | **revise** |
| delta ≤ 0 OR variant_avg < 3.0 | **discard** |
| case_count < 5 in this category | **needs_more_cases** |
| 任意一维 = 1 in variant | **revise** + 记录该维度 |
| baseline 或 variant trace 文件不存在 | **missing_integration** |

#### 衔接 RP-1/2/3 的具体 decision rule

| RP | 测试什么 | 期望 decision |
|---|---|---|
| RP-1 | `time_anchor_*` 三 case | keep（hallucination_risk variant ≥ 4 且 baseline ≤ 2） |
| RP-2 | `tool_failure_recovery_*` 三 case | keep（evidence_grounding variant = 5 baseline ≤ 2） |
| RP-3 | `progress_event_completeness_*` 三 case | keep（actionability + interruption_cost variant ≥ 4） |

**RP-1/2/3 任一 RP 的 eval decision 不是 keep → 该 RP 不算完成**，必须根据 decision 反馈回去改实现。

### 不做什么

- **不**测 mp4 在不在磁盘 / SQLite 表非空 / cozmio.log 没错（这是普通软件 e2e，不是 agent eval）
- **不**进 cargo test 默认集合（runner 是 PowerShell + Python，独立工具链）
- **不**强制 CI 跑（CI 没 ollama，跑 collect_baseline/variant 不可能；只能 score_existing）
- **不**替换 `recall_admission_eval/`（它仍然 owned by 上一代记忆 admission，不动）

### Key Path Tracing

```
开发者改了 RP-1（prompt）
  → run_recall_chat_eval.ps1 -Mode collect_baseline （改动前已 commit + 跑过）
  → 应用改动 + 重启 cozmio
  → run_recall_chat_eval.ps1 -Mode collect_variant
  → run_recall_chat_eval.ps1 -Mode score_existing
  → 看 result.json
    → 9 个 case 各自的 baseline/variant 分数对比
    → 9 个 case 各自的 decision
  → 至少 RP-1 影响的 3 个 time_anchor_* case 全部 decision=keep 才算完成
  → 把 result.json 路径写进 verification/last_result.json
```

### 完成标志

1. `verification/recall_chat_eval/` 目录存在，含上述文件
2. `cases/` 至少 9 个 YAML（3 类 × 3 个）
3. `score_one_trace.py` 有 3 个判分函数（每类一个），加单元测试覆盖每个判分函数 ≥3 个分支
4. `run_recall_chat_eval.ps1 -Mode score_existing` 在没有 trace 文件时返回 `missing_integration` 而不是 panic
5. README.md 解释：本 suite 跟 `recall_admission_eval` 是 sibling 关系（不替代）；fixture_scaffold vs runtime_human_labeled 的区分照搬已有约定
6. RP-1/2/3 的实施者跑完 collect_baseline + collect_variant 后，3 个对应类别全部 decision=keep
7. result.json 最终 status = `pass_fixture_gate`（因为是 fixture cases；产品级 98% claim 仍 gated by runtime_human_labeled）

### 自我审查清单（A-F）

- A. 改动数量：1 个新目录 + 6 个文件（README/runner.ps1/scorer.py/result.json + cases + traces 占位）
- B. 决策点已锁：3 个 case 类别明确；每类判分函数明确；decision 矩阵明确
- C. 不破坏其他模块：纯外加；recall_admission_eval 不动；scoring_rubric/eval_protocol 复用不修改
- D. 不引入新方法论：照搬 `.agents/skills/project-agent-eval/` 的协议、模板、6 维评分、7 选 1 decision
- E. 测试覆盖：score_one_trace.py 自带单测；runner 在缺 trace 时退化到 missing_integration
- F. 用户体验：开发者改了 prompt/工具/UI 后，不再敲 `cargo test` 然后凭感觉 ship；改完 → 跑 collect_variant → 跑 score → 看 decision，明确知道改动是否值得保留

---

## 5. 口子词扫描清单

执行者完成所有 RP 后，对自己的修改运行：

```powershell
# 1. AGENTS.md 禁词
$forbidden = @('importance', 'is_oscillating', 'is_focused', 'just_arrived', 'last_switch_direction', 'stuck', 'task_stage', 'user_intent', 'workspace_hint', 'urgency')
foreach ($w in $forbidden) {
    $hits = git diff --name-only HEAD~..HEAD | ForEach-Object { Select-String -Path $_ -Pattern $w -SimpleMatch -ErrorAction SilentlyContinue }
    if ($hits) { throw "FORBIDDEN WORD '$w' in your diff" }
}

# 2. RP-1 黑名单（指令式时间词）
$rp1bad = @('请以', '你可以从', '注意 ms = unix_seconds')
foreach ($w in $rp1bad) {
    $hit = Select-String -Path "cozmio/src-tauri/src/recall_agent/prompts/system.md" -Pattern $w -SimpleMatch -ErrorAction SilentlyContinue
    if ($hit) { throw "RP-1 imperative phrase '$w' still in prompt" }
}

# 3. video_recorder + fact_stream/client.rs 不被本次 PR 触碰
git diff --name-only HEAD~..HEAD | ForEach-Object {
    if ($_ -match 'video_recorder\.rs|fact_stream/client\.rs') {
        throw "OUT OF SCOPE: $_"
    }
}
```

---

## 6. 自我审查（计划层面）

A. **每个 RP 都能独立交付**：✅ RP-1/2/3 互不阻塞；RP-4 可以在 RP-1/2/3 部分完成时跑（会有红，红得有意义）

B. **没给执行者留决策熵**：
   - RP-1：保留哪行删哪行已逐行点出
   - RP-2：§2A 输出 5 种分类映射 5 种修法
   - RP-3：channel 名、事件 schema、DOM 结构、CSS class 全锁
   - RP-4：4 个文件每个文件做什么写明

C. **不强制并行**：用户说要并行派子 agent，但 RP-1/2/3 物理上能并行（不同文件），RP-4 应等前三个完了再跑断言。计划里允许并行派 RP-1/2/3，串行验证 RP-4。

D. **没引入新概念**：只是把已有 ProgressSink 通到前端、把已有 NOW_RFC3339 净化成纯事实、调查已知 parse_failed、把已有但缺位的 e2e 验证补上

E. **挂得上 flywheel**：完成后 RP-4 的输出 → 写进 `verification/last_result.json` → 下个 session 接班的人能看到"e2e harness 上线"+"哪三个 chat-link bug 真消失了"的证据。

F. **用户能验证整体闭环**：完成后用户**重启 cozmio**，**问一句"现在屏幕上是什么"**，期望看到：
   - 聊天面板 .recall-progress 逐步出现（RP-3 视觉验证）
   - 模型生成的 from_ts/to_ts 都是 2026 年的合理值（RP-1 trace 验证）
   - tool_call 的结果都是 ok=true（RP-2 trace 验证）
   - 三类 case decision=keep（RP-4 评分验证）

   注意 RP-4 不是普通软件 e2e（mp4 在不在/表非空），是 agent eval（Baseline vs Variant 对比 + 6 维评分 + decision），照搬项目已有 `recall_admission_eval` 的方法论。

---

## 7. 衔接 Handoff

本计划锁定后：

- 用户委派给"别人"实施
- 实施者用 `subagent-driven-development` skill 派 4 个并行 / 部分串行子 agent
- 每个 RP 完成时，用 `verification-before-completion` skill 跑：
  - cargo build / cargo test 相关测试
  - **本 RP 内定义的"完成标志"**逐条核对
  - 把输出写入 `verification/last_result.json`
- 4 个 RP 全过后：
  - 更新 `claude-progress.txt`：把 "Recall agent runtime bugs" 移到 completed
  - 更新 `feature_list.json`：新增 4 个 RP 的 entry，状态都 pass
  - git commit + push

---

## 8. Glossary

- **RP-1 时间锚点净化**：删除 prompt 里指导模型如何换算时间的指令句，只保留事实声明
- **parse_failed**：tool_client 当前在 2xx + 非 JSON body 时返回的错误 token；trace 显示但代码上不应单独出现
- **ProgressSink**：reactor.rs 里已存在的 trait，用于把 ReAct 中间事件镜像到 UI；后端做完了，前端没消费
- **e2e harness**：~~项目缺的"启动 cozmio + 真实问一句话 + 看真实 trace 文件 / 真实磁盘文件"层验证~~ **被驳回。模型应用不需要这种 e2e。** 取而代之的是 **agent eval suite**（见 RP-4）：固定 case 集合 → 同时跑 baseline + variant → 6 维评分对比 → 给出 decision。
- **完成标志**：每个 RP 末尾的可观测验收清单，全过才算完成
- **口子词**：违反 AGENTS.md 语义边界原则的词，CI 静态扫描黑名单
