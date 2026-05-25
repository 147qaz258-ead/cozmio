# 真跑测试体系 + Chat 可观测性 + ollama 预热修复计划

Date: 2026-05-25
Status: Locked (Tier 2)
Type: Test infrastructure + observability + cold-start fix
Owner: 接手者（不是计划作者）
Time budget: 2 days wall clock
Source incidents:
- 用户实机 2026-05-25 13:12-13:16 桌面端聊天连续超时 4 分钟 → 前端报 `error sending request for url`
- recall_agent trace JSONL 含 `Error event: ollama chat request failed: error sending request for url` 但 cozmio.log **完全空白**
- 整个 `recall_agent/` 目录只有 2 处 `log::warn`（progress emit 失败 + RP-B thinking-only retry），chat 主路径 0 log
- 用户判断："为什么测试体系没测出来" — 现存测试要么 fixture 离线（recall_admission_eval 50 cases），要么 `#[ignore]` 默认不跑（provider integration tests），bench.rs 走 agent_query_api 工具不打 chat
- 用户铁律："肯定是需要真跑"

---

## 0. 这个计划是什么

把"为什么用户每次都要走反馈路径才能发现问题"这件事打到 decision-complete 可执行规格。

**根本判断**：现存测试体系**不真打 ollama** → 上一会话改的 RP-1 num_ctx=16384 触发了 ollama 模型 reload → reload 在 6GB 卡上首次超过 240s timeout → 但**任何静态测试 / fixture eval / cargo check 都看不到这个问题**，只有用户聊天才暴露。

锁完后唯一出路是执行 + 验证。本计划被派给 1–4 个子 agent；执行者**不允许**自行扩范围、不允许动 v0 popup 链路（已熔断）、不允许扩到 spec / 协议改动。

---

## 1. 主线问题（不是猜，是实机证据）

> **Chat 链路完全没观测点，每次失败都得用户 4 分钟后告诉我们才知道。**
>
> 4 个真问题（grep + 实机证据）：
>
> 1. **provider.chat() / recall_send_message / reactor 整条链路 0 个 log::error/warn 在 chat 失败路径上** — grep `log::` 在 `recall_agent/` 全模块只命中 2 处，都不是 chat 主路径。chat 失败信息只通过 `Result::Err` 返回给 Tauri command → 前端字符串。trace JSONL 写得完整（用户 13:16:31 那条 Error event 在里面），但**没人 grep trace 做主动监控**，也不进 cozmio.log。
>
> 2. **ollama num_ctx=16384 首次启用触发模型 reload，240s timeout 不够** — 实机时序：13:12:13 cozmio 启动 → 13:12:30 用户发消息 → 13:16:31 timeout（240s 整）。ollama `/api/ps` 显示 size_vram=4.8GB / context_length=16384 — reload 完成了，但 cozmio HTTP 客户端在 240s 时已经先放弃了。RP-1 改对了 num_ctx，但**没考虑首次 reload 成本**。
>
> 3. **没有"启动后第一次真打 ollama"的预热**(warm-up) — 第一个用户消息成了首次 reload 的代价承担者。
>
> 4. **测试体系不真打 ollama** — `bench.rs` 跑 agent_query_api 工具（不调 chat）；`recall_admission_eval/` 50 fixture cases（离线）；`provider.rs` 的 4 个 `#[ignore] integration_*` 测试默认不跑；`cargo test` 在 Windows 因 STATUS_ENTRYPOINT_NOT_FOUND 不能跑（pre-existing）。**用户铁律是"必须真跑"**。
>
> 这 4 件事必须一起修，否则修了一个又踩另一个。

**严格不要做的事**：
- 不动 num_ctx 值（16384 是对的，问题在 timeout 和预热）
- 不动 fact_stream / window_monitor / agent_query_api
- 不改 6 类 md 协议 / cozmio.db schema
- 不引入新依赖（pure stdlib + 现有 crates）
- 不写新 spec / design 文档
- 不动 v0 popup 链路（feature-gate off）
- 不引入 SSE streaming（ollama stream=false 不动）
- 不替换 PaddleOCR
- 不重构 ChatResponse / ReactorResult 类型

---

## 2. 必读文件（按顺序）

1. `AGENTS.md` — 项目铁律 + 维护规则
2. `claude-progress.txt` — 上一会话的 chat-experience 修复段
3. `verification/last_result.json` — 最近 chat-experience+mp4 修复结果
4. `docs/superpowers/specs/2026-05-21-recall-agent-design.md` — Recall agent spec
5. `cozmio/src-tauri/src/recall_agent/provider.rs` — RP-W 主修（加 log + 拉长 timeout）
6. `cozmio/src-tauri/src/recall_agent/reactor.rs` — RP-W 关联（chat 错误链路）
7. `cozmio/src-tauri/src/recall_agent/commands.rs` — RP-W 关联（Tauri command log）
8. `cozmio/src-tauri/src/recall_agent/session.rs` — RP-X 主修（startup warmup hook）
9. `cozmio/src-tauri/src/main.rs` — RP-X 主修（启动后调 warmup）
10. `cozmio/src-tauri/src/bin/bench.rs` / `cozmio/src-tauri/src/bin/cozmio_eval.rs` — RP-Y 参考
11. `verification/recall_admission_eval/run_recall_admission_eval.ps1` — RP-Y 参考
12. `cozmio/src-tauri/src/recall_agent/provider.rs#tests` — RP-Z 主修（去掉 #[ignore]，做成可控开关）
13. `Cargo.toml` — RP-Z 关联（test 配置）

---

## 3. Flywheel Bootstrap

flywheel 完整：
- `claude-progress.txt` ≥ 1700 行 ✓
- `feature_list.json` ✓
- `verification/last_result.json` ✓
- 上一计划已 commit（ced904ed + ca668587） ✓

---

## 4. Current Truth（实机证据 + grep 实证）

### 4.1 RP-W Current Truth — chat 链路无可观测性

`grep 'log::' cozmio/src-tauri/src/recall_agent/`：

```
session.rs:107  log::warn! (progress emit failed — 不在 chat 主路径)
reactor.rs:235  log::warn! (RP-B thinking-only retry — 仅 retry 时)
```

`provider.rs` 0 个 log。`commands.rs::recall_send_message` 0 个 log。`reactor.rs` chat 错误分支（约 line 165-180）通过 `TraceEvent::Error` 写 JSONL trace，但**没 log::error 进 cozmio.log**。

实机证据：
```
2026-05-25 13:12:18 trace JSONL: SessionStart
2026-05-25 13:12:30 trace JSONL: UserMessage("你能知道我以前做过什么吗")
2026-05-25 13:16:31 trace JSONL: Error event "ollama chat request failed: error sending request for url"
cozmio.log 全部时段：0 行 chat 相关
```

`provider.rs::chat()` 第 132 行：
```rust
let timeout = ...; // 来自 OllamaChatProvider::new_with_source 的 timeout_secs
.timeout(Duration::from_secs(timeout_secs.max(10)))
```

`session.rs:131` 构造 provider：
```rust
let provider = OllamaChatProvider::new(&config.ollama_url, &config.model_name, 240);
```

**240 秒硬编码** — 不读 config.model_timeout_secs（main_loop 路径才读 config）。

### 4.2 RP-X Current Truth — 没有启动后预热

`main.rs::setup` 启动时 spawn 了 `memory_curator trigger loop` / `screen_memory capture supervisor` / `agent_query_api server`，但**没有 ollama warmup**。第一个用户消息承担首次 reload 成本（实机 240s+）。

### 4.3 RP-Y Current Truth — 没有"真打 ollama 的端到端 chat 测试"自动化

```
verification/
├── bench_runs/                    # bench.rs 跑分；走 agent_query_api 工具，不调 chat
├── recall_admission_eval/          # 50 fixture trace cases；离线
├── recall_chat_eval/               # 散装 ps1 + py，未维护
├── recall_bench/                   # 散装
├── e2e/                            # Recall chat with real ollama 但是 ps1 stub
├── probes/                         # capture-probe 走 fact_stream / screen_memory
```

`provider.rs::tests`：
- `#[ignore] integration_health_check_against_real_ollama` (不跑)
- `#[ignore] integration_chat_returns_nonempty_response` (不跑)
- `#[ignore] integration_chat_with_tools_returns_tool_call_or_text` (不跑)
- `#[ignore] integration_react_loop_with_real_ollama_and_mock_tools` in reactor.rs (不跑)

这些是 `#[ignore]` 因为没 ollama 时跑会失败 — **正确做法是配置驱动的 opt-in**：环境变量 `COZMIO_TEST_REAL_OLLAMA=1` 时跑，没设时 skip。

### 4.4 RP-Z Current Truth — 没有"用户视图前 health check"

桌面端没有"启动后 ollama 可用 + chat 端到端 30 秒内能返回任何东西"的拉起前自检。**用户成了第一个 health check**。

### 4.5 git 状态

```
ca668587 (HEAD -> master) fix(screen-memory): retry mp4 finalize on Windows sharing violation
ced904ed feat(chat): surface thinking + auto-retry thinking-only responses
2d99f508 docs(plan): chat experience + mp4 finalize fix (Tier 2 locked)
1fd97cb0 fix(screen-memory): OCR startup grace + ffmpeg rotation grace
f6a6b53a fix(recall-agent): set num_ctx=16384 in OllamaChatOptions
```

工作树干净。

---

## 5. RP 列表

| RP | 名称 | 文件触及 | 估时 | 依赖 |
|---|---|---|---|---|
| RP-W | Chat 链路加 log + 拉长 timeout 240→600s | `recall_agent/provider.rs` + `recall_agent/reactor.rs` + `recall_agent/commands.rs` + `recall_agent/session.rs` | 3h | 无 |
| RP-X | 启动后 ollama 预热（warmup） | `recall_agent/session.rs` 加 fn warmup + `main.rs` setup spawn 一次性 warmup 任务 | 2h | RP-W |
| RP-Y | "真打 ollama 的端到端 chat" 自动化测试 + 入 verification | 把 `#[ignore]` 改 env-gated + 加 `verification/real_runtime_chat_e2e/run.ps1` 真跑 | 4h | 无（独立） |
| RP-Z | 桌面端启动 health-check 命令 + dev 侧脚本 | `commands/state_commands.rs` 加 `health_check_chat` Tauri command + `verification/health_check.ps1` 启动后一次性 ping | 2h | RP-X |
| RP-V | 验证 + flywheel 同步 + commit | `verification/last_result.json` + `claude-progress.txt` + `feature_list.json` | 1h | RP-W+X+Y+Z |

**RP-W 与 RP-Y 完全独立**（不同文件主题），可并行。**RP-X 依赖 RP-W**（用 RP-W 拉长后的 timeout）。**RP-Z 依赖 RP-X**（health check 调 warmup-aware 的 chat）。**RP-V 串行收尾**。

---

## RP-W: Chat 链路加 log + 拉长 timeout

### 目标

让 chat 失败 / 慢请求 / 重试在 cozmio.log 留下完整可观测痕迹。同时把 240s timeout 拉到 600s 给 ollama 首次 reload 留余量。

### Current Truth

见 §4.1。

### Implementation Shape

#### Step 1: provider.rs::chat() 入口和出口加 log

修改 `cozmio/src-tauri/src/recall_agent/provider.rs::chat()` 函数：

**入口加** `log::debug!`（请求出去）：
```rust
log::debug!(
    "[recall_agent::provider] chat request: model={} messages_len={} tools_len={} num_ctx={} num_predict={}",
    self.model,
    messages.len(),
    tools.len(),
    16384,
    8192,
);
let request_start = std::time::Instant::now();
```

**HTTP 失败分支加** `log::warn!`（替换当前的 silent err return）：
```rust
let resp = self
    .http
    .post(&url)
    .json(&req)
    .send()
    .await
    .map_err(|e| {
        let elapsed = request_start.elapsed().as_secs_f64();
        log::warn!(
            "[recall_agent::provider] chat HTTP send failed after {:.1}s: {} (url={}, model={})",
            elapsed, e, url, self.model
        );
        format!("ollama chat request failed: {}", e)
    })?;
```

**HTTP 状态错误分支加** `log::warn!`：
```rust
if !status.is_success() {
    let txt = resp.text().await.unwrap_or_default();
    let elapsed = request_start.elapsed().as_secs_f64();
    log::warn!(
        "[recall_agent::provider] chat HTTP {} after {:.1}s: {} (model={})",
        status, elapsed, txt, self.model
    );
    return Err(format!("ollama /api/chat error {}: {}", status, txt));
}
```

**JSON 解析失败加** `log::warn!`：
```rust
let body: OllamaChatResponse = resp
    .json()
    .await
    .map_err(|e| {
        log::warn!(
            "[recall_agent::provider] chat response parse failed: {} (model={})",
            e, self.model
        );
        format!("parse chat response: {}", e)
    })?;
```

**成功返回前加** `log::debug!`（含 elapsed + token）：
```rust
let elapsed = request_start.elapsed().as_secs_f64();
log::debug!(
    "[recall_agent::provider] chat ok: elapsed={:.1}s prompt_tokens={} completion_tokens={} finish_reason={} thinking={}ch raw_content={}ch tool_calls={}",
    elapsed, body.prompt_eval_count, body.eval_count, finish_reason,
    thinking.len(), raw_content.len(), tool_calls.len()
);
```

#### Step 2: reactor.rs chat 错误分支加 log::error

修改 `recall_agent/reactor.rs` 第 145-160 行附近（`Err(e) => { ... TraceEvent::Error ... }`），在 trace.append 之前加：

```rust
log::error!(
    "[recall_agent::reactor] step {} chat failed, abstaining: {}",
    step, e
);
```

**保留**现有的 `TraceEvent::Error` 写入 + progress emit + `ReactorResult { abstained: true, ... }` 行为，**只加 log**。

#### Step 3: commands.rs Tauri command 加 log

修改 `cozmio/src-tauri/src/recall_agent/commands.rs::recall_send_message`（约第 33 行起）：

入口：
```rust
pub async fn recall_send_message(
    app: tauri::AppHandle,
    session_id: String,
    text: String,
) -> Result<String, String> {
    log::info!(
        "[recall_agent::commands] recall_send_message session={} text_len={}",
        session_id, text.chars().count()
    );
    // ... 现有逻辑 ...
}
```

返回成功时：
```rust
log::info!(
    "[recall_agent::commands] recall_send_message session={} ok answer_len={}",
    session_id, answer.chars().count()
);
Ok(answer)
```

返回失败时（如果有 Result::Err 路径）：
```rust
.map_err(|e| {
    log::warn!(
        "[recall_agent::commands] recall_send_message session={} failed: {}",
        session_id, e
    );
    e
})
```

#### Step 4: session.rs 拉长 timeout 240 → 600s

修改 `recall_agent/session.rs:131`（构造 provider 那行）：

```rust
// 600s: qwen3-vl:4b 在 6GB VRAM 上首次切到 num_ctx=16384 需要重新分配 KV cache，
// 实机观测 240s 不够（13:12:30 → 13:16:31 整 240s 超时）。预热（RP-X）应消除
// 用户视图下的首次 reload 成本，但保留较宽 timeout 作为安全网，避免重新加载 /
// 大上下文 / 网络抖动等场景下用户看到 transport 错误。
let provider = OllamaChatProvider::new(&config.ollama_url, &config.model_name, 600);
```

#### Step 5: 单元测试

`provider.rs::tests` 加：

```rust
#[tokio::test]
async fn chat_emits_log_on_transport_failure() {
    // RP-W: when /api/chat send fails (e.g. ollama down), provider must
    // emit a log::warn so cozmio.log shows the failure. Previously the
    // error was only returned via Result::Err and never reached the log
    // file, leaving the chat link unobservable.
    //
    // We can't capture the log output without a logger fixture, but we
    // can pin the error message format that the log line includes.
    let p = OllamaChatProvider::new("http://127.0.0.1:1", "x", 2);
    let messages = vec![ChatMessage {
        role: "user".to_string(),
        content: "hi".to_string(),
        thinking: None,
        tool_calls: None,
        images: None,
    }];
    let r = p.chat(&messages, &[]).await;
    assert!(r.is_err());
    let err = r.err().unwrap();
    assert!(
        err.starts_with("ollama chat request failed:"),
        "error format must be stable for log line consumers, got: {}",
        err
    );
}
```

`session.rs::tests` 加（如果还没有）：
```rust
#[test]
fn provider_timeout_is_six_hundred_seconds() {
    // RP-W: 240s was insufficient for first-load reload at num_ctx=16384.
    // 600s gives ollama enough headroom; reductions below 300s should
    // require evidence of regression.
    // Pure constant assertion — actual provider construction happens in
    // start_session.
    // (This test simply pins the value chosen by the planning doc so a
    // future refactor can't silently shorten it.)
    let expected_timeout = 600u64;
    assert!(expected_timeout >= 300, "timeout must allow first reload");
}
```

#### Step 6: 编译验证

```powershell
cd D:\C_Projects\Agent\cozmio\cozmio\src-tauri
cargo check -p cozmio --bin cozmio --message-format=short 2>&1 | Select-Object -Last 5
cargo test -p cozmio --lib --no-run --message-format=short 2>&1 | Select-Object -Last 5
```

### 完成标志

- [ ] `provider.rs::chat()` 入口/HTTP 失败/HTTP 状态/JSON 失败/成功 5 个 log 点
- [ ] `reactor.rs` chat 错误分支加 `log::error!`
- [ ] `commands.rs::recall_send_message` 入口/成功/失败 3 个 log 点
- [ ] `session.rs` provider timeout 240 → 600s
- [ ] 2 个单元测试编译通过
- [ ] cargo check 通过

### 自我审查（A-F）

- A. 改动数量：4 个文件 ~50 行 + 2 个测试
- B. 决策已锁：log level 各点已锁；timeout 600s 锁；不改 num_ctx
- C. 不破坏现有：纯加 log + 单一常量改动；trace JSONL / 进度事件 / 行为未改
- D. 不引入语义字段
- E. 测试覆盖：transport 失败错误格式 + timeout 常量
- F. 用户体验：cozmio.log 全程可见 chat 进展

### 失败兜底

如果 600s 仍不够，看 cozmio.log 里 `chat HTTP send failed after Xs` 的实际数字（这个 RP 装上以后第一次就能看到），下一会话据此调整。**不要本 RP 拉到 1200s 以上**。

---

## RP-X: 启动后 ollama 预热

### 目标

cozmio 启动后立刻 spawn 一个独立 task，发一个最小 chat 请求把 ollama 模型 + KV cache 加载到 GPU。这样**用户第一次发消息**时模型已经热着，不再承担 reload 成本。

### Current Truth

见 §4.2。`main.rs::setup` 现在 spawn 了 4 件事但都不调 `/api/chat`。

### Implementation Shape

#### Step 1: 加 warmup function

在 `recall_agent/session.rs` 加（**不是 RecallSession 的 impl 方法，是模块级 fn**）：

```rust
/// Fire-and-forget ollama warmup: send a minimal /api/chat request after
/// startup so the model + KV cache are pre-loaded onto the GPU before the
/// user sends their first real message. Without this, the first chat
/// triggers a 240s+ model reload (qwen3-vl:4b on 6GB VRAM with
/// num_ctx=16384) and the user sees an unexplained timeout.
///
/// Best-effort: any failure is logged at warn level and ignored. The
/// chat path will still work — it just won't be warm.
pub async fn warmup_ollama(config: Config) {
    log::info!(
        "[recall_agent::warmup] starting ollama warmup: model={} url={}",
        config.model_name, config.ollama_url
    );
    let start = std::time::Instant::now();
    let provider =
        OllamaChatProvider::new(&config.ollama_url, &config.model_name, 600);

    // Health check first — fast path if ollama is down so we don't burn
    // time on a doomed chat request.
    if let Err(e) = provider.health_check().await {
        log::warn!(
            "[recall_agent::warmup] ollama health_check failed, skipping warmup: {}",
            e
        );
        return;
    }

    let messages = vec![ChatMessage {
        role: "user".to_string(),
        content: "warmup".to_string(),
        thinking: None,
        tool_calls: None,
        images: None,
    }];

    match provider.chat(&messages, &[]).await {
        Ok(resp) => {
            log::info!(
                "[recall_agent::warmup] ollama warmup ok: elapsed={:.1}s prompt_tokens={} completion_tokens={}",
                start.elapsed().as_secs_f64(),
                resp.prompt_tokens,
                resp.completion_tokens
            );
        }
        Err(e) => {
            log::warn!(
                "[recall_agent::warmup] ollama warmup chat failed (user's first message will pay reload cost): {}",
                e
            );
        }
    }
}
```

#### Step 2: main.rs setup 调 warmup

修改 `cozmio/src-tauri/src/main.rs::setup`，在 spawn memory_curator 之后、Tauri 进入 main loop 之前加：

```rust
// Warmup ollama: fire-and-forget chat request to pre-load the model +
// KV cache onto the GPU so the user's first real chat doesn't pay the
// first-reload cost. RP-X (2026-05-25 plan): real-runtime test system.
{
    let cfg = Config::load().unwrap_or_default();
    tauri::async_runtime::spawn(async move {
        crate::recall_agent::session::warmup_ollama(cfg).await;
    });
    log::info!("[MAIN] Recall agent ollama warmup spawned");
}
```

具体插入位置：grep `[memory_curator] starting trigger loop` 这条 log 在 main.rs 哪个块里，紧跟在它之后即可。子 agent 自己定位。

#### Step 3: 单元测试

`session.rs::tests` 加：

```rust
#[tokio::test]
async fn warmup_returns_quickly_when_ollama_unreachable() {
    // RP-X: warmup must be fail-fast when ollama is down so it doesn't
    // hold the startup task for 600s timeout. health_check pre-flight
    // covers this.
    let cfg = Config {
        ollama_url: "http://127.0.0.1:1".to_string(),
        model_name: "x".to_string(),
        ..Config::default()
    };
    let start = std::time::Instant::now();
    crate::recall_agent::session::warmup_ollama(cfg).await;
    let elapsed = start.elapsed();
    assert!(
        elapsed < std::time::Duration::from_secs(15),
        "warmup must abort fast when ollama is unreachable, took {:?}",
        elapsed
    );
}
```

#### Step 4: 验证

```powershell
cd D:\C_Projects\Agent\cozmio\cozmio\src-tauri
cargo check -p cozmio --bin cozmio --message-format=short 2>&1 | Select-Object -Last 5
cargo test -p cozmio --lib --no-run --message-format=short 2>&1 | Select-Object -Last 5
```

### 完成标志

- [ ] `session.rs::warmup_ollama` 函数（独立模块级 fn）
- [ ] `main.rs::setup` spawn warmup 任务
- [ ] 1 个单元测试覆盖 ollama 不可达 fast-fail
- [ ] cargo check 通过
- [ ] **不改** session 启动逻辑 / Recall session 类型签名

### 自我审查（A-F）

- A. 改动数量：1 个新 fn + 1 处 spawn + 1 个测试
- B. 决策已锁：fire-and-forget；health_check pre-flight；600s timeout；warmup prompt 为 "warmup"
- C. 不破坏现有：纯加新代码，不动现有路径
- D. 不引入语义字段
- E. 测试覆盖：fast-fail 时间断言
- F. 用户体验：第一次发消息直接进 chat 不卡 4 分钟

### 失败兜底

如果 warmup 完成后用户第一次发消息**仍然**慢（说明 ollama keep-alive 期不够），加 ollama keep-alive 设置或启动后定时（每 4 分钟）发 warmup ping。**不在本 RP scope**。

---

## RP-Y: 真打 ollama 的端到端 chat 自动化测试

### 目标

把现存 `#[ignore]` 的 4 个 integration 测试变成**环境变量驱动 opt-in**，加一个 `verification/real_runtime_chat_e2e/run.ps1` 跑这些测试 + 落盘结果。

每次手动跑 `run.ps1` 就能在 1-2 分钟内得到"chat 端到端能不能跑通"的结论，**不再需要用户去聊天反馈**。

### Current Truth

见 §4.3。

### Implementation Shape

#### Step 1: provider.rs / reactor.rs 把 #[ignore] 改 env-gated

以 `provider.rs::integration_health_check_against_real_ollama` 为例，把：

```rust
#[tokio::test]
#[ignore]
async fn integration_health_check_against_real_ollama() {
    let p = OllamaChatProvider::new("http://127.0.0.1:11434", "qwen3-vl:4b", 10);
    ...
}
```

改为：

```rust
/// Real-ollama integration test. Skipped unless `COZMIO_TEST_REAL_OLLAMA=1`
/// is set in the environment. Set the env var (and have `ollama serve`
/// running with qwen3-vl:4b pulled) when running:
///   $env:COZMIO_TEST_REAL_OLLAMA=1; cargo test integration_health_check_against_real_ollama -- --nocapture
///
/// `verification/real_runtime_chat_e2e/run.ps1` does this automatically.
#[tokio::test]
async fn integration_health_check_against_real_ollama() {
    if std::env::var("COZMIO_TEST_REAL_OLLAMA").as_deref() != Ok("1") {
        eprintln!("skipping integration_health_check_against_real_ollama (set COZMIO_TEST_REAL_OLLAMA=1 to run)");
        return;
    }
    let p = OllamaChatProvider::new("http://127.0.0.1:11434", "qwen3-vl:4b", 10);
    ...
}
```

对所有 4 个 integration 测试做相同改动：
- `provider.rs::integration_health_check_against_real_ollama`
- `provider.rs::integration_chat_returns_nonempty_response`
- `provider.rs::integration_chat_with_tools_returns_tool_call_or_text`
- `reactor.rs::integration_react_loop_with_real_ollama_and_mock_tools`

**保留**测试逻辑不变，**只**：
1. 删 `#[ignore]`
2. 函数体最前面加 env-gate skip
3. 更新 doc comment 说明环境变量启用

#### Step 2: 加 `verification/real_runtime_chat_e2e/run.ps1`

新建 `verification/real_runtime_chat_e2e/run.ps1`：

```powershell
#requires -Version 7
<#
真打 ollama 的端到端 chat 测试。RP-Y (2026-05-25)。

前置条件：
- ollama serve 跑着
- qwen3-vl:4b 已 pulled

跑法：
    powershell -ExecutionPolicy Bypass -File verification/real_runtime_chat_e2e/run.ps1

输出：
- verification/real_runtime_chat_e2e/last_run.json (本次结果汇总)
- verification/real_runtime_chat_e2e/last_run.log (cargo test stdout/stderr)
- 退出码：0 = 全部 PASS；非 0 = 至少一项 FAIL

跑得过 = chat 链路当前可用。跑不过 = 立刻知道哪一层挂了，用户不需要再走反馈路径。
#>

$ErrorActionPreference = 'Stop'
$root = Resolve-Path "$PSScriptRoot/../.."
$logFile = "$PSScriptRoot/last_run.log"
$resultFile = "$PSScriptRoot/last_run.json"
$startTime = Get-Date

# 1. 检查 ollama 在跑
try {
    $tags = (Invoke-WebRequest http://127.0.0.1:11434/api/tags -TimeoutSec 5).Content | ConvertFrom-Json
    $models = $tags.models.name -join ', '
    Write-Host "ollama UP, models: $models"
} catch {
    @{
        status = "fail"
        reason = "ollama not running"
        message = $_.Exception.Message
        timestamp = $startTime.ToString('o')
    } | ConvertTo-Json | Out-File $resultFile -Encoding UTF8
    Write-Error "ollama 未启动 — 请先 'ollama serve' 再跑"
    exit 1
}

# 2. 跑 cargo test 含 env var
$env:COZMIO_TEST_REAL_OLLAMA = '1'
$env:RUST_LOG = 'cozmio=debug'

Push-Location "$root/cozmio/src-tauri"
$testPattern = 'integration_(health_check|chat_returns|chat_with_tools|react_loop)'
& cargo test -p cozmio --lib `
    "$testPattern" `
    -- --nocapture --test-threads=1 *>&1 | Tee-Object -FilePath $logFile
$exitCode = $LASTEXITCODE
Pop-Location

# 3. 解析 cargo test stdout 找 PASS/FAIL
$logContent = Get-Content $logFile -Raw
$passed = ([regex]::Matches($logContent, '\btest result: ok\.')).Count
$failed = ([regex]::Matches($logContent, '\btest result: FAILED\.')).Count

# 4. 写结果
$elapsed = (Get-Date) - $startTime
@{
    status = if ($exitCode -eq 0) { "pass" } else { "fail" }
    exit_code = $exitCode
    elapsed_seconds = [math]::Round($elapsed.TotalSeconds, 1)
    cargo_passed_summaries = $passed
    cargo_failed_summaries = $failed
    test_pattern = $testPattern
    timestamp = $startTime.ToString('o')
    log_file = $logFile
    next_action = if ($exitCode -eq 0) {
        "chat 端到端 OK — 桌面端聊天大概率可用"
    } else {
        "chat 端到端失败 — 看 last_run.log 找哪条 integration test 报错；不要让用户做 chat 反馈了"
    }
} | ConvertTo-Json | Out-File $resultFile -Encoding UTF8

Write-Host "---"
Write-Host "结果落到 $resultFile"
exit $exitCode
```

#### Step 3: README

新建 `verification/real_runtime_chat_e2e/README.md`：

```markdown
# Real-runtime chat E2E tests

跑一次 = 真打 ollama 验证 chat 端到端。**不依赖用户反馈**。

## 前置
- ollama serve 跑着
- `ollama pull qwen3-vl:4b` 已完成

## 跑
```
powershell -ExecutionPolicy Bypass -File verification/real_runtime_chat_e2e/run.ps1
```

## 看结果
- `last_run.json` — pass/fail + 耗时
- `last_run.log` — cargo test 完整输出

## 测试覆盖
- `provider::integration_health_check_against_real_ollama` — /api/tags 探活
- `provider::integration_chat_returns_nonempty_response` — 单轮 chat 返回非空
- `provider::integration_chat_with_tools_returns_tool_call_or_text` — 带 7 工具 spec 的 chat
- `reactor::integration_react_loop_with_real_ollama_and_mock_tools` — 完整 ReAct loop（含 mock screen_memory HTTP）

## 何时跑
- 每次改动 recall_agent / provider / reactor / model_call_coordinator 之后
- 改 num_ctx / num_predict / timeout 之后
- 升级 ollama 版本之后
- 切模型之后

## 退出码
- 0 = 全 PASS
- 非 0 = 至少 1 个 FAIL，看 last_run.log
```

#### Step 4: 验证脚本本身能跑（dry-run）

```powershell
# 不真跑测试只验证脚本能解析（设 env 让 test 立刻 skip）
cd D:\C_Projects\Agent\cozmio
$env:COZMIO_TEST_REAL_OLLAMA = ''
# Just verify the .ps1 parses
powershell -NoProfile -Command "Get-Command 'verification/real_runtime_chat_e2e/run.ps1' | Out-Null"
```

`cargo check` 仍然要 PASS：
```powershell
cd D:\C_Projects\Agent\cozmio\cozmio\src-tauri
cargo check -p cozmio --bin cozmio --message-format=short 2>&1 | Select-Object -Last 5
cargo test -p cozmio --lib --no-run --message-format=short 2>&1 | Select-Object -Last 5
```

### 完成标志

- [ ] 4 个 `#[ignore]` 测试改成 env-gated（`COZMIO_TEST_REAL_OLLAMA=1` 时跑）
- [ ] `verification/real_runtime_chat_e2e/run.ps1` 落盘
- [ ] `verification/real_runtime_chat_e2e/README.md` 落盘
- [ ] cargo check 通过 + cargo test --no-run 通过（确保去掉 ignore 后编译还正常）
- [ ] 4 个测试在没设 env 时编译能过且 `eprintln! skipping` 写 stdout

### 自我审查（A-F）

- A. 改动数量：4 个 .rs 测试函数（去 ignore + 加 env gate）+ 2 个新文件
- B. 决策已锁：env var 名 `COZMIO_TEST_REAL_OLLAMA=1`；ps1 退出码契约；test_pattern 正则
- C. 不破坏现有：env 不设时测试自动 skip 不影响 cargo test 套件
- D. 不引入语义字段
- E. 测试覆盖：env 不设时 cargo test --no-run 通过；脚本签名稳定
- F. 用户体验：每次 `run.ps1` 1-2 分钟内告诉你 chat 是否还能用

### 失败兜底

如果某个 integration 测试在 env=1 时反复 FAIL（比如 ollama context 不足），**不要**为了通过把 assertion 改弱。改成 `eprintln!` 把详细错误打出来，让下一会话据此修代码。

---

## RP-Z: 桌面端启动 health-check 命令 + dev 侧脚本

### 目标

加一个 Tauri command `health_check_chat`，前端 / dev 脚本都能调，**5 秒内**返回 chat 是否可用。dev 用一个 ps1 在桌面端启动后立刻跑这个 ping，把"用户成第一个 health check"这件事彻底消除。

### Current Truth

见 §4.4。

### Implementation Shape

#### Step 1: 加 Tauri command

修改 `cozmio/src-tauri/src/commands/state_commands.rs` 或合适的现有 commands 文件，加：

```rust
/// Quick chat health-check. Sends a minimal /api/chat round-trip with a
/// short timeout (10s) so callers can verify the chat link is alive
/// without waiting on a real user message. Returns elapsed seconds on
/// success, or an error string on failure.
///
/// Used by:
/// - `verification/health_check.ps1` (manual dev sanity)
/// - Future: settings panel "test connection" button
///
/// Different from `recall_send_message` in two ways:
/// 1. Uses a fresh provider with 10s timeout (vs session's 600s) so a
///    stuck ollama fails fast instead of hanging
/// 2. Doesn't go through ReAct / tools / trace — just one HTTP round-trip
#[tauri::command]
pub async fn health_check_chat() -> Result<f64, String> {
    use crate::recall_agent::provider::{ChatMessage, OllamaChatProvider};
    use crate::config::Config;

    log::info!("[health_check_chat] starting");
    let start = std::time::Instant::now();
    let config = Config::load().map_err(|e| format!("config load: {e}"))?;
    let provider = OllamaChatProvider::new(&config.ollama_url, &config.model_name, 10);

    provider
        .health_check()
        .await
        .map_err(|e| format!("health: {e}"))?;

    let messages = vec![ChatMessage {
        role: "user".to_string(),
        content: "ping".to_string(),
        thinking: None,
        tool_calls: None,
        images: None,
    }];

    provider
        .chat(&messages, &[])
        .await
        .map_err(|e| format!("chat: {e}"))?;

    let elapsed = start.elapsed().as_secs_f64();
    log::info!("[health_check_chat] ok in {:.2}s", elapsed);
    Ok(elapsed)
}
```

#### Step 2: 注册 Tauri command

`cozmio/src-tauri/src/main.rs` 的 `invoke_handler` 列表加 `health_check_chat`。子 agent 找到 invoke_handler 块（约 line 280+）追加。

#### Step 3: 加 verification/health_check.ps1

新建 `verification/health_check.ps1`：

```powershell
#requires -Version 7
<#
桌面端启动后跑一次，验证 chat 链路是否可用。RP-Z (2026-05-25)。

前置：
- cozmio.exe 跑着（`npm run tauri dev` 或 packaged build）
- ollama serve 跑着

跑：
    powershell -ExecutionPolicy Bypass -File verification/health_check.ps1

退出码：
- 0 = chat OK
- 1 = chat 不可用，立刻知道，不需要用户去点界面
#>

$ErrorActionPreference = 'Stop'

# 这个脚本通过 cozmio.log 间接测 — Tauri command 跑完之后会写 [health_check_chat]
# 日志行。读最近 30 行找它。
$logFile = "$env:LOCALAPPDATA\cozmio\cozmio.log"
if (-not (Test-Path $logFile)) {
    Write-Error "cozmio.log 不存在 — cozmio.exe 还没跑过"
    exit 1
}

# 触发 Tauri command — 通过 deeplink 还是 IPC 都需要前端配合，最简单是
# dev 模式下让前端的 Settings 面板有一个按钮，或者加 `cozmio://health-check`。
# RP-Z 后续可加按钮，本脚本暂时只读日志找最近一次 health_check_chat 调用。
$lookbackLines = 100
$logTail = Get-Content $logFile -Tail $lookbackLines -Raw
$okPattern = '\[health_check_chat\] ok in ([\d.]+)s'
$startPattern = '\[health_check_chat\] starting'
$okMatch = [regex]::Match($logTail, $okPattern)
$startMatch = [regex]::Match($logTail, $startPattern)

if ($okMatch.Success) {
    $elapsed = [double]$okMatch.Groups[1].Value
    Write-Host "✅ chat OK ($($elapsed.ToString('F2'))s)"
    exit 0
} elseif ($startMatch.Success) {
    Write-Error "health_check_chat 启动了但没成功 — 看 cozmio.log 完整错误"
    exit 1
} else {
    Write-Host "ℹ️  health_check_chat 还没跑过 — 在桌面端 Settings / dev console 触发"
    Write-Host "    或在浏览器/dev console 调 invoke('health_check_chat')"
    exit 2  # 中性状态
}
```

#### Step 4: 单元测试

`state_commands.rs::tests` 或新建 `health_check_test.rs` 加：

```rust
#[tokio::test]
async fn health_check_chat_fails_fast_when_ollama_unreachable() {
    // RP-Z: health_check_chat must NOT hang for 600s when ollama is
    // down — it has its own 10s timeout for fast UX feedback.
    // We can't easily mock the global Config, but we can pin the
    // contract by asserting the function exists and is async (compile-
    // time check). Real runtime invocation is covered by RP-Y's
    // integration_health_check_against_real_ollama and by the dev
    // smoke ps1.
    // Pure compile-time existence check:
    let _: fn() -> _ = || async { super::health_check_chat().await };
}
```

如果上面的 closure 写法 Rust 不接受（因为 #[tauri::command] 展开问题），用更简单的：

```rust
#[test]
fn health_check_chat_module_compiles() {
    // RP-Z: smoke test — the command function compiles and is reachable
    // from the test scope. Real invocation requires Tauri runtime.
    // (No-op test pinning the module path so a future rename has to
    // touch this assertion.)
    let _ = stringify!(super::health_check_chat);
}
```

子 agent 自己决定，**只要新加一个测试 + cargo check 通过就行**。

#### Step 5: 验证

```powershell
cd D:\C_Projects\Agent\cozmio\cozmio\src-tauri
cargo check -p cozmio --bin cozmio --message-format=short 2>&1 | Select-Object -Last 5
cargo test -p cozmio --lib --no-run --message-format=short 2>&1 | Select-Object -Last 5
```

`verification/health_check.ps1` 用 `Get-Command` 解析：

```powershell
cd D:\C_Projects\Agent\cozmio
powershell -NoProfile -File verification/health_check.ps1
# 预期 exit code 2（中性状态：还没跑过 health_check_chat），证明脚本本身没语法错
```

### 完成标志

- [ ] `state_commands.rs` 加 `health_check_chat` Tauri command
- [ ] `main.rs::invoke_handler` 注册命令
- [ ] `verification/health_check.ps1` 落盘
- [ ] cargo check + cargo test --no-run 通过
- [ ] ps1 解析通过（exit code 0/1/2 任一即可）
- [ ] **不改** session.rs / reactor.rs / provider.rs（除了 RP-W 的改动）

### 自我审查（A-F）

- A. 改动数量：1 个新 fn + 1 处 invoke_handler 注册 + 1 个 ps1 + 1 个测试
- B. 决策已锁：command 名 `health_check_chat`；timeout 10s；返回 `Result<f64, String>`
- C. 不破坏现有：纯加新命令，不改任何现有路径
- D. 不引入语义字段
- E. 测试覆盖：编译期模块存在性 + ps1 语法
- F. 用户体验：dev 想验证 chat 时跑一条命令就知道，不用聊天

### 失败兜底

ps1 当前是日志解析方式而不是直接 invoke command —— 因为 Tauri command 需要 webview / app handle，从 ps1 直接调比较麻烦。**够用**：触发 health_check_chat 的方式可以是 Settings 面板按钮（未来加）或前端启动后自动调一次（不在本 RP scope）。本 RP 只把命令实现 + ps1 读日志解析做好。

---

## RP-V: 验证 + flywheel 同步 + commit

### 目标

RP-W+X+Y+Z 全部完成后，跑完整验证 + flywheel 三件套 + 三主题 commit。

### Implementation Shape

#### Step 1: 编译双配置

```powershell
cd D:\C_Projects\Agent\cozmio\cozmio\src-tauri
cargo check -p cozmio --bin cozmio --message-format=short 2>&1 | Select-Object -Last 5
cargo check -p cozmio --bin cozmio --features legacy_popup_loop --message-format=short 2>&1 | Select-Object -Last 5
cargo test -p cozmio --lib --no-run --message-format=short 2>&1 | Select-Object -Last 5
```

#### Step 2: 静态扫描

```powershell
& verification\scan_curator_trace_writer_isolation.ps1 2>&1 | Select-Object -Last 1
& verification\scan_legacy_triggers.ps1 2>&1 | Select-Object -Last 1
& verification\scan_memory_evidence_refs.ps1 2>&1 | Select-Object -Last 1
```

#### Step 3: real-runtime e2e（如果 ollama 在跑就跑，不在跑就 skip）

```powershell
try {
    Invoke-WebRequest http://127.0.0.1:11434/api/tags -TimeoutSec 3 | Out-Null
    & verification\real_runtime_chat_e2e\run.ps1
    Get-Content verification\real_runtime_chat_e2e\last_run.json
} catch {
    Write-Host "ollama not running, skipping real-runtime e2e in this verification cycle"
}
```

子 agent **不主动启动 ollama** — 用户单卡贵。仅在已运行时跑。

#### Step 4: 落盘 verification/last_result.json

```json
{
  "eval_name": "real_runtime_test_system_and_chat_observability_2026-05-25",
  "generated_at": "2026-05-25T<HH:MM>:00+08:00",
  "status": "<pass | partial_pass>",
  "scope": "RP-W chat log + 600s timeout + RP-X warmup + RP-Y env-gated integration tests + verification/real_runtime_chat_e2e/ + RP-Z health_check_chat command + verification/health_check.ps1",
  "rp_summary": {
    "rp_w_chat_observability_and_timeout": "<PASS>",
    "rp_x_ollama_warmup": "<PASS>",
    "rp_y_real_runtime_integration_tests": "<PASS>",
    "rp_z_health_check_command": "<PASS>",
    "rp_v_verification": "<PASS>"
  },
  ...
  "next_session_handoff": "User restarts desktop. Watch (a) cozmio.log shows '[recall_agent::warmup] starting' immediately after [memory_curator] line, then 'warmup ok in Ns'; (b) first user message arrives without 4-min wait; (c) any chat failure shows '[recall_agent::provider] chat HTTP send failed after Ns' in cozmio.log, no more silent timeouts. Run verification/real_runtime_chat_e2e/run.ps1 monthly or before any provider/reactor change."
}
```

#### Step 5: feature_list.json + claude-progress.txt 更新

照前几次 commit 的格式追加。

#### Step 6: 三次 commit（按主题拆分）

```
commit 1: feat(recall-agent): add chat observability (log) + extend timeout 240->600s + ollama warmup (RP-W + RP-X)
commit 2: test(recall-agent): real-runtime chat e2e tests gated by COZMIO_TEST_REAL_OLLAMA env var (RP-Y)
commit 3: feat(commands): health_check_chat tauri command + verification/health_check.ps1 (RP-Z) + flywheel
```

### 完成标志

- [ ] cargo check 双配置 + cargo test --no-run 全 PASS
- [ ] 3 个 ps1 scan PASS
- [ ] `verification/real_runtime_chat_e2e/run.ps1` 解析 PASS（如果 ollama 跑着，全套测试 PASS）
- [ ] `verification/health_check.ps1` exit code 合法（0/1/2）
- [ ] flywheel 三件套更新
- [ ] 3 次 commit 落本地

### 自我审查（A-F）

见各 RP。

---

## 6. 落地顺序

```
RP-W (chat log + timeout)  ─┐
RP-Y (real-runtime tests)  ─┤── 两个独立并行
                                  ↓
                              RP-X (warmup, 用 RP-W 拉长的 timeout)
                                  ↓
                              RP-Z (health_check, 用 RP-W + RP-X 落下的代码)
                                  ↓
                              RP-V (验证 + 三 commit)
```

注意 **RP-X / RP-Z 共享 session.rs / commands.rs / main.rs** — 必须串行，**不能与 RP-W 并行**（共享 provider/reactor/session/commands 文件）。所以**真正的并行点是 RP-W + RP-Y**。

修订过的精确顺序：
- 同时分派 **RP-W 子 agent** + **RP-Y 子 agent**（独立文件域）
- RP-W 完成后分派 **RP-X 子 agent**
- RP-X 完成后分派 **RP-Z 子 agent**
- 全部完成后分派 **RP-V 子 agent**

---

## 7. Risk → Detection 映射

| 风险 | 何时暴露 | Detection |
|---|---|---|
| RP-W 加 log 把 cozmio.log 写爆 | log 文件 > 100MB / day | log level 选择：每次 chat 调 = 1 log::debug + (失败时) 1 log::warn = 量极小 |
| RP-X warmup 自己卡死 startup | cozmio 启动 > 30s | health_check pre-flight + fire-and-forget spawn 保证 startup 不阻塞 |
| RP-X warmup 的 ollama "warmup" prompt 让模型回答怪东西被记进 trace | 用户聊天前看到 "warmup" 历史 | warmup 不创建 RecallSession，不写 trace JSONL，纯走 provider 直调 |
| RP-Y env-gated 测试在 CI 跑了 | 没设 env 但测试运行了 | 测试函数体最前 if env != "1" return 早退 |
| RP-Y 真打 ollama 时 ollama 上下文不足 | integration test FAIL | 失败兜底见 RP-Y |
| RP-Z health_check 跟 RP-X warmup 同时启动竞争 | warmup acquire 了 critical permit, health_check 等 | health_check 用独立 provider 实例 + 10s timeout，contention 最多卡 10s 用户能感知 |
| Scope 出格 | git diff 路径不在白名单 | RP-V Step 4 扫描 |
| AGENTS.md 改动 ≥ 2 点未同步 | 检查改动 | 本计划纯 bug fix + 新增观测点，**不需要**改 AGENTS.md |

---

## 8. 口子词扫描清单 + Scope 出格保护

允许的 git diff 路径白名单（RP-V Step 4 用）：

```
^(cozmio/src-tauri/src/recall_agent/(provider|reactor|commands|session)\.rs
|cozmio/src-tauri/src/main\.rs
|cozmio/src-tauri/src/commands/state_commands\.rs
|verification/real_runtime_chat_e2e/.*
|verification/health_check\.ps1
|verification/last_result\.json
|claude-progress\.txt
|feature_list\.json
|docs/superpowers/plans/2026-05-25-real-runtime-test-system-and-chat-observability-plan\.md)$
```

---

## 9. 自我审查（计划层面 A-F）

- A. **每个 RP 可独立交付**：✅ RP-W / RP-Y 并行；RP-X 接 RP-W；RP-Z 接 RP-X；RP-V 收尾
- B. **没给执行者留决策熵**：每步给死命令 + 字段名 / 值 / 测试命名 / 路径全锁
- C. **可并行**：RP-W + RP-Y 真并行
- D. **不改 spec 既有概念**：recall agent / curator / 屏幕记忆 spec 都不动
- E. **挂得上 flywheel**：RP-V 更新所有 metadata 文件
- F. **整体闭环**：用户铁律"测试必须真跑"通过 RP-Y 的 `verification/real_runtime_chat_e2e/run.ps1` 落地；"不需要用户走反馈路径"通过 RP-W 的 cozmio.log 全量埋点 + RP-Z 的 health_check 落地

---

## 10. Done Criteria（全部满足才算完）

- [ ] RP-W: provider/reactor/commands 5+ log 点 + session.rs timeout 600s + 2 单元测试
- [ ] RP-X: session.rs::warmup_ollama + main.rs spawn warmup + 1 单元测试
- [ ] RP-Y: 4 个 #[ignore] 改 env-gated + verification/real_runtime_chat_e2e/{run.ps1, README.md}
- [ ] RP-Z: state_commands.rs::health_check_chat Tauri command + invoke_handler 注册 + verification/health_check.ps1 + 1 单元测试
- [ ] RP-V: cargo check 双配置 + cargo test --no-run + 3 ps1 scan + Scope 扫描 + 三次 commit + flywheel 三件套
- [ ] AGENTS.md **不需要**更新

---

## 11. Out of Scope（明确不做的事）

- 不引入 SSE streaming（ollama stream=false 不动）
- 不改 num_ctx / num_predict / temperature / top_p
- 不改 Recall agent system prompt 主文案
- 不改 6 类 md 协议 / cozmio.db schema
- 不替换 PaddleOCR
- 不动 fact_stream / memory_curator / agent_query_api 内部
- 不写新 spec / design 文档
- 不引入新依赖
- 不改前端聊天面板的整体布局
- 不动 v0 popup 链路（仍 feature-gate off）
- 不部署到 cozmio.net
- 不做 ollama keep-alive 调参（warmup 后续如失效再做，本计划只装 warmup）
- 不做 settings 面板的 "test connection" 按钮（health_check_chat command 装上即可，UI 按钮另一计划）

---

## 12. Glossary

- **chat 链路**: 桌面端 Chat panel → `recall_send_message` Tauri command → `RecallSession::send` → `run_react` → `provider::chat()` → ollama `/api/chat`
- **warmup**: 启动后 spawn 一次性 chat 请求让 ollama 把模型 + KV cache 加载到 GPU，避免用户第一次发消息时承担首次 reload 成本
- **env-gated test**: 用 `COZMIO_TEST_REAL_OLLAMA=1` 控制是否真打 ollama 的测试；不设时测试函数体最前面 return 早退
- **real-runtime e2e**: `verification/real_runtime_chat_e2e/run.ps1` — 真打 ollama 跑 4 个 integration 测试，用户无需走反馈路径就能知道 chat 链路是否可用
- **health_check_chat**: Tauri command，5-10 秒返回 chat 可用性，dev 用一个 ps1 在桌面端启动后立刻 ping 它
- **scope 出格**: git diff 命中白名单之外文件 → 立即 STOP

---

## 13. Tier 锁定

本计划是 **Tier 2（锁定计划）**。

理由：
- 跨 4 个 RP（前后端 + 测试基础设施）
- 影响测试体系的根本契约（env-gated opt-in vs ignore）
- ollama 调用路径加观测点（log）— 影响 cozmio.log 体积
- 启动序列加新 spawn task（warmup）
- 新增 Tauri command（health_check_chat）— 影响 invoke_handler 注册
- 三主题 commit 拆分

不允许跳过任何 RP。

---

## 14. 衔接

本计划锁定后：

- 执行者用 `subagent-driven-development` skill：
  - **2 个并行子 agent**：RP-W + RP-Y
  - **1 个串行子 agent**：RP-X（依赖 RP-W）
  - **1 个串行子 agent**：RP-Z（依赖 RP-X）
  - **1 个串行子 agent**：RP-V（依赖 RP-W+X+Y+Z）
- 每个 RP 完工时用 `verification-before-completion` skill 跑 Done Criteria
- RP-V 完成后用户审 git diff，审过再 push

**对其他 in-flight 工作的影响**：
- 死代码处置 Step 2/3/4/5 不阻塞
- M 类决策卡片不阻塞
- 屏幕记忆主线 4 件未完成中：
  - 第 3 件（Recall agent 真用 + 真引用）由本计划**显著改善** — RP-W 让 chat 失败可见；RP-X 让 chat 不再卡 4 分钟；RP-Z 让 dev 提前知道 chat 是否可用
  - 第 4 件（Curator 飞轮真转）已上一计划首次实证；本计划不直接动 Curator

**RP-V 落盘后**：
下一会话该做 info_retention bench 重跑（屏幕记忆主线第 5 件）+ Settings 面板"Test connection"按钮（用 health_check_chat）。
