# 逼进可用 — Runtime 验证 + bench bin 修复 + 主链路绿灯

Date: 2026-05-24
Status: Locked (Tier 2)
Type: Bugfix + Runtime verification harness
Owner: 接手者（不是计划作者）
Time budget: 2-3 hours wall clock

---

## 0. 这个文档是什么

把"项目逼进可用状态"这个主线问题打到一个 **decision-complete 可执行规格**。

锁完后唯一的出路是执行 + 验证。本计划被派给 1 个或多个子 agent 执行；执行者 **不允许** 自己加新主线、不允许扩 OCR 范围（OCR 已有别人在做）、不允许写新 spec、不允许删 B 类历史代码。

---

## 1. 主线问题（不要忘）

> Cozmio 屏幕记忆主线已经走完 4 份 spec（fact_stream / screen_memory / recall_agent / memory_curator），磁盘上 lib 264 / bin 622 测试全过，但**用户机器上没跑通过**：
> - chat 一问就 5 分钟超时（已知 3 个独立 bug，磁盘上已修，没实机验证）
> - bench 二进制 cargo build 直接失败 6 个错误（RP-2 治）
> - config.json 自动迁移 120→600 没确认过（TASK 9 闭环）
>
> 这一轮要回答的唯一问题：**桌面端启动后，用户问一句话能正常拿到答案，bench / capture-probe 两条测试线都能跑得起来**。

**严格不要做的事**：
- 不修 OCR（用户明说"已经有人在做"）
- 不删 B 类历史代码（autonomy / decision_queue / shadow_mode 等死文件不动）
- 不开屏幕记忆主线的新方向 spec（"Persistent Workspace 入口"等真正修完再说）
- 不改 prompt / 不改 tool 协议 / 不改任何 schema
- 不引入新依赖

---

## 2. 必读文件（按顺序）

1. `d:\C_Projects\Agent\cozmio\AGENTS.md` — 项目铁律 + **语义边界原则**
2. `d:\C_Projects\Agent\cozmio\claude-progress.txt` — 多轮已完成项；本计划基于 "RP-1/2/3 磁盘修复完成、待实机验证" 这个起点
3. `d:\C_Projects\Agent\cozmio\verification\last_result.json` — 上一轮 deploy_downloads_api 的成功记录（参考格式）
4. `d:\C_Projects\Agent\cozmio\docs\superpowers\plans\2026-05-23-recall-agent-bugfix-and-eval-harness-plan.md` — 上一轮 RP-1/2/3 的完整规格（已落盘已修，待验证）
5. `d:\C_Projects\Agent\cozmio\docs\superpowers\handoffs\2026-05-23-screen-memory-end-to-end-handoff.md` — 上一轮端到端验证任务清单（capture-probe + bench compare 流程）
6. `d:\C_Projects\Agent\cozmio\cozmio\src-tauri\src\bin\bench.rs` — 编译失败的 bin（RP-2 改这个）
7. `d:\C_Projects\Agent\cozmio\cozmio\src-tauri\src\config.rs` — `Config::load() ensure_timeout_floor()` migration（TASK 9 验证对象）
8. `d:\C_Projects\Agent\cozmio\cozmio\src-tauri\src\recall_agent\tool_client.rs` — list_segments / grep_memory parse_failed 的客户端（已修，验证对象）
9. `d:\C_Projects\Agent\cozmio\cozmio\src-tauri\src\components\Chat.js` — 进度通道订阅（已修，验证对象）

---

## 3. Flywheel Bootstrap

flywheel 状态完整，无需 bootstrap：
- `claude-progress.txt` 1562 行 ✓
- `feature_list.json` ✓
- `verification/last_result.json` ✓（上次为 deploy_downloads_api，本计划完成时会被替换为 runtime_verification）

---

## 4. Current Truth（基于真实代码 + 真实编译输出，不是猜的）

### 4.1 bench.rs 编译失败（已经跑了 `cargo build -p cozmio --bin bench`，原始错误如下）

```
error[E0432]: unresolved imports `crate::run_one`, `crate::AskResult`,
                                  `crate::EvalError`, `crate::EvalResult`
  --> src-tauri\src\bin\bench.rs:29:13

error[E0601]: `main` function not found in crate `bench`
  --> src-tauri\src\bin\bench.rs:1557:2

error[E0282]: type annotations needed   (×4 处)
  --> src-tauri\src\bin\bench.rs:896:9   (let resp = ...)
  --> src-tauri\src\bin\bench.rs:914:8   (if hits.is_empty())
  --> src-tauri\src\bin\bench.rs:1006:9  (let v = ...)
  --> src-tauri\src\bin\bench.rs:1039:22 (.filter_map(|s| ...))

error: could not compile `cozmio` (bin "bench") due to 6 previous errors
```

读 `bench.rs:1-30`：bench.rs 顶部有 `use crate::{run_one, AskResult, EvalError, EvalResult};`——但 bench.rs **是独立 bin**（在 `src/bin/`），crate root 是 bench.rs 自己，不是 cozmio lib。所以这个 use 拉的符号一定来自其他 bin（推测原本是 `cozmio-eval` 的一部分被切出来）或者从未存在过。**根因**：bench.rs 跟 cozmio-eval 有共享代码但被 cargo 当成两个独立 crate 编译，共享代码不能直接 `use crate::*`。

### 4.2 list_segments / grep_memory parse_failed 是 cargo cache 问题，不是协议问题

读 `tool_client.rs:148-187`（已经修过的代码）：

```rust
let raw_bytes = resp.bytes().await.unwrap_or_default();
let parsed: Result<serde_json::Value, serde_json::Error> =
    serde_json::from_slice(&raw_bytes);
if is_success {
    match parsed {
        Ok(body) => return ToolResponse { ok: true, body, ... },
        Err(e) => {
            let excerpt = body_excerpt(&raw_bytes, 500);
            let err_msg = format!("parse_failed: {}: body={}", clip_str(...), excerpt);
            return ToolResponse {
                ok: false,
                body: json!({"error": "parse_failed", "raw_body": excerpt}),
                error: Some(err_msg),
                ...
            };
        }
    }
}
```

读 `memory_curator/http_handlers.rs:55-80`：grep_memory_handler 返回 `Json(GrepMemoryResponse { hits, count })`——一定是合法 JSON，client 不可能 parse_failed。

读 `agent_query_api/server.rs:78-90`：grep_memory / read_memory / read_trace 三条路由都已注册到 axum router。

**结论**：trace 里看到的 `parse_failed` 必然是**桌面端跑的旧二进制版本**——磁盘上的源码已经不会产生这种错误。RP-1 实机验证只要重新构建 + 重启就足够。如果重启后仍 parse_failed，那才是真新 bug。

### 4.3 Chat.js 进度通道订阅已经写好

读 `Chat.js:46, 172, 181-189`：

```javascript
state.unlistenProgress = await tauriEvent.listen(
    `recall_progress:${sessionId}`,
    (event) => handleProgress(panel, event.payload)
);
```

已经订阅，已经渲染。**验证对象**：用户实机看到 chat 面板里逐步出现 step/tool 而不是干瞪 spinner。

### 4.4 Config migration 已落地，待实机触发

读 `config.rs:135-160`：`Config::load()` 调 `ensure_timeout_floor()`，把 `model_timeout_secs < 300` 抬到默认 600 并 `save()` 回 `~/.cozmio/config.json`。

**验证对象**：用户当前 `~/.cozmio/config.json` 里 `model_timeout_secs` 应该是 120（旧值）。重启桌面端后应该自动变成 600 并落盘。

### 4.5 capture-probe 已经在 SKILL 里被锁为 sibling 测试

`recall-agent-bench/SKILL.md` 已经更新（上一轮 RP-4 done）。本计划只**用** capture-probe，不改它。

---

## 5. RP 列表

| RP | 名称 | 文件触及 | 估时 | 依赖 |
|---|---|---|---|---|
| RP-1 | TASK 9 实机闭环 — 重启桌面端 + 验证 config.json 迁移 + chat 一问一答 | 仅文档 + 启动桌面端 | 30min | 无 |
| RP-2 | 修复 `bench.rs` 编译失败（6 错误归零）| `cozmio/src-tauri/src/bin/bench.rs` | 1h | 无 |
| RP-3 | 实机跑 bench + capture-probe + 写 baseline | `verification/runtime_verification_2026-05-24/` | 1h | RP-1 + RP-2 完成 |

**RP-1 / RP-2 互不阻塞，可并行**。RP-3 串行做（要前两个的产物）。

---

## RP-1: TASK 9 实机闭环 — 重启桌面端 + 验证 chat 真能用

### 目标

把磁盘上已经修好的三件事（model_call_coordinator 优先级 / config.json migration / system prompt 时间锚点 / list_segments parse_failed / Chat.js 进度通道订阅）在用户机器上**触发一次**，让代码路径产生新的可观察证据。

这是 systematic-debugging 的 Iron Law：**用户体感是事实，代码行为是假设；修复后同一路径必须产生新可观察证据**。

### Current Truth

读 `claude-progress.txt:Memory call coordinator Critical priority` 段：lib 264 / bin 622 测试全过，但用户没启动过桌面端确认 config.json 自动迁移 + chat 不再超时。

读 `claude-progress.txt:Recall Agent Bugfix + E2E Harness COMPLETE` 段：RP-1/2/3 磁盘修复全部 commit，但 "rebuild binary to pick up improved tool_client error messages; run e2e scripts on live machine; visual-check progress events in chat panel" 仍是 next session handoff。

### Implementation Shape

**这个 RP 完全不动代码**。只是按下面顺序跑命令、记录证据。

#### Step 1: 关掉旧桌面端，确保下一次启动是新二进制

```powershell
# 看是否有 cozmio 进程
Get-Process | Where-Object { $_.Name -like "cozmio" } | Select-Object Name, Id, StartTime

# 如果有，杀掉
Stop-Process -Name cozmio -Force -ErrorAction SilentlyContinue
Start-Sleep -Seconds 2
```

#### Step 2: 备份当前 config.json，记录"迁移前"事实

```powershell
$cfgPath = "$env:LOCALAPPDATA\cozmio\config.json"
if (Test-Path $cfgPath) {
    Copy-Item $cfgPath "$cfgPath.before-migration-$(Get-Date -Format yyyyMMdd-HHmmss).bak"
    $before = Get-Content $cfgPath -Raw | ConvertFrom-Json
    Write-Output "BEFORE: model_timeout_secs=$($before.model_timeout_secs), text_model_timeout_secs=$($before.text_model_timeout_secs)"
} else {
    Write-Output "BEFORE: config.json absent (first-run path will be exercised)"
}
```

记录输出。期望"BEFORE"行显示旧值（120 / 30）或不存在。

#### Step 3: 构建 + 启动桌面端

```powershell
cd D:\C_Projects\Agent\cozmio\cozmio\src-tauri
# 编译——必须看到 "Finished" 才往下走
cargo build --bin cozmio
```

**预期**：`Finished` 字样。如果失败，**停止本 RP** 并把完整错误贴回报告里——这意味着主线 bin 都编不过，比 bench 失败严重得多。

启动（需要 Tauri webview 起来）：

```powershell
# Background process — 这条命令会持续运行直到用户关闭桌面端
npx tauri dev
```

子 agent 用 `control_pwsh_process action=start` 启动这条命令，然后等 30 秒让 supervisor / Curator 都跑起来。

#### Step 4: 验证 config.json 自动迁移（5 秒内）

```powershell
Start-Sleep -Seconds 5
$after = Get-Content "$env:LOCALAPPDATA\cozmio\config.json" -Raw | ConvertFrom-Json
Write-Output "AFTER: model_timeout_secs=$($after.model_timeout_secs), text_model_timeout_secs=$($after.text_model_timeout_secs)"
```

**期望**：`model_timeout_secs >= 600`，`text_model_timeout_secs >= 600`。

**如果不是 600**：迁移没触发——这是新 bug，停止本 RP，记录 BEFORE/AFTER + cozmio.log 末尾 200 行回报告。

#### Step 5: 测一句简单 chat（用户视角的 happy-path）

打开桌面端聊天面板（如果 webview 起来了）。问一句：

> "现在屏幕是什么内容"

**预期 4 件事同时发生**（这是修复的全部证据）：

1. **不再 5 分钟干瞪 spinner** — chat 面板里出现"第 1 步：思考中..."，然后 "调用 list_segments" 行
2. **list_segments 不再返回 parse_failed** — tool 行变绿色 ✓ 而不是 ✗
3. **list_segments 参数年份正常** — trace 文件里 `arguments.from_ts` 不再是 1701* (2023年)
4. **agent 给出文字答案** — 不是空字符串、不是 "(空回答)"

#### Step 6: 抓 trace 证据落盘

```powershell
$today = Get-Date -Format "yyyy-MM-dd"
$traceDir = "$env:LOCALAPPDATA\cozmio\recall_agent\traces\$today"
$latestTrace = Get-ChildItem $traceDir -Filter *.jsonl | Sort-Object LastWriteTime -Descending | Select-Object -First 1
Write-Output "TRACE FILE: $($latestTrace.FullName)"
Get-Content $latestTrace.FullName | Out-File "D:\C_Projects\Agent\cozmio\verification\runtime_verification_2026-05-24\chat_trace_first_run.jsonl" -Encoding UTF8
```

把 trace 复制到 verification 目录留证据。

### 完成标志

把下面这段填好提交：

```
# RP-1 实机闭环报告

config.json BEFORE: <model_timeout_secs=?, text_model_timeout_secs=?>
config.json AFTER:  <model_timeout_secs=?, text_model_timeout_secs=?>
config 迁移触发:    YES / NO

chat 测试问题:      "现在屏幕是什么内容"
chat 总耗时:        <X 秒>
chat 收到答案:      YES / NO（不是空字符串、不是"(空回答)"）

trace 文件:         verification/runtime_verification_2026-05-24/chat_trace_first_run.jsonl
trace 中 ToolCall 个数:        <N>
trace 中 ToolResult.ok=true 个数:  <N>
trace 中 ToolResult.ok=false 个数: <N>
trace 中 from_ts/to_ts 出现年份: <Set, e.g. {2026}>
trace 中 finish_reason 列表:    <Set, e.g. {stop, tool_calls}>
trace 中是否含 parse_failed:    YES / NO
trace 中是否含 1701*/2023 时间戳: YES / NO

进度事件 UI 渲染:   YES / NO（看到了 .recall-progress 容器逐步增长）

整体结论:          PASS / FAIL
```

**PASS 判定**：
- config 迁移触发 = YES
- chat 收到答案 = YES
- trace 中是否含 parse_failed = NO
- trace 中是否含 1701/2023 时间戳 = NO
- 进度事件 UI 渲染 = YES

任一不满足 = FAIL，记录证据回报告，**不要试图修代码**。

### Key Path Tracing

```
用户启动桌面端
  → Tauri main.rs setup()
    → Config::load()
      └─ ensure_timeout_floor() ← 触发迁移，写回 config.json
    → 启动 main_loop（Low/skip 优先级）
    → 启动 Curator（Low/skip 优先级）
    → 启动 fact_stream + screen_memory supervisor
    → 启动 agent_query_api HTTP server
  → 用户打开 chat panel
    → invoke recall_start_session
      → RecallSession::new() → ollama health check → return session_id
    → tauriEvent.listen(`recall_progress:${sessionId}`)
      └─ Chat.js handleProgress 已就绪
  → 用户输入 "现在屏幕是什么内容"
    → invoke recall_send_message(question)
      → RecallSession::send()
        → build_system_prompt_for_send() ← 注入 NOW_RFC3339 + NOW_UNIX_MS + NOW_TZ_OFFSET（事实，无指令）
        → run_react()
          ← 每步 emit RecallProgressEvent → AppHandleSink → frontend
          → tool_call list_segments(from_ts=2026..., to_ts=2026...)
            → tool_client::call → http GET /tools/list_segments
              → list_segments_handler → 200 + JSON
            ← parsed body, ok=true
          → tool_call ... 重复
          → final_answer
        ← AgentResponse(text)
      ← String
    ← String → appendMessage('assistant', text)
```

### 自我审查清单（A-F）

- A. 改动数量：**0 文件改动**。纯 runtime 验证。
- B. 决策点已锁：每个 step 的 expected outcome 都给死，不允许执行者自己判断"这样算不算 PASS"
- C. 不破坏其它模块：完全不改代码
- D. 不引入语义字段：纯证据收集
- E. 测试覆盖：Step 4 / Step 5 / Step 6 三层证据，缺一不可
- F. 用户体验：跑完后用户拿到桌面端能正常 chat 的事实

### 失败兜底

如果 Step 5 chat 拿不到答案（出现以下任一）：

| 失败现象 | 看哪 |
|---|---|
| chat 仍 5 分钟干瞪 spinner | cozmio.log 找 `model coordinator` 关键字、搜 `Critical` / `Low` / `acquire` |
| trace 中仍 parse_failed | `tool_client.rs` 在编译产物里是否真是新版（运行 `cargo clean -p cozmio && cargo build --bin cozmio`） |
| trace 中仍 1701/2023 时间戳 | 读 `prompts/system.md` 确认指令句已删 + 读 `session.rs::build_system_prompt_for_send` 确认占位符替换 |
| 进度事件 UI 不渲染 | DevTools console 找 `recall_progress` 关键字，看 listen 是否成功 |

---

## RP-2: 修复 `bench.rs` 编译失败

### 目标

让 `cargo build -p cozmio --bin bench` 退出 0，不引入新功能、不改 bench 测什么。

### Current Truth

#### 6 个错误（cargo 真实输出，不是猜的）

```
error[E0432]: unresolved imports `crate::run_one`, `crate::AskResult`,
                                  `crate::EvalError`, `crate::EvalResult`
  --> src-tauri\src\bin\bench.rs:29:13
     use crate::{run_one, AskResult, EvalError, EvalResult};

error[E0601]: `main` function not found in crate `bench`
  --> src-tauri\src\bin\bench.rs:1557:2

error[E0282]: type annotations needed (×4)
  --> 896:9   let resp = match http.get_json(&path) { ... }
  --> 914:8   if hits.is_empty()
  --> 1006:9  let v = match http.get_json(&path) { ... }
  --> 1039:22 .filter_map(|s| s.get("timestamp").and_then(Value::as_i64))
```

#### 文件结构关键事实

读 `bench.rs:1-30`：

```rust
//! Benchmark suite — produces an experiment-grade report card.
...
use crate::{run_one, AskResult, EvalError, EvalResult};
```

bench.rs 是 `src/bin/bench.rs`——独立 bin crate，crate root **就是它自己**。`use crate::*` 拉的符号必须在 bench.rs 里定义；磁盘上不存在。

读 `Cargo.toml [bin]` 段（执行者首先要确认）：bench 是被 `[[bin]] name = "bench" path = "src/bin/bench.rs"` 注册的。它跟 `cozmio-eval`（或 `capture_probe` 等其他 bin）共享 cozmio lib，但 lib 不导出 `run_one / AskResult / EvalError / EvalResult` 这些符号——这些应该是其他 bin（推测是 `cozmio-eval`）的私有符号。

#### 96.* / 1006:* / 1039:* 处的 type annotation 错误

读 bench.rs 这几行：`let resp = match http.get_json(&path) { ... }`。`http.get_json()` 返回类型推断不出。结合 E0432 的 4 个 unresolved import 看，这是因为 `run_one / AskResult / EvalError / EvalResult` 都缺，以致 `http.get_json` 的具体类型也定义不出。**修好 E0432 后这些会自动消失**——因为这几个 type annotation 错误是 E0432 的级联失败。

### Implementation Shape

#### 决策（已锁）：方案 B —— 把 `bench.rs` 改成自包含独立 bin

**为什么不是方案 A（"把符号搬到 cozmio lib 里 export"）**：
- 方案 A 会让 `run_one / AskResult / EvalError / EvalResult` 这种**测试评分专用类型**进入产品 lib，污染 lib API surface
- bench / cozmio-eval / capture_probe 都是工具 bin，逻辑应该自包含
- AGENTS.md 没有 bin 共享类型必须走 lib 的强制约定

**方案 B 的最小改动**：

1. 在 `bench.rs` 顶部（line 25 左右，紧跟现有 `use` 之后）就地定义这 4 个符号——它们一定来自 `cozmio-eval` 或者类似 bin，**复制定义过来**。子 agent 用 `grep_search` 在 `src/bin/**` 找它们的真正定义来源：

```powershell
# 子 agent 自己跑：
rg -n "fn run_one" cozmio/src-tauri/src/bin/
rg -n "struct AskResult" cozmio/src-tauri/src/bin/
rg -n "(struct|enum) EvalError" cozmio/src-tauri/src/bin/
rg -n "(struct|enum) EvalResult" cozmio/src-tauri/src/bin/
```

找到后**复制定义到 bench.rs**（不要 use；bin 之间不能 use）。

2. 把 `use crate::{run_one, AskResult, EvalError, EvalResult};` **删除**。

3. 在 bench.rs 的 line 1557 后（文件末尾）加一个 `fn main()`：

```rust
fn main() {
    // bench bin 实际入口。命令行参数从 std::env::args() 取。
    // 真实 bench 流程在 run_bench() 函数里——main() 只做参数解析 + 调用。
    let args: Vec<String> = std::env::args().collect();
    match run_bench(&args) {
        Ok(()) => std::process::exit(0),
        Err(e) => {
            eprintln!("bench failed: {}", e);
            std::process::exit(1);
        }
    }
}
```

`run_bench` 应该是 bench.rs 已有的 entry——子 agent 在 bench.rs 里搜 `fn run_bench` / `pub fn run` / 顶层函数列表确认实际入口名，然后接进 main。如果找不到，去 cozmio-eval bin 看 `cozmio-eval bench` 子命令的入口函数怎么写的，复用同一调用约定。

4. **type annotation 修复**：定义 `run_one / AskResult / EvalError / EvalResult` 后这 4 个 E0282 应该自动消失。如果还有，看具体错误位置：
   - `let resp = match http.get_json(&path) { ... }` → `http.get_json(&path)` 应该返回 `Result<serde_json::Value, _>`，明确写 `let resp: serde_json::Value = ...` 或类型声明
   - `.filter_map(|s| s.get("timestamp")...)` → 给闭包参数加类型 `|s: &serde_json::Value|`

#### 不允许做的事

- **不重写 bench.rs 的判分逻辑** — 任何 `score_*` 函数都不动
- **不改 bench 的 case 套件** — `suite.default.json` 不动
- **不引入 cozmio_eval 依赖** — bins 之间不互相 use
- **不删 lib 里任何符号** — 即使现在没人用

### 测试要求

```powershell
cd D:\C_Projects\Agent\cozmio\cozmio\src-tauri

# 必须 0 错误
cargo build -p cozmio --bin bench 2>&1 | Select-Object -Last 30

# 干跑一次（不实际跑 ollama）— 至少 main 能进入
cargo run -p cozmio --bin bench -- --help 2>&1 | Select-Object -First 20
# 或
cargo run -p cozmio --bin bench -- list 2>&1 | Select-Object -First 20
```

如果 bench 没有 --help / list 子命令，子 agent 找出最浅的"入口能跑通"路径——比如查 case 数：`cargo run -p cozmio --bin bench -- count-cases`，或就裸跑 `cargo run --bin bench` 看它的默认行为。

**不要求 bench 真的跑完**——只要求 `main` 能进入、参数解析不 panic。**真实跑由 RP-3 做**。

### Key Path Tracing

```
cargo build -p cozmio --bin bench
  → rustc src/bin/bench.rs (作为独立 crate)
    → use crate::* 解析
      └─ run_one / AskResult / EvalError / EvalResult: 必须在 bench.rs 内定义
    → fn main() 必须存在
    → http.get_json() 返回类型: serde_json::Value（带类型 annotation）
  → 输出 target/debug/bench.exe
```

### 完成标志

- `cargo build -p cozmio --bin bench` 退出 0（warnings 允许）
- `cargo run -p cozmio --bin bench -- --help`（或最简单的子命令）能跑出至少 1 行 stdout 不 panic

### 自我审查清单（A-F）

- A. 改动数量：**仅 1 个文件**（bench.rs）；改动 ≤ 100 行（4 个类型 import 替换为定义 + 1 个 main 函数 + 4 个 type annotation 修复）
- B. 决策点已锁：方案 B（自包含），不动 lib API
- C. 不破坏其它模块：lib / 其它 bin / capture-probe 全部不动；bench 的判分逻辑、case 套件不动
- D. 不引入语义字段：纯编译错误修复
- E. 测试覆盖：build 0 错误 + main 能进入两层
- F. 用户体验：bench 重新可用，下游 RP-3 可以跑 baseline

---

## RP-3: 实机跑 bench + capture-probe + 写 baseline

### 目标

RP-1 / RP-2 完成后，桌面端 chat 能用 + bench 能编。本 RP **跑** 这两条测试线，把"屏幕记忆主线在用户机器上活了"这件事变成磁盘上的 baseline 文件。

### Current Truth

读 `claude-progress.txt: Capture Probe Data Layer Lock COMPLETE` 段：上一轮 capture-probe 已经跑出 4 PASS + 1 SKIP 的 baseline，落在 `verification/probes/capture_probe_baseline.json`。本 RP 重新跑一次（确认 RP-1 重启后数据采集层仍然活着）+ 跑 bench（这次用 RP-2 修好的 bin）。

读 `claude-progress.txt: Screen Memory E2E Verification PARTIAL_PASS` 段：上一轮 bench 跑分是 81.5%，evidence_grounding / tool_call_correctness 仍 FAIL，info_retention 因 cozmio 被杀也 FAIL。本 RP **不要求** bench 分数提升——只要求**bench 真的跑完不 crash**，分数贴回报告作为新基线。

### Implementation Shape

#### Step 1: 关掉桌面端，让 bench / capture-probe 接管

```powershell
Stop-Process -Name cozmio -Force -ErrorAction SilentlyContinue
Start-Sleep -Seconds 3
```

#### Step 2: 跑 capture-probe（90 秒）

```powershell
cd D:\C_Projects\Agent\cozmio\cozmio\src-tauri
cargo run --release --bin cozmio-eval -- capture-probe --secs 90 `
    --out D:\C_Projects\Agent\cozmio\verification\runtime_verification_2026-05-24\capture_probe.json
```

**预期**：跟上一轮 baseline 一致——4 PASS + 1 SKIP（window_events_writing = SKIP，其它 4 维 PASS）。

**注意 OCR 维度的特殊性**：用户明说"OCR 已经有别人在做"。本计划**不要求** ocr_progress = PASS，但要把它的当前状态（PASS / WARN / SKIP / FAIL）记录到报告里——这是给做 OCR 那条线的人留的证据。

#### Step 3: 跑 bench

```powershell
cargo run --release --bin bench
# 或者 bench 接受参数的话:
cargo run --release --bin bench -- --suite default
```

bench 的具体命令行子 agent 在 RP-2 完成时已经摸清楚了。

**等 25-30 分钟**。bench 完成后会自动落盘到 `verification\bench_runs\<UTC-ts>\`。

#### Step 4: 写 baseline 报告

落盘到 `D:\C_Projects\Agent\cozmio\verification\runtime_verification_2026-05-24\baseline_report.md`：

```markdown
# Cozmio 主链路实机 baseline — 2026-05-24

## RP-1 chat 实机
- config 迁移: <YES/NO>
- chat 收到答案: <YES/NO>
- chat 总耗时: <X 秒>
- trace 文件: <path>
- 进度事件 UI 渲染: <YES/NO>

## RP-2 bench 编译
- cargo build --bin bench: <PASS/FAIL>
- main 入口: <PASS/FAIL>

## RP-3 capture-probe（90s）
- frames_growing:        <PASS/WARN/FAIL>
- segments_writing:      <PASS/WARN/FAIL>
- window_events_writing: <SKIP/PASS/WARN/FAIL>
- ocr_progress:          <SKIP/PASS/WARN/FAIL> （注：OCR 由独立线在做，本计划不修）
- mp4_decodable:         <PASS/WARN/FAIL>
- overall:               <PASS/FAIL>

## RP-3 bench
- run dir: <verification/bench_runs/<ts>>
- overall_pass_rate: <X%>
- completion_rate: <X%>
- latency_p50_ms: <ms>
- latency_p95_ms: <ms>
- 跟上一轮（2026-05-23T10-31-06Z）对比:
  - tool_call_correctness:  <prev> → <curr>
  - evidence_grounding:     <prev> → <curr>
  - time_anchor:            <prev> → <curr>
  - abstain_correctness:    <prev> → <curr>
  - tool_failure:           <prev> → <curr>
  - trace_integrity:        <prev> → <curr>
  - ocr_accuracy:           <prev> → <curr>
  - info_retention:         <prev> → <curr>

## 结论一句话

主链路（屏幕记忆采集 + recall agent chat + 测试体系）在用户机器上 **可用 / 仍有阻塞**。
下一步建议: <最多两句话>
```

#### Step 5: 更新 verification/last_result.json

把上一轮 `deploy_downloads_api_github_releases` 的结果**保留**（参考 `last_result.json` 现有结构），**追加** runtime_verification 段：

```json
{
  "eval_name": "runtime_verification_2026-05-24",
  "generated_at": "2026-05-24T<HH:MM>:00Z",
  "status": "<pass | partial_pass | fail>",
  "scope": "TASK 9 实机闭环 + bench 编译修复 + capture-probe + bench baseline",
  "supersedes": "deploy_downloads_api_github_releases (2026-05-23T20:18:00) — that prior result is preserved in claude-progress.txt and remains valid for downloads API",
  "rp_summary": {
    "rp_1_chat_runtime": "<结果>",
    "rp_2_bench_compile": "<结果>",
    "rp_3_baseline_run": "<结果>"
  },
  "files_touched": [
    "<RP-2 改的 bench.rs>"
  ],
  "verification_artifacts": [
    "verification/runtime_verification_2026-05-24/capture_probe.json",
    "verification/runtime_verification_2026-05-24/baseline_report.md",
    "verification/runtime_verification_2026-05-24/chat_trace_first_run.jsonl",
    "verification/bench_runs/<new-ts>/"
  ]
}
```

#### Step 6: 更新 claude-progress.txt + feature_list.json

`claude-progress.txt` 头部 `Current focus` 加一段 "Runtime verification 2026-05-24 ..." 概括本计划的产出。

`feature_list.json` 加一个新条目：

```json
{
  "id": "RUNTIME-VERIFICATION-2026-05-24",
  "title": "屏幕记忆主链路实机 baseline + bench bin 编译修复",
  "type": "model_output_validated",
  "status": "<pass | partial_pass>",
  "verification_script": "powershell -ExecutionPolicy Bypass -File verification/runtime_verification_2026-05-24/run_all.ps1",
  "last_verification": {
    "status": "<...>",
    "timestamp": "2026-05-24",
    "summary": "<3 RP 各自结论>"
  },
  "notes": "RP-1: chat 实机；RP-2: bench bin；RP-3: capture-probe + bench baseline。OCR 维度由独立线推进，本条目不覆盖。"
}
```

### 测试要求

不需要新自动化测试——本 RP 自己**就是**测试。但要确认：

- Step 2 输出的 JSON 格式合法
- Step 3 bench run dir 真存在且 `report.md` 真有内容
- Step 4 baseline_report.md 字段完整

### Key Path Tracing

```
RP-3
  → 关闭桌面端（让出 agent_query_api 端口）
  → cargo run capture-probe --secs 90
    → 启动 supervisor + writer_thread
    → 90s 采集
    → flush_on_shutdown (graceful_shutdown ffmpeg)
    → 5 维 verdict → JSON 落盘
  → cargo run bench
    → 加载 suite.default.json
    → 对每个 case 跑 recall agent → 收集 trace → 8 维评分
    → report.json + report.md + cases.jsonl + traces/ 落盘
  → 写 baseline_report.md
  → 更新 last_result.json + claude-progress.txt + feature_list.json
```

### 完成标志

- `verification/runtime_verification_2026-05-24/capture_probe.json` 落盘且 overall != null
- `verification/runtime_verification_2026-05-24/baseline_report.md` 字段填全
- `verification/bench_runs/<new-ts>/report.md` 存在
- `verification/last_result.json` 含新段且语法合法
- `claude-progress.txt` + `feature_list.json` 都更新

### 自我审查清单（A-F）

- A. 改动数量：5 个 verification 文件（无代码改动）
- B. 决策点已锁：每步命令都给死，pass/fail 阈值在 baseline_report 模板里写死
- C. 不破坏其它模块：纯跑测 + 写报告
- D. 不引入语义字段
- E. 测试覆盖：本 RP 自己就是测试
- F. 用户体验：跑完后用户拿到一份"主链路 5/24 实机 baseline"作为下次回归对照

---

## 6. 落地顺序

```
RP-1 ─┐
RP-2 ─┘── 可并行（不冲突，互不阻塞）
        └── RP-3（依赖 RP-1 chat 真能用 + RP-2 bench 真能编）
```

执行者可以并行派 RP-1 + RP-2 两个子 agent；RP-3 串行做。

**单会话执行建议**：用 `subagent-driven-development` skill 派 2 个并行 + 1 个串行的子 agent。每个 RP 完工时用 `verification-before-completion` skill 跑各自的"完成标志"。

---

## 7. Risk → Detection 映射

| 风险 | 何时暴露 | Detection 在哪 |
|---|---|---|
| RP-1 重启后 chat 仍 5 分钟超时 | Step 5 chat 不返回答案 | RP-1 失败兜底表 → 看 cozmio.log model coordinator 关键字 |
| RP-1 config.json 迁移没触发 | Step 4 AFTER model_timeout_secs 仍 120 | 立刻终止 RP；启动顺序问题（main.rs setup 没调 Config::load 而是 load_from_path） |
| RP-1 list_segments 仍 parse_failed | Step 6 trace 含 parse_failed 字符串 | `cargo clean -p cozmio && cargo build --bin cozmio` 重做；如果还有，是真新 bug |
| RP-1 模型仍瞎编 2023 时间戳 | trace from_ts/to_ts 出现 1701* | system.md 或 build_system_prompt_for_send 没正确部署 |
| RP-2 找不到 run_one / AskResult 定义 | grep 0 命中 | 它们曾经存在但被删了；执行者按 cozmio-eval 现存的等价函数仿写 |
| RP-2 type annotation 错误 E0282 修不掉 | 还有 4 个错误 | E0432 修了之后通常自动消失；如果不消失，按错误位置加显式类型声明 |
| RP-3 bench 跑 30 分钟不结束 | timeout | bench 默认有 case 数限制；用 `--cases 3` 之类先跑 3 个验证流程 |
| RP-3 capture-probe ocr_progress = FAIL | OCR 维度仍 FAIL | **预期可能**——OCR 在独立线推进，本计划不修 |
| RP-3 bench overall_pass_rate 下降 | 跟上一轮对比 | **不阻塞** — 本计划不要求分数提升，只要求"能跑完" |

---

## 8. 口子词扫描清单

执行者完成所有 RP 后跑：

```powershell
# AGENTS.md 禁词（确认 RP-2 改动没引入语义字段）
cd D:\C_Projects\Agent\cozmio
$forbidden = @('importance', 'is_oscillating', 'is_focused', 'just_arrived',
               'last_switch_direction', 'stuck', 'task_stage', 'user_intent',
               'workspace_hint', 'urgency')
$diffFiles = git diff --name-only HEAD
foreach ($w in $forbidden) {
    foreach ($f in $diffFiles) {
        if (Test-Path $f) {
            $hits = Select-String -Path $f -Pattern $w -SimpleMatch -ErrorAction SilentlyContinue
            if ($hits) { Write-Error "FORBIDDEN WORD '$w' in $f"; exit 1 }
        }
    }
}
Write-Output "OK: no forbidden words"

# Scope 出格保护（RP-2 只允许动 bench.rs）
foreach ($f in $diffFiles) {
    if ($f -notmatch '^(cozmio/src-tauri/src/bin/bench\.rs|verification/runtime_verification_2026-05-24/|claude-progress\.txt|feature_list\.json|verification/last_result\.json|docs/superpowers/plans/2026-05-24-)') {
        Write-Error "OUT OF SCOPE: $f"
        exit 1
    }
}
Write-Output "OK: scope clean"
```

---

## 9. 自我审查（计划层面 A-F）

- A. **每个 RP 可独立交付**：✅ RP-1 是纯 runtime 验证；RP-2 是单文件编译修复；RP-3 是跑测脚本。三个之间唯一依赖：RP-3 依赖 RP-1（要 chat 真能用产出 trace）+ RP-2（要 bench 能编）
- B. **没给执行者留决策熵**：每个 RP 都明确了文件:行 + 命令 + expected outcome + 失败兜底
- C. **不强制并行**：RP-1 + RP-2 可并行（不同对象），RP-3 必须等
- D. **不改 spec 既有概念**：4 份屏幕记忆 spec 都不动；recall_agent / memory_curator / fact_stream / screen_memory 协议不动
- E. **挂得上 flywheel**：RP-3 直接更新 `claude-progress.txt` + `feature_list.json` + `verification/last_result.json`
- F. **用户验证整体闭环**：RP-3 baseline_report.md 一份就是用户拿到的"主链路 5/24 活了"凭证

---

## 10. Done Criteria（全部满足才算完）

- [ ] RP-1 报告填好（10 个字段都有 YES/NO/数值）+ chat_trace_first_run.jsonl 落盘
- [ ] RP-1 整体结论 = PASS
- [ ] RP-2 `cargo build -p cozmio --bin bench` 退出 0
- [ ] RP-2 bench main 能进入（最简子命令不 panic）
- [ ] RP-3 `verification/runtime_verification_2026-05-24/capture_probe.json` 落盘
- [ ] RP-3 `verification/runtime_verification_2026-05-24/baseline_report.md` 字段填全
- [ ] RP-3 `verification/bench_runs/<new-ts>/report.md` 存在
- [ ] RP-3 `verification/last_result.json` 已追加 runtime_verification 段
- [ ] RP-3 `claude-progress.txt` + `feature_list.json` 都更新
- [ ] §8 口子词扫描通过
- [ ] git status 干净（仅本计划列出的文件改动）

---

## 11. Out of Scope（明确不做的事）

**本计划不做的事**：

- **不修 OCR**——已有别人在做（用户明令）
- **不删 B 类历史代码**（autonomy.rs / decision_queue.rs / shadow_mode.rs / scene_packet.rs / experience_recorder.rs / ledger.rs / memory_layers.rs / memory_protocol.rs / memory_compaction.rs / memory_consolidation/ / daily_dream.rs / context_admission.rs / context_compiler.rs / prompt_context/ / trace_ledger.rs / claude_code_observer/ / distill_commands/ / executor.rs / popup_tool.rs / 等）—— 这是**单独决策**，不在"逼进可用"范围
- **不开新 spec**（"Persistent Workspace 入口" / "恢复现场卡片" 等等）—— 主链路修完之前不谈入口形态
- **不改 prompt** —— RP-1 净化已经在上一轮完成
- **不改 schema** —— 任何 SQL / JSON / trace event schema 不变
- **不引入新依赖** —— Cargo.toml 不动
- **不 force-push / 不 reset --hard** —— 本计划只 add + commit
- **不优化 bench 跑分** —— 本计划只要求 bench 能跑完，不要求 evidence_grounding 等维度从 FAIL 变 PASS（那是后续独立计划）
- **不改 capture-probe 5 维阈值** —— 上一轮 baseline 已锁，本计划只是重测
- **不动 web/ 前端** —— 跟主链路无关
- **不部署到 cozmio.net** —— 本计划纯本地

---

## 12. Glossary

- **TASK 9 闭环**：上一轮 model_call_coordinator Critical 优先级 + config.json 自动迁移到 600s 这条修复，磁盘 OK 但用户机器没验证过
- **RP-1/2/3 (上一轮)**：`docs/superpowers/plans/2026-05-23-recall-agent-bugfix-and-eval-harness-plan.md` 里的 prompt 净化 / parse_failed 复现 / 进度事件订阅，磁盘 OK 待实机验证
- **bench**：`cargo run --bin bench`，跑 case 套件出 8 维评分（本计划要让它能编 + 能跑）
- **capture-probe**：`cargo run --bin cozmio-eval -- capture-probe`，跑 90 秒 headless 采集 + 5 维报告
- **B 类历史代码**：autonomy / decision_queue / shadow_mode 等 60+ 个早期探索遗留模块，跟屏幕记忆主线无关——本计划**不动**
- **headless 测试**：不开 Tauri webview / 不启动 desktop app，纯 CLI binary 跑

---

## 13. Tier 锁定

本计划是 **Tier 2（锁定计划）**。理由：
- 多角色：用户 + 子 agent + ollama + Tauri
- 跨进程时序：Tauri main → Config::load → migration → save → restart 行为
- 涉及 trace 闭环：RP-3 必须落 baseline 给下次回归
- 桌面 UI 行为：RP-1 要求看到 .recall-progress 容器渲染

不允许跳过任何 RP。任何 RP 不通过 Done Criteria，整体计划不算完成。

---

## 14. 衔接

本计划锁定后：

- 执行者用 `subagent-driven-development` skill 派 RP-1 + RP-2 **并行**
- 每个 RP 完工时用 `verification-before-completion` skill 跑 §10 的对应 Done Criteria
- 两个 RP 全过后，**串行**做 RP-3（要 RP-1 / RP-2 的产物）
- RP-3 完成后更新 `claude-progress.txt` + `feature_list.json` + `verification/last_result.json` + git commit + push
- commit message：`fix: bench bin compile + verify runtime baseline 2026-05-24`

**B 类死代码清理 / "Persistent Workspace 入口"等话题留给下一份独立 spec/plan，不在本计划范围。**
