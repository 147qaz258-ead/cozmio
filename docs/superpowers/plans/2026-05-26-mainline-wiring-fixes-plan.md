# 主线接线断点修复实施计划

Date: 2026-05-26
Status: Drafted, awaiting user approval (✗ → ✓ via "plan ok")
Type: Tier 2 lockdown — multi-module wiring fix, async timing, storage path, runtime trace
Tier rationale: 7 个修复点跨 4 个模块（fact_stream / screen_memory / memory_curator / main.rs），含 async spawn / SQLite migration / provider trait dispatch / OCR daemon 启动诊断。任一处放手给执行者补判断都会偏 Anchor。

## Anchor

- `docs/superpowers/specs/2026-05-26-mainline-wiring-fixes-design.md` — 本计划的上游设计（**改动方向以设计为准；本计划只把方向落到 RP 粒度 + 锁掉决策熵**）
- `docs/superpowers/specs/2026-05-26-mainline-wiring-anchor.md` §3 / §4 / §5 — M1/M2/M3 接线证据契约 + WIRE-01..10 登记区
- `docs/superpowers/specs/2026-05-25-bronze-silver-gold-anchor.md` §2 — 代码不允许过滤事实（约束 RP-2 / RP-5）
- `docs/superpowers/specs/2026-05-26-recall-agent-loop-tool-fault-anchor.md` §6 — FORBIDDEN 反模式（约束 RP-4 不能引入 retry / 静默 fallback）
- `AGENTS.md` — 四层栈 + 当前优先级 + FORBIDDEN_FIELDS

## 真问题（一句话）

设计 §0 已锁：**已经声称做完但没接进主线的事**有 10 件，本计划修其中 7 件（WIRE-01/02/03/05/06/09/10），剩 2 件（WIRE-04 已 commit，WIRE-07/08 在当前优先级之外）。

每一件都必须走完 mainline-wiring-anchor §4 的五步证据，从 §3 登记区移到 §5 已就绪清单才算完。

## Flywheel Bootstrap

不是 bootstrap — 三个状态文件齐：

- `claude-progress.txt`: Current focus = Recall Agent Loop/Tool/Fault Anchor Activation COMPLETE (2026-05-26)
- `feature_list.json`: 当前任务 RECALL-AGENT-LOOP-TOOL-FAULT-ANCHOR-ACTIVATION-2026-05-26 状态 pass
- `verification/last_result.json`: 上一次 eval 是 anchor activation，pass

本计划开新一轮主线接线修复，与上面三件互不冲突。

## 当前真相（Current Truth — 改前先确认仓库实际状态）

> 这一节是改动前必读：执行者不需要再去探索仓库，下面每一行都已 grep 验证。
> 偏离这节描述 → 立即停 + 重读 anchor 文档。

### CT-1（fact_stream Sampler 当前死链）

- `cozmio/src-tauri/src/main_loop.rs:186-189` 真有 `Sampler::new(writer)` 实例化
- `cozmio/src-tauri/src/main.rs:632-651` 整个 `start_main_loop` spawn 块包在 `#[cfg(feature = "legacy_popup_loop")]` 里
- `cozmio/src-tauri/Cargo.toml:64` `legacy_popup_loop = []`（默认 off）
- 因此 default build 里 `Sampler` 永远不被 spawn → `~/.cozmio/fact_stream/<day>/snapshots.jsonl` 永远不增长

### CT-2（curator hard-coded ollama）

- `cozmio/src-tauri/src/memory_curator/trigger_monitor.rs:19,37` `use OllamaChatProvider; provider: Arc<OllamaChatProvider>`
- `cozmio/src-tauri/src/memory_curator/reactor.rs:30,56,260` 全部 `&OllamaChatProvider` 形参
- `cozmio/src-tauri/src/main.rs:582-588` spawn curator 时构造的就是 `Arc<OllamaChatProvider::new_with_source(.., "memory_curator")>`
- **但是**：`recall_agent/provider.rs:275,297` 已经存在 `pub trait ChatProvider` + `pub fn create_provider(&Config) -> Result<Box<dyn ChatProvider>, String>` 工厂；`OpenAICompatibleProvider`（provider.rs:853 `impl ChatProvider`）也已经存在
- 因此 RP-4 是把 curator 接到**已有的** trait，不是新建 trait

### CT-3（OCR hamming 阈值真实位置）

- `cozmio/src-tauri/src/screen_memory/capture/ocr_runner.rs:87` `const CHANGE_DETECT_MAX_HAMMING: u32 = 5;`
- `ocr_runner.rs:1468-1471` `let dist = (cur ^ prev).count_ones(); dist <= CHANGE_DETECT_MAX_HAMMING`
- 仓库其他地方 0 命中（仅设计/anchor 文档自描述）
- `prev_frame_hash` 仍然由"上次成功 OCR 完的帧"赋值；dHash 计算路径独立保留

### CT-4（frames.window_event_id 写入路径真实状态）

5 个上游全填 None：
- `frame_catalog.rs:37` `window_event_id: None`
- `supervisor.rs:394` `window_event_id: None`（test fixture）
- `segment_builder.rs:173` `window_event_id: None`（test fixture）
- `window_meta_linker.rs:186` `window_event_id: None`（test fixture）
- `ocr_runner.rs:1848` `window_event_id: None`（test fixture）

唯一**生产路径**：`supervisor.rs:138-140`：
```rust
let _ = self.writer_tx.send(WriteRequest::AppendFrames(vec![frame.clone()]));
```
此处 `frame` 来自 `recorder.tick()` → `frame_catalog.record_frame()`，window_event_id=None。

下游 reader 已经 join：`reader.rs:367-369` 用 `JOIN frames f ON f.window_event_id = we.event_id`，但因 frames.window_event_id 全 None，join 返回空。

### CT-5（url_visits 死链）

- schema：`screen_memory/storage/schema.rs:56-62`
- writer：`screen_memory/storage/writer.rs:17-19, 94-100`（`AppendUrlVisits`）
- types：`screen_memory/types.rs:86-95`（`UrlVisitFact`）
- config：`screenpipe_enabled = true`
- **producer**：全代码搜索 `WriteRequest::AppendUrlVisits(` 仅 1 命中（writer.rs 自身定义 + match 分支），0 调用方写入

### CT-6（OCR daemon 启动反复失败）

- `ocr_runner.rs:38` `const DAEMON_READY_TIMEOUT: Duration = Duration::from_secs(60);`
- `ocr_runner.rs:1118-1199` daemon 启动后 `child.spawn() → reader.lines() → log::debug! → rx.recv_timeout(DAEMON_READY_TIMEOUT)`
- stdout 行只走 `log::debug!`（非默认 RUST_LOG=debug 时不可见）；stderr 同理
- 失败信号：`cozmio.log` 每分钟 `daemon did not become READY within 60s`

### CT-7（main.rs 假 log）

- `main.rs:655-657`：
  ```
  log::info!("[MAIN] Legacy popup main_loop disabled (feature legacy_popup_loop off). \
              fact_stream / screen_memory / recall_agent run independently.");
  ```
- 实际 default build 下 fact_stream **没**独立 spawn（CT-1）

### CT-8（已有相关 commit 不动）

- `f77c9eb1` recall_agent provider streaming + config + AGENTS.md sync — 不再改
- `d8c68cc0` tools collapse 7→4 — 不再改
- `4df20d68` loop-completion anti-revert tests — 不再改

## 关键路径追踪（Key Path Tracing）

### KP-1（fact_stream 数据流）

```
[default build, feature legacy_popup_loop=off]

  os::screen_capture (1 Hz)
    ↓ (要被点燃但没被点燃)
  main_loop.rs::start_main_loop  ← #[cfg(feature = "legacy_popup_loop")] 默认 OFF → 死
    ↓
  fact_sampler.process_capture()
    ↓
  FactStreamWriter::append() → ~/.cozmio/fact_stream/<day>/snapshots.jsonl
```

修后（RP-3）：
```
  main.rs::setup_block (无条件)
    ↓
  fact_stream::runner::spawn_sampler_loop(data_dir, shutdown_rx)
    ↓ (tokio task, 1Hz tick + 30s heartbeat)
  Sampler::process_capture()
    ↓
  FactStreamWriter → snapshots.jsonl + screenshots/
```

### KP-2（curator chat 调用栈）

```
trigger_monitor::spawn_trigger_loop(provider: Arc<OllamaChatProvider>)
  ↓
reactor::run_curator_react(provider: &OllamaChatProvider)
  ↓
provider.chat_with_chunks(messages, tools, sink) → ollama_url:11434/api/chat
                                                      ↑ cloud config 切走后这里 hard-fail
```

修后（RP-4）：
```
trigger_monitor::spawn_trigger_loop(provider: Arc<dyn ChatProvider>)
  ↓
reactor::run_curator_react(provider: &dyn ChatProvider)
  ↓
provider.chat_with_chunks(...)        ← 同 trait method，按 config 派发到 OllamaChatProvider 或 OpenAICompatibleProvider
```

### KP-3（frames.window_event_id 写入路径）

```
recorder.tick()
  ↓
frame_catalog.record_frame() → FrameFact { window_event_id: None }
  ↓
supervisor.tick():
  ├─ writer_tx.send(AppendFrames(vec![frame]))  ← 此处 frame.window_event_id=None ★ 关键修复点
  ├─ segment_builder.feed_frame(...)
  ├─ ocr_runner.enqueue(frame)
  └─ window_meta_linker.import_new()  ← 这才是 window_events 表的写入路径
```

修后（RP-5）：
```
supervisor.tick():
  let mut frame = recorder.tick()?;
  frame.window_event_id = lookup_latest_window_event_id_at_or_before(&db_path, frame.timestamp_ms)?;
  writer_tx.send(AppendFrames(vec![frame.clone()]));
  ...
```

migration（RP-5）：启动时一次性扫所有 `frames where window_event_id is null AND timestamp_ms >= window_events.min(timestamp_ms)`，按 ts join 回填，幂等记账到 `import_state`。

### KP-4（OCR daemon 启动诊断）

```
spawn_daemon():
  let child = Command::new(python).spawn()?;
  thread::spawn(reader.lines() → log::debug!)  ← 日志被 default RUST_LOG=info 吞掉
  rx.recv_timeout(60s)
    Ok("READY") → store handle
    timeout → format!("daemon did not become READY within 60s") → 死
```

修后（RP-1）：
```
spawn_daemon():
  let spawn_at = Instant::now();
  log::info!("[ocr_daemon] spawn at {ts}, python={..}, script={..}");
  thread::spawn(reader.lines() → log::info!("[ocr_daemon] stdout: {l}"))   ← 提到 INFO
  thread::spawn(stderr_reader.lines() → log::info!("[ocr_daemon] stderr: {l}"))
  loop_with_5s_tick:
    rx.try_recv():
      Ok("READY") → log::info!("[ocr_daemon] READY after {elapsed}s") → store handle
      timeout(180s) → log::error!("[ocr_daemon] not READY after 180s, last_stdout={..} last_stderr={..}") → 死
    每 5s log::info!("[ocr_daemon] still waiting, elapsed={..}s")
```

## 实施单元（RP-1 to RP-8）

> **每个 RP 都按设计 §3 的 M1+M2+M3 三层证据 + RP §verify 锁定。执行者不允许"看上去做完了"就推进下一个 RP，必须出三层证据。**

### RP-1：WIRE-09 Step A — OCR daemon 启动诊断（先做，blocks RP-7）

**目标**：把 daemon 启动过程从黑盒变成 INFO 级可观测，为 Step B 决策提供事实分布。

**Implementation Shape**

文件：`cozmio/src-tauri/src/screen_memory/capture/ocr_runner.rs`

1. `DAEMON_READY_TIMEOUT` 常量从 60s → 180s（设计 §3.6 B1，先按 cold start 真实最坏值；diagnostic log 跑过后 RP-7 再决定回调）。
2. `spawn_daemon` 函数（约 1118 行起）改写诊断段：
   - spawn 前 `log::info!("[ocr_daemon] spawning python={} script={}", python.display(), script.display());`
   - spawn 成功后 `let spawn_at = Instant::now(); log::info!("[ocr_daemon] spawned pid=?, waiting for READY (timeout={}s)", DAEMON_READY_TIMEOUT.as_secs());`
   - stdout 读取线程：`log::debug!` 改 `log::info!("[ocr_daemon stdout] {l}");`（保持 trim_end）
   - stderr 同改 `log::info!("[ocr_daemon stderr] {l}");`
   - ready 等待：用 `recv_timeout(Duration::from_secs(5))` 循环 + 总耗时累计；每 5s 没结果就 `log::info!("[ocr_daemon] still waiting, elapsed={}s", elapsed);`
   - ready 收到：`log::info!("[ocr_daemon] READY after {:.1}s", spawn_at.elapsed().as_secs_f32());`
   - 总超时：`log::error!("[ocr_daemon] not READY after {}s — falling through to availability=false", DAEMON_READY_TIMEOUT.as_secs());`

**禁止**：
- 不引入"如果 stderr 出现 X 就降级"（语义判断 → 留给 RP-7 看诊断后决策）
- 不写 retry 循环（spawn_daemon 单次成败为准）
- 不引入新 config 字段（180s 是常量；RP-7 才视诊断决定是否参数化）

**Acceptance（M1+M2+M3）**

- M1：master 有 commit `feat(ocr_runner): startup diagnostics (info-level stdout/stderr + 5s heartbeat + 180s timeout)`，touched_paths 仅 `cozmio/src-tauri/src/screen_memory/capture/ocr_runner.rs`
- M2：grep `\[ocr_daemon\] spawning` 在 `ocr_runner.rs::spawn_daemon` 上命中
- M3：跑 `cozmio.exe` 1 次（≥10 分钟），cozmio.log 至少一次出现 `[ocr_daemon] spawning ...` + 后续要么 `[ocr_daemon] READY after ...`，要么 `[ocr_daemon] not READY after 180s — falling through ...`，**且每 5s 至少一行 `[ocr_daemon] still waiting, elapsed=`**

**verify**

```
git log master --oneline --since=2026-05-26 -- cozmio/src-tauri/src/screen_memory/capture/ocr_runner.rs
grep -n "\[ocr_daemon\] spawning" cozmio/src-tauri/src/screen_memory/capture/ocr_runner.rs
grep -n "DAEMON_READY_TIMEOUT.*180" cozmio/src-tauri/src/screen_memory/capture/ocr_runner.rs
# 运行后：
grep "\[ocr_daemon\]" %LOCALAPPDATA%/cozmio/cozmio.log | head -20
```

---

### RP-2：WIRE-03 — 删除 OCR hamming 阈值

**目标**：删 `CHANGE_DETECT_MAX_HAMMING = 5` + 改 is_duplicate 为严格相等，落地 Bronze §2 "代码不允许过滤事实"。

**Implementation Shape**

文件：`cozmio/src-tauri/src/screen_memory/capture/ocr_runner.rs`

1. 删除 lines 86-87：
   ```rust
   /// Maximum Hamming distance for two frames to be considered "same content".
   /// At 64-bit hash, 5 bits difference容忍 JPEG 压缩噪声和亚像素级变化。
   const CHANGE_DETECT_MAX_HAMMING: u32 = 5;
   ```
2. 改 `is_duplicate` 判定（约 1467-1471 行）：
   ```rust
   // 旧：
   //   let dist = (cur ^ prev).count_ones();
   //   dist <= CHANGE_DETECT_MAX_HAMMING
   // 新：
   let is_duplicate = match (current_hash, core.prev_frame_hash) {
       (Some(cur), Some(prev)) => cur == prev,
       _ => false,
   };
   ```
3. dHash 计算函数本身不动（保留 64-bit perceptual hash，机械事实派生）。
4. `prev_frame_hash` 赋值路径不动（仍由"上次成功 OCR 完的帧"赋值）。

**禁止**：
- 不引入任何新阈值（≤ N、≥ N、in_range，全部禁止）
- 不引入"如果 dist 在 [0,X] 就……" 的容错路径
- 不删除 dHash 计算（那是 Bronze 派生事实）

**Acceptance（M1+M2+M3）**

- M1：master 有 commit `fix(ocr): remove hamming threshold; strict equality dedup (WIRE-03)`
- M2：`grep -rn CHANGE_DETECT_MAX_HAMMING cozmio/src-tauri/` 0 命中（除注释/历史 markdown）
- M3：跑 cozmio.exe 1 小时，`SELECT COUNT(*) FROM frames WHERE ocr_status='done'` 比上次审计同时段（5/26 5000+ failed 的 baseline）多 ≥ 1.5 倍

**verify**

```
grep -rn CHANGE_DETECT_MAX_HAMMING cozmio/src-tauri/  # → 0 命中
git log master --oneline --since=2026-05-26 -- cozmio/src-tauri/src/screen_memory/capture/ocr_runner.rs
cargo check -p cozmio --lib  # → 0 errors
# 运行后：sqlite 查询 frames.ocr_status 比例
```

**static scan 添加**

`verification/scan_no_hamming_threshold.ps1`：
```powershell
$hits = Select-String -Path "cozmio/src-tauri/src/**/*.rs" -Pattern "CHANGE_DETECT_MAX_HAMMING|hamming.*threshold" -SimpleMatch | `
        Where-Object { $_.Line -notmatch '^\s*//' }
if ($hits) { Write-Error "FAIL"; exit 1 } else { Write-Output "PASS"; exit 0 }
```

---

### RP-3：WIRE-01 + WIRE-10 — fact_stream 独立 spawn + 删假 log

**目标**：把 fact_stream Sampler 从 `legacy_popup_loop` feature 块抽出来到独立 tokio 任务，由 main.rs 无条件 spawn；同步修正假 log。

**Implementation Shape**

文件：
- 新建 `cozmio/src-tauri/src/fact_stream/runner.rs`
- 改 `cozmio/src-tauri/src/fact_stream/mod.rs`（加 `pub mod runner;`）
- 改 `cozmio/src-tauri/src/main.rs`（无条件 spawn + 修 log）
- 改 `cozmio/src-tauri/src/main_loop.rs`（移除 `Sampler::new` 引用，避免双 writer）

**新文件 `fact_stream/runner.rs` 骨架**：

```rust
//! Standalone fact_stream sampler loop.
//!
//! Decouples Sampler from `legacy_popup_loop` feature so the information-acquisition
//! layer runs unconditionally per AGENTS.md "信息获取层".
//!
//! Behavior (locked by spec §6.1):
//!   - 1 Hz window_capture::capture_all (lightweight metadata only).
//!   - On (process_name, window_title) inequality → also screenshot.
//!   - 30s heartbeat: even if nothing changed, write one snapshot row.
//!   - shutdown_rx flips true → break loop, drop sampler.
//!
//! Fault model:
//!   - Inner step Err → trace warn + skip tick (do not panic).
//!   - Outer task panic → caller (main.rs) logs + 5s sleep + respawn.

use std::path::Path;
use tokio::sync::watch;

use crate::fact_stream::sampler::Sampler;
use crate::fact_stream::storage::FactStreamStorage;
use crate::fact_stream::writer::FactStreamWriter;

/// Spawn the standalone fact_stream sampler loop.
///
/// Returns the JoinHandle so main.rs can supervise (or drop) it.
pub fn spawn_sampler_loop(
    data_dir: &Path,
    mut shutdown_rx: watch::Receiver<bool>,
) -> tokio::task::JoinHandle<()> {
    let data_dir = data_dir.to_path_buf();
    tokio::spawn(async move {
        let storage = FactStreamStorage::new(&data_dir);
        let writer = FactStreamWriter::new(storage);
        let mut sampler = Sampler::new(writer);

        let mut tick = tokio::time::interval(std::time::Duration::from_secs(1));
        loop {
            tokio::select! {
                _ = shutdown_rx.changed() => {
                    if *shutdown_rx.borrow() {
                        log::info!("[fact_stream::runner] shutdown signal received");
                        break;
                    }
                }
                _ = tick.tick() => {
                    // 调用 sampler.process_capture 路径与 main_loop.rs 旧路径相同
                    // 但仅传 (process_name, window_title)，不传 model decision
                    if let Err(e) = run_one_tick(&mut sampler) {
                        log::warn!("[fact_stream::runner] tick error: {}", e);
                    }
                }
            }
        }
    })
}

/// Single-tick worker: capture window meta + (optional) screenshot.
/// Logic identical to main_loop.rs lines 500-510 path, lifted unchanged.
fn run_one_tick(sampler: &mut Sampler) -> Result<(), String> {
    // TODO: lift the body from main_loop.rs's process_capture call site
    //       (KP-1 in plan); preserve every argument it passes today.
    //       MUST keep heartbeat semantics (30s force-write).
    todo!("lift body from main_loop.rs:500-510")
}
```

> **执行注**：`run_one_tick` 必须从 `main_loop.rs` 抬出**完全相同**的 capture+process_capture 调用形状（含 heartbeat 计时与 screenshot decode 路径），不许"顺手优化"。spec §6.1 只允许"等于上次就跳过"这一种过滤规则。

**main.rs 改动**

在 setup block（curator spawn 之前），无条件加：

```rust
let _fact_stream_handle = crate::fact_stream::runner::spawn_sampler_loop(
    &data_dir, shutdown_rx.clone(),
);
log::info!("[MAIN] fact_stream standalone runner spawned");
```

`#[cfg(not(feature = "legacy_popup_loop"))]` 块内的 log 行（main.rs:655-657）改为：

```rust
log::info!("[MAIN] Legacy popup main_loop disabled (feature off). fact_stream + screen_memory + recall_agent each spawned independently above.");
```

（不再说"run independently"是因为现在它**真的**独立了，措辞反映事实。）

**main_loop.rs 改动**

`#[cfg(feature = "legacy_popup_loop")]` 块里的 `Sampler::new` / `FactStreamStorage::new` / `FactStreamWriter::new` / `process_capture` 调用全部**删除**（避免双 writer 写同一 JSONL 文件造成行重叠）。`legacy_popup_loop` feature on 时仍可保留弹窗循环，但 fact_stream 不再由它驱动。

**禁止**：
- 不引入 feature flag 控制 standalone runner（默认无条件 ON）
- 不在 runner 内做"如果 ollama down 就停采"（信息获取层与推理记忆层解耦，spec §1）
- 不在 runner 内引入语义字段 / 阈值 / 类别（FORBIDDEN_FIELDS）
- 不在子任务里 `unwrap()`（fact_stream 子任务 robust 化，scan §5.4）

**Acceptance（M1+M2+M3）**

- M1：master 有 commit `feat(fact_stream): standalone runner spawn + remove false log line (WIRE-01 + WIRE-10)`
- M2：
  - `grep -n "spawn_sampler_loop" cozmio/src-tauri/src/main.rs` 命中且**不在 `#[cfg(feature = "legacy_popup_loop")]` 块里**
  - `grep -n "fact_stream / screen_memory / recall_agent run independently" cozmio/src-tauri/src/main.rs` 0 命中（旧措辞已删）
- M3：
  - 跑 cozmio.exe 10 分钟，`<data_dir>/fact_stream/<today>/snapshots.jsonl` 行数从启动前增长 ≥ 30
  - 跑 cozmio.exe 24 小时（实测），同一 JSONL 文件 mtime gap ≤ 60s（**不再有上次审计 35 小时空白**）

**verify**

```
grep -n "spawn_sampler_loop" cozmio/src-tauri/src/main.rs
grep -n "spawn_sampler_loop" cozmio/src-tauri/src/main.rs | grep -v "cfg(feature"
grep -rn "fact_stream / screen_memory / recall_agent run independently" cozmio/src-tauri/  # → 0 命中
cargo check -p cozmio  # default features
cargo check -p cozmio --features legacy_popup_loop  # 仍能编（兼容路径）
```

---

### RP-4：WIRE-02 — curator 走 ChatProvider trait

**目标**：把 `memory_curator` 从 hard-coded `Arc<OllamaChatProvider>` 切到 `Arc<dyn ChatProvider>`，让 cloud config 切走时 curator 跟着 dispatch。

**Current Truth 强调**：

trait 与工厂**已经存在**（CT-2）。本 RP **不**新建 trait、**不**改 trait 签名、**不**改 `OllamaChatProvider`。只换三处调用方的形参类型。

**Implementation Shape**

文件：
- `cozmio/src-tauri/src/memory_curator/trigger_monitor.rs`
- `cozmio/src-tauri/src/memory_curator/reactor.rs`
- `cozmio/src-tauri/src/main.rs`

**trigger_monitor.rs**：

- import 行 `use crate::recall_agent::provider::OllamaChatProvider;` → `use crate::recall_agent::provider::ChatProvider;`
- `provider: Arc<OllamaChatProvider>` 字段 → `provider: Arc<dyn ChatProvider>`
- `spawn_trigger_loop` 形参 `provider: Arc<OllamaChatProvider>` → `provider: Arc<dyn ChatProvider>`
- 内部所有 `&OllamaChatProvider` 的传递改为 `&dyn ChatProvider`（trait dispatch）

**reactor.rs**：

- `use crate::recall_agent::provider::OllamaChatProvider` 删（只保留 ChatMessage / ToolCallRequest）
- 所有 `provider: &OllamaChatProvider` 形参 → `provider: &dyn ChatProvider`
- chat 调用点 `provider.chat_with_chunks(...)` 不动（trait method 同名）

**main.rs (line ~582)**：

```rust
// 旧：
//   let provider = Arc::new(crate::recall_agent::provider::OllamaChatProvider::new_with_source(
//       &cfg.ollama_url, &effective_model, cfg.model_timeout_secs, "memory_curator",
//   ));
// 新：
let provider: Arc<dyn crate::recall_agent::provider::ChatProvider> = match
    crate::recall_agent::provider::create_provider(&cfg)
{
    Ok(p) => Arc::from(p),  // Box<dyn ChatProvider> → Arc<dyn ChatProvider>
    Err(e) => {
        log::error!("[memory_curator] create_provider failed: {} — curator will not start", e);
        return;  // skip spawn; do NOT silently fall back to ollama
    }
};
```

> **执行注**：如果 `create_provider` 当前不接受 source-tag 参数（只有 OllamaChatProvider::new_with_source 有），扩展 `create_provider` 增加可选 `source_tag: &str` 入参；ollama 分支沿用 new_with_source；openai_compatible 分支按现有签名构造。**不要**绕过 ModelCallCoordinator 路由。
>
> 同时核对：当前 `create_provider` 返回 `Result<Box<dyn ChatProvider>, String>`，Box→Arc 转换可用 `Arc::from(box)`。

**禁止**：
- 不在 reactor / trigger_monitor 里 retry 失败 chat（spec §6 FORBIDDEN：reactor 不替模型重试）
- 不在 create_provider 失败时静默 fallback ollama（必须 log error + skip spawn）
- 不在 trigger_monitor 内做 provider 切换（用户配置说哪个就哪个，design §4.2）
- 不要给 trigger_monitor / reactor 加 `Arc<OllamaChatProvider>` 兼容入口（只允许 `Arc<dyn ChatProvider>`）

**Acceptance（M1+M2+M3）**

- M1：master 有 commit `refactor(memory_curator): provider trait dispatch (WIRE-02)`
- M2：
  - `grep -rn "Arc<dyn ChatProvider>" cozmio/src-tauri/src/memory_curator/` 命中
  - `grep -rn "Arc<OllamaChatProvider>" cozmio/src-tauri/src/memory_curator/` 0 命中（除测试）
  - `grep -rn "OllamaChatProvider::new" cozmio/src-tauri/src/memory_curator/` 仅在 `#[cfg(test)]` 出现
- M3：
  - cloud config 下跑 cozmio.exe 30 分钟（trigger 不到自然不调）
  - 强制触发：手动 dump 一份 trace 让 pending_trace_tokens > 5000，curator 触发一次 chat
  - cozmio.log 不再有 `chat HTTP send failed.*localhost:11434`
  - cozmio.log 出现 `[memory_curator] chat ok via openai_compatible` 或类似（按 provider 分支 log）
  - curator chat 成功后 `<data_local_dir>/cozmio/memory_curator/consumption.jsonl` 行数 +1

**verify**

```
grep -rn "Arc<dyn ChatProvider>" cozmio/src-tauri/src/memory_curator/
grep -rn "Arc<OllamaChatProvider>" cozmio/src-tauri/src/memory_curator/ | grep -v "#\[cfg(test)\]"  # → 0
grep -rn "OllamaChatProvider::new" cozmio/src-tauri/src/memory_curator/ | grep -v "#\[cfg(test)\]"  # → 0
cargo check -p cozmio --lib  # default
cargo check -p cozmio --features legacy_popup_loop
pwsh verification/scan_curator_provider_trait.ps1  # 见下
```

**static scan 添加**

`verification/scan_curator_provider_trait.ps1`：
```powershell
# Curator 生产代码不允许直接持有 Arc<OllamaChatProvider> 或调用 ::new
$hits = Select-String -Path "cozmio/src-tauri/src/memory_curator/**/*.rs" `
                      -Pattern "Arc<OllamaChatProvider>|OllamaChatProvider::new" `
        | Where-Object { $_.Line -notmatch '^\s*//|#\[cfg\(test\)\]' }
if ($hits) { Write-Error "FAIL: curator must use Arc<dyn ChatProvider>"; exit 1 }
Write-Output "PASS"; exit 0
```

---

### RP-5：WIRE-05 — frames.window_event_id 写入时回填 + 一次性 migration

**目标**：让生产路径写 frame 时按时间戳 join 到当时的 window_event_id；启动时跑一次 migration 修历史 33267 行 None。

**Implementation Shape**

文件：
- `cozmio/src-tauri/src/screen_memory/capture/supervisor.rs`
- 新建 `cozmio/src-tauri/src/screen_memory/storage/migrations.rs`
- `cozmio/src-tauri/src/screen_memory/storage/mod.rs`（pub mod migrations;）
- `cozmio/src-tauri/src/main.rs`（启动 hook）

**supervisor.rs 改动**（约 137 行起）：

```rust
pub fn tick(&mut self) -> Option<FrameFact> {
    let mut frame = self.recorder.tick()?;

    // WIRE-05: 写 frame 前 join 当时最近的 window_event_id（≤ frame.ts）
    // 仅做机械关联（Bronze §2 允许"时间关系关联"），不引入语义字段。
    frame.window_event_id = lookup_window_event_id_at(
        &self.db_path, frame.timestamp_ms,
    ).unwrap_or(None);

    let _ = self.writer_tx.send(WriteRequest::AppendFrames(vec![frame.clone()]));
    // 后续 segment_builder / ocr_runner / window_meta_linker 不变
    ...
}
```

`supervisor` 结构体增加 `db_path: PathBuf` 字段，构造时从 ctor 入参传入（`window_meta_linker` 已经持有 db_path，可同源）。

`lookup_window_event_id_at` 函数（放在 supervisor.rs 内 pub(crate) fn 或 storage/reader.rs，二选一就近）：

```rust
/// Find the most recent window_events row with timestamp_ms <= ts_ms.
/// Returns None if no row qualifies (early bootstrap is fine).
fn lookup_window_event_id_at(db_path: &Path, ts_ms: i64) -> Result<Option<String>, rusqlite::Error> {
    let conn = Connection::open_with_flags(db_path, OpenFlags::SQLITE_OPEN_READ_ONLY)?;
    conn.query_row(
        "SELECT event_id FROM window_events WHERE timestamp_ms <= ?1 ORDER BY timestamp_ms DESC LIMIT 1",
        rusqlite::params![ts_ms],
        |r| r.get::<_, String>(0),
    ).map(Some).or_else(|e| match e {
        rusqlite::Error::QueryReturnedNoRows => Ok(None),
        other => Err(other),
    })
}
```

**新文件 `storage/migrations.rs` 骨架**：

```rust
//! One-shot migrations for screen_memory.db.
//!
//! Idempotent: each migration tagged with a key in `import_state`;
//! re-running on a clean DB is a no-op.

use rusqlite::Connection;
use std::path::Path;

const MIGRATION_KEY_BACKFILL_FRAME_WINDOW_EVENT: &str = "migration_v1_backfill_frame_window_event";

/// Run all pending migrations. Called once at main.rs startup.
/// Failure logged but does NOT block the app.
pub fn run_migrations(db_path: &Path) {
    if let Err(e) = backfill_frame_window_event_id(db_path) {
        log::error!("[migrations] backfill_frame_window_event_id failed: {}", e);
        // intentional: do not propagate; next startup will retry
    }
}

fn backfill_frame_window_event_id(db_path: &Path) -> rusqlite::Result<()> {
    let conn = Connection::open(db_path)?;

    // 跑过就跳
    let already_done: bool = conn
        .query_row(
            "SELECT 1 FROM import_state WHERE import_key = ?1",
            [MIGRATION_KEY_BACKFILL_FRAME_WINDOW_EVENT],
            |_| Ok(true),
        )
        .unwrap_or(false);
    if already_done {
        log::info!("[migrations] backfill_frame_window_event_id: already applied");
        return Ok(());
    }

    // 单 SQL 完成 join 回填（不重写历史，仅填 NULL 行）
    let updated = conn.execute(
        "UPDATE frames SET window_event_id = (
            SELECT event_id FROM window_events
            WHERE window_events.timestamp_ms <= frames.timestamp_ms
            ORDER BY window_events.timestamp_ms DESC LIMIT 1
        ) WHERE window_event_id IS NULL",
        [],
    )?;
    log::info!("[migrations] backfill_frame_window_event_id: updated {} rows", updated);

    // 记账
    conn.execute(
        "INSERT INTO import_state (import_key, last_timestamp_ms, last_source_id) \
         VALUES (?1, ?2, ?3)",
        rusqlite::params![
            MIGRATION_KEY_BACKFILL_FRAME_WINDOW_EVENT,
            chrono::Local::now().timestamp_millis(),
            "v1",
        ],
    )?;
    Ok(())
}
```

**main.rs 改动**（screen_memory init 之后、supervisor spawn 之前）：

```rust
crate::screen_memory::storage::migrations::run_migrations(&screen_db_path);
```

**禁止**：
- 不"插值"或"启发式"决定 window_event_id（找不到就 None）
- 不改 schema（仅写 已有 NULL 字段）
- 不在 reader 路径上做 backfill（reader 只读，禁止写）
- 不引入新 schema 字段（FrameFact 已经有 window_event_id）

**Acceptance（M1+M2+M3）**

- M1：master 有 commit `fix(screen_memory): backfill frames.window_event_id at write + one-shot migration (WIRE-05)`
- M2：
  - `grep -n "lookup_window_event_id_at" cozmio/src-tauri/src/screen_memory/capture/supervisor.rs` 命中
  - `grep -n "run_migrations" cozmio/src-tauri/src/main.rs` 命中（在 setup block）
  - `grep -n "backfill_frame_window_event_id" cozmio/src-tauri/src/screen_memory/storage/migrations.rs` 命中
- M3：
  - 跑 cozmio.exe 启动一次，cozmio.log 出现 `[migrations] backfill_frame_window_event_id: updated N rows`（N = 启动前历史 NULL 行数）
  - 启动后 5 分钟内新生成的 frame 行 `SELECT COUNT(*) FROM frames WHERE timestamp_ms > <startup_ts> AND window_event_id IS NULL` < 5（早期 bootstrap 几条允许）
  - migration 跑过后再启动一次，cozmio.log 出现 `already applied`（幂等）

**verify**

```
grep -n "lookup_window_event_id_at" cozmio/src-tauri/src/screen_memory/capture/supervisor.rs
grep -n "run_migrations" cozmio/src-tauri/src/main.rs
cargo check -p cozmio --lib
cargo test -p cozmio --lib screen_memory::storage::migrations 2>&1 | tail -10
# 运行后：
sqlite3 <data_dir>/screen_memory.db "SELECT COUNT(*) FROM frames WHERE window_event_id IS NULL"
```

---

### RP-6：WIRE-06 — url_visits 显式宣布"暂不接入"

**目标**：保留 schema/writer/types（未来接入用），但加 doc comment 让审计者一眼知道这是 v1 显式禁用，不是漏接。

**Implementation Shape**

文件：
- `cozmio/src-tauri/src/screen_memory/types.rs`（UrlVisitFact 顶部）
- `cozmio/src-tauri/src/screen_memory/storage/writer.rs`（AppendUrlVisits 分支顶部）
- `docs/superpowers/specs/2026-05-26-mainline-wiring-anchor.md` §3.4 状态行（移到下面 §5 那条不要做，等真接入再移）

**types.rs 改动**：

```rust
/// A browser URL visit event.
///
/// **NOT WIRED IN v1.** No producer writes this fact today (mainline-wiring-anchor §3.4 WIRE-06).
/// Schema + writer path retained for future browser UIA / screenpipe URL channel.
/// Reading url_visits is allowed (returns empty until producer is wired).
#[derive(Debug, Clone, Serialize, Deserialize)]
pub struct UrlVisitFact { ... }
```

**writer.rs 改动**（AppendUrlVisits 分支顶部加 comment）：

```rust
WriteRequest::AppendUrlVisits(visits) => {
    // NOT WIRED IN v1 (mainline-wiring-anchor §3.4 WIRE-06).
    // Path retained so future producer can light up without schema migration.
    // Currently 0 callers — guard with debug_assert in dev builds.
    debug_assert!(false, "AppendUrlVisits has no producer in v1");
    for v in &visits { ... }  // 路径保留不变
    count += visits.len();
}
```

**mainline-wiring-anchor.md §3.4 WIRE-06 行**：

把 `| WIRE-06 | url_visits 死链路 | ... |` 行的"真实状态"列追加 `→ v1 显式禁用 (commit ${hash})`。

**禁止**：
- 不删 schema 字段（保留兼容）
- 不删 writer 分支（保留路径）
- 不引入"假" producer（不准为了让 url_visits 表非空就编一条）

**Acceptance（M1+M2+M3）**

- M1：master 有 commit `chore(screen_memory): document url_visits as not wired in v1 (WIRE-06)`
- M2：
  - `grep -n "NOT WIRED IN v1" cozmio/src-tauri/src/screen_memory/types.rs` 命中
  - `grep -n "NOT WIRED IN v1" cozmio/src-tauri/src/screen_memory/storage/writer.rs` 命中
- M3：N/A（设计 §3.5 明列：本条 v1 不需要运行时产物）

**verify**

```
grep -rn "NOT WIRED IN v1" cozmio/src-tauri/src/screen_memory/
cargo check -p cozmio --lib
cargo test -p cozmio --lib screen_memory::storage::writer 2>&1 | grep -i "url_visit\|fail"
```

---

### RP-7：WIRE-09 Step B — OCR daemon 启动稳定性修复（依赖 RP-1 诊断）

**Gate**：本 RP 在 RP-1 commit + 至少 1 次 cozmio.exe 长跑（≥30 分钟）后才能开工。**未拿到诊断 log 之前，本 RP 不允许开始**。

**决策树（看 RP-1 诊断决定，互斥）**：

| RP-1 观察 | RP-7 路径 |
|---|---|
| 90% spawn 在 60-180s 之间 ready | B1：保持 180s timeout（RP-1 已设），doc 注释解释；不改代码 |
| stdout heartbeat 长期不动（卡住）| B2：daemon 端加 boot heartbeat（修改 `scripts/paddle_ocr_daemon.py`，5s 一行 `[BOOT] step=N`）+ Rust 端把 heartbeat 视为"还活着"延长容忍 |
| import paddle 阶段死锁 / DLL 错 | B3：venv 启动后预 import paddle（修改 `scripts/paddle_ocr_daemon.py`，在 ready 之前 `import paddleocr`，让 cold start 在 spawn 时就跑完）|
| spawn 后 N 次（≥3）连续超时 | B4：fallback 到 Tesseract / Windows OCR backend；config.rs 新增 `ocr_backend_fallback: Option<String>` 字段；ocr_runner 失败 N 次后切 |

**只允许选 1 路径或不冲突的组合**。选哪条 + 为什么（pp 引 RP-1 cozmio.log 行号 / 时间戳）必须写在 commit message。

**禁止（无论选哪条）**：
- 不引入"语义阈值"（B4 的"失败 N 次"是机械计数事实，不是语义判断；但 N 必须 commit message 引用诊断 log 给出依据）
- 不静默切 backend（必须 log::warn）
- 不在 spawn 路径里 `unwrap()`

**Acceptance（M1+M2+M3）**

- M1：master 有 commit `fix(ocr): <根据 RP-1 诊断决定>; refs WIRE-09 step B`，commit message 第一段引用 cozmio.log 行号 / 时间戳作为决策依据
- M2：grep 命中所选路径的关键标记（B1 = 注释；B2 = `\[BOOT\] step=`；B3 = `import paddleocr` 在 daemon top；B4 = `ocr_backend_fallback`）
- M3：跑 cozmio.exe 1 小时，`SELECT COUNT(*) FROM frames WHERE ocr_status='done'` ÷ `SELECT COUNT(*) FROM frames WHERE ocr_status='failed'` ≥ 5:1（设计 §3.6 acceptance）

**verify**

```
# 共同：
grep -n "<决策点关键字>" <修改的文件>
git log master --oneline --since=2026-05-26 -- <修改的文件>
# 运行后：
sqlite3 <data_dir>/screen_memory.db "SELECT ocr_status, COUNT(*) FROM frames GROUP BY ocr_status"
```

---

### RP-8：Flywheel 收尾（必跑，不可省）

**目标**：把 RP-1..RP-7 的接线修复反映到长期记忆 + Anchor 登记。

**Implementation Shape**

文件：
- `docs/superpowers/specs/2026-05-26-mainline-wiring-anchor.md` §3 → §5 迁移
- `claude-progress.txt`（顶部追加新一段 Current focus）
- `feature_list.json`（追加 features[] 一项）
- `verification/last_result.json`（覆写本轮 eval 名）
- `AGENTS.md`（**仅当**改动跨 ≥ 2 个核心点时同步；本计划改动局限于"接线"，不改语义边界 / 四层栈归属 / 优先级 / 三层数据 / 接线契约本身，**不需要**改 AGENTS.md）

**§3 → §5 迁移规则**：

每个完成的 WIRE-XX：
- 从 §3.1/3.2/3.3/3.4 删行
- 在 §5 表格追加一行：`| WIRE-XX | <完成时间> | <commit hash> | <M2 spawn 位置> | <M3 产物证据> | <M-CI / M-Anchor> |`

WIRE-04/07/08 不动。

**Acceptance**

- §5 表格至少 7 行（WIRE-01/02/03/05/06/09/10，10 与 01 共占 1 行也可视为 7 完整 WIRE 中 6 行）
- §3 登记区只剩 WIRE-04/07/08 三行
- claude-progress.txt 顶部"Current focus"段提到 mainline-wiring-fixes commit hash 列表
- feature_list.json 新加 entry `MAINLINE-WIRING-FIXES-2026-05-26`，status `pass_static_runtime_pending` 或 `pass`，引本 plan 路径

**verify**

```
grep -c "^| WIRE-" docs/superpowers/specs/2026-05-26-mainline-wiring-anchor.md  # §3 + §5 总行数应包含本计划完成的 WIRE-XX
git log --oneline master --since=2026-05-26 -- docs/ verification/ claude-progress.txt feature_list.json
```

---

## 实施顺序（依赖图）

```
RP-1 (诊断, blocks RP-7) ─┐
RP-2 (hamming, 独立) ─────┤
RP-3 (fact_stream + log) ─┤
RP-4 (curator trait) ─────┼──→ RP-7 (Step B, 看 RP-1)
RP-5 (frames join) ───────┤
RP-6 (url_visits doc) ────┘
                                      ↓
                                    RP-8 (flywheel sync)
```

并行许可：RP-2 / RP-3 / RP-4 / RP-5 / RP-6 互不依赖（编辑文件不重叠），可分派子 agent 并行；但每条路径**完成 commit 后等 build pass + 静态扫描 pass 再合**，不允许"批量提交"。

RP-7 必须先看 RP-1 跑出来的 cozmio.log，**不允许猜诊断结果**。

RP-8 必须在 RP-1..RP-7 全部 ✓ 之后做。

## 错误处理 / 失败模式

| 失败场景 | 检测 | 行动 |
|---|---|---|
| RP-3 fact_stream 子任务 panic | tokio task 退出 + watch::Receiver 仍 false | main.rs spawn 路径外层 `tokio::spawn(async move { loop { let h = spawn_sampler_loop(..).await; log::error!(..); sleep(5s); }})` 自动重启 |
| RP-4 create_provider 失败（cloud config 字段缺） | curator spawn 内 Err | log::error + skip spawn（不静默 fallback ollama） |
| RP-5 migration 失败（DB 锁 / corrupt） | run_migrations Err | log::error + 不阻塞主进程；下次启动 retry（idempotent，已有 already_done 短路） |
| RP-1 daemon 真的 180s 也不 ready | timeout log + 现有 mark_failed 路径 | 不 retry；进 RP-7 决定下一步 |
| RP-7 选错路径（B2 选了 B3 才能修的事） | M3 比例不达标（< 5:1） | revert 该 commit，回 RP-1 多收一轮诊断 |

## 风险 → 检测映射（Risk → Detection）

| 风险 | 检测方式 | 触发即停 |
|---|---|---|
| RP-2 删阈值后 OCR 队列暴涨 | M3 跑 1 小时 daemon `daemon response timeout` 比例 > 30% | 是；回 RP-7 优先 |
| RP-3 fact_stream 与 main_loop 双 writer 写同一 JSONL | M3 grep 同一 ts 行号 > 1 | 是；revert RP-3，重做 main_loop.rs Sampler 引用清理 |
| RP-4 后 ollama config 用户也跟着挂（trait dispatch 失误） | M3 ollama config 跑 30 分钟 chat HTTP send failed 增多 | 是；revert RP-4 |
| RP-5 migration 跑了但 NULL 行数仍 > 1000 | M3 SQL 查询失败 | 是；DB 层有问题，挂 RP-5 等修 |
| RP-6 doc comment 加了但 grep 找不到 | M2 失败 | 是；不允许 lazily skip |

## 口子词扫描清单（执行者自查必扫）

> 每个 RP commit message + diff 必须不含以下词，违反 = 计划没读完，回 §0：

- "TODO" / "FIXME" / "TBD"（除 RP-3 标注的 `todo!("lift body...")` 临时占位，必须在 RP-3 commit 前替换）
- "可能" / "也许" / "看情况"
- "暂时这样写"
- "稍后修"
- "建议" / "推荐"（在代码注释里出现都算）

## 自我审查清单（A-F 六项）

执行者每完成一个 RP commit 前必须自查：

- **A. 真相对齐**：改动是否符合 Current Truth 描述的真实代码状态？（grep 一遍）
- **B. 边界不越**：是否引入了新模块 / 新 schema / 新工具 / 新 feature flag？（设计 §0 明列"不是"清单）
- **C. 元设计兼容**：Bronze §2（不过滤事实）/ Anchor §2（不假装接好）/ Loop-Tool-Fault §6（不替模型决策）三条逐项过吗？
- **D. M1+M2+M3 证据**：commit 推之前 grep / log / SQL 三件齐吗？
- **E. 静态扫描**：相关 verification/scan_*.ps1 全 pass？（RP-2 加 scan_no_hamming_threshold；RP-4 加 scan_curator_provider_trait）
- **F. flywheel 接续**：本 RP 完不完，但 claude-progress.txt 必须出现"待执行：RP-N"那一行（避免下一会话 cold start）

## 验证段（per mainline-wiring-anchor）

> 每个 RP 的 verify 段已经按 mainline-wiring-anchor §4 五步组织。本节是总聚合 checkpoint：

| 步骤 | 检查 |
|---|---|
| M1（commit） | `git log master --oneline --since=2026-05-26 \| grep -E "WIRE-(01\|02\|03\|05\|06\|09\|10)"` 至少 6 行 |
| M2（spawn） | RP-3 / RP-4 / RP-5 各自的 grep 命中且不在 #[cfg] 块 |
| M3（产物） | cozmio.log 出现 RP-1 / RP-3 / RP-5 的 INFO 行；DB 表行数符合 acceptance |
| M-CI（静态扫描） | `verification/scan_no_hamming_threshold.ps1` PASS；`verification/scan_curator_provider_trait.ps1` PASS；`verification/scan_recall_agent_forbidden.ps1`（已存在）PASS |
| M-Anchor（登记区迁移） | mainline-wiring-anchor §3 中 WIRE-01/02/03/05/06/09/10 行 0 命中；§5 表格至少 6 行新行 |

## 维护规则

**改 plan 触发条件**：
- 设计 §3 任一 WIRE 的修复方向变（执行中发现 anchor 设计的修复路径与代码现实不一致）
- RP-1 诊断结果让 RP-7 选了不同路径 → 改本 plan RP-7 决策树之前的总结，但**不改 RP-7 编号**

**不触发改 plan 的事**：
- 具体函数签名 / 错误消息文本 / migration SQL 写法
- 测试用例数量
- commit message 措辞细节

**用户接受方式**：用户在 chat 里说 "plan ok" 即生效。生效后：
- 调 `subagent-driven-development` 分派 RP-2 / RP-3 / RP-4 / RP-5 / RP-6 并行执行（5 个独立子 agent）
- RP-1 由主 agent 直接执行（短，需要主 agent 后续看诊断决策 RP-7）
- RP-7 主 agent 看完 RP-1 诊断 log 后单独执行
- RP-8 主 agent 收尾

## 一句话标准

> 本计划完成 = mainline-wiring-anchor §3 登记区从 10 条变 3 条（WIRE-04/07/08 留），§5 已就绪清单从 0 行变 ≥ 6 行，每行有 commit + spawn 位置 + 运行时产物 + 静态扫描 + 登记区移动证据。任何一层缺 = 该 WIRE 没接进主线，下个 review 必须打回。
