# B 类代码归档 + M 类整合决策 — 实施计划

Date: 2026-05-25
Status: Locked (Tier 2)
Type: Code reorganization + Architecture decision
Owner: 接手者（不是计划作者）
Time budget: 2-3 days wall clock（不含 M 类决策窗口）

---

## 0. 这个文档是什么

把 `2026-05-25-b-class-code-disposition-audit.md` 审计报告打到 **decision-complete 可执行规格**。

锁完后唯一出路是执行 + 验证。本计划被派给 1-2 个子 agent；执行者**不允许**自己扩范围、不允许动主线代码（fact_stream / screen_memory / recall_agent / memory_curator / agent_query_api / model_call_coordinator）、不允许做 M 类的实际整合（M 类只做"决策准备"，不实施）。

---

## 1. 主线问题

> 项目积累了 ~31,877 行 B 类代码（不含主线）。审计报告分了 4 类：K(12)/M(8)/A(15)/N(1)。
> 这一轮要做：
> 1. **N 类删除**（1 个文件 224 行，零风险）
> 2. **A 类归档**（15 个模块 ~8,218 行 → 移到 `archive/` 子目录用 feature gate 保护，编译干净但保留代码）
> 3. **M 类决策准备**（8 个模块 ~11,766 行 → 不实施整合，只产出"每个 M 类应该怎么并 / 跟主线哪个模块对齐"的决策卡片）

**严格不要做的事**：
- 不动 K 类（保留整合是更长期的事）
- 不实施 M 类整合（决策都没拍板，整合就是瞎干）
- 不动主线代码
- 不删任何 .rs 文件（除了 N 类那 1 个）
- 不改任何 schema / 协议
- 不改 AGENTS.md（已经在我们这个窗口改过）

---

## 2. 必读文件（按顺序）

1. `AGENTS.md` — 项目铁律 + 系统本质 vs 产品入口元设计原则 + 维护规则
2. `docs/superpowers/audits/2026-05-25-b-class-code-disposition-audit.md` — 本计划上游审计报告
3. `cozmio/src-tauri/src/main.rs` 第 1-280 行 — `mod` 声明 + `manage` + `invoke_handler` 列表
4. `cozmio/src-tauri/Cargo.toml` — 看现有 features 配置，本计划要新增 `legacy` feature
5. `cozmio/src-tauri/src/lib.rs` — 确认主线 lib crate 的 `pub mod` 列表
6. `cozmio/src-tauri/src/components/` — 前端引用的 Tauri command 列表（grep 用）

---

## 3. Flywheel Bootstrap

flywheel 完整：
- `claude-progress.txt` ≥ 1700 行 ✓
- `feature_list.json` ✓
- `verification/last_result.json` ✓
- `AGENTS.md` ✓（含元设计原则）
- 上游审计 ✓

---

## 4. Current Truth（基于真实 grep / git log，不是猜的）

### 4.1 git 状态

最近 commit：
```
d0a240f8 test(ocr): update GPU install result
c10ab35c feat(ocr): add capture_probe + cozmio_eval bins + OCR runtime benchmarks
2e644654 test(verification): add bench runs, e2e tests, probes, scripts, and trace utilities
7d4e51af docs: add plans, specs, handoffs, and research docs
1773648e feat(web): update downloads API, email service, site-config + add updates route
```

工作树干净。

### 4.2 main.rs 真实结构

`mod` 声明集中在 line 3-58：

```rust
mod agent_query_api;
mod app_running;
mod autonomy;                      // ← A 类
mod built_in_source_adapter;       // ← K 类
mod chat_commands;
mod claude_code_observer;          // ← K 类
mod commands;
mod config;
mod context_compiler;              // ← A 类
mod daily_dream;                   // ← M 类
mod daily_dream_commands;          // ← M 类
mod decision_queue;                // ← A 类
mod eval_commands;
mod evaluation;                    // ← K 类
#[cfg(test)] mod executor;         // ← A 类（已 cfg test）
mod executor_adapter;              // ← A 类
mod executor_suggestion_commands;  // ← A 类
mod experience_recorder;           // ← M 类
mod fact_stream;                   // 主线
mod ledger;                        // ← K 类
mod logging;
mod main_loop;
mod memory_commands;
mod memory_compaction;             // ← M 类
mod memory_consolidation;          // ← M 类
mod memory_curator;                // 主线
mod memory_layers;                 // ← K 类
mod memory_protocol;               // ← M 类
mod mini_window;                   // ← K 类
mod model_call_coordinator;        // 主线
mod model_client;
mod notification_manager;
mod popup_tool;                    // ← A 类
mod prompt_context;                // ← A 类
mod protocol_handler;
mod recall_agent;                  // 主线
mod recovery;                      // ← A 类
mod relay_bridge;
mod resonance;                     // ← M 类
mod run_guide;                     // ← K 类
mod runtime_state;
mod scene_packet;                  // ← K 类
mod screen_memory;                 // 主线
mod self_iteration;                // ← A 类
mod session_episode;               // ← K 类
mod shadow_mode;                   // ← A 类
mod task_context_protocol;         // ← A 类
mod task_proposal_commands;        // ← A 类
mod toast_verification;            // ← N 类
mod trace_ledger;                  // ← K 类
mod tray;
mod types;
mod ui_state;
mod updater;
mod window_monitor;
```

注意：`commands.rs` (line 220-221) 内部 `use shadow_mode::{...}` 和 `use task_proposal_commands::{...}` —— A 类被 commands 模块依赖，归档时要一并处理。

`.manage(autonomy::AutonomyState::new())` 在 line 263 —— A 类的进程级 state，**直接删会让启动 panic**，必须用 cfg 保护。

`invoke_handler` 列表（line 265+）注册了 ~100 个 Tauri command，其中 ~30 个来自 A 类模块（autonomy / decision_queue / shadow / task_proposal / executor_adapter / executor_suggestion / recovery）。

### 4.3 N 类真相

`toast_verification.rs` 224 行。doc comment 自称 "ONLY for technical verification - does NOT connect to real task flow"。

grep `toast_verification` 在 main.rs 中：
- `mod toast_verification;`（line 52）
- `invoke_handler!` 含 `send_verification_toast / get_verification_result / reset_verification`（line 280-282 附近）
- `commands.rs` 可能也有引用

需要执行者跑一遍 grep 确认所有引用点。

### 4.4 现有 Cargo.toml feature 配置

执行者需要先读 `cozmio/src-tauri/Cargo.toml` 看 `[features]` 段是否已有定义。如果没有，本计划新建：

```toml
[features]
default = ["legacy"]   # 默认仍编译 legacy 让现有 UI 不崩
legacy = []
```

Cargo `cfg(feature = "legacy")` 用法标准。

---

## 5. RP 列表

| RP | 名称 | 文件触及 | 估时 | 依赖 |
|---|---|---|---|---|
| RP-1 | N 类删除（toast_verification）| `toast_verification.rs` + `main.rs` + 前端可能 | 30min | 无 |
| RP-2 | 新增 `legacy` feature + `archive/` 子目录 | `Cargo.toml` + `main.rs` mod 声明 + 创建子目录 | 1h | 无 |
| RP-3 | A 类 15 模块迁移到 archive/ + 用 cfg(feature="legacy") 保护所有 invoke_handler 注册 | 15 个 .rs 文件移动 + `main.rs` cfg 包裹 + `commands.rs` cfg 包裹 | 4-6h | RP-2 |
| RP-4 | M 类 8 模块决策卡片 — 给每个 M 类写一份"应该怎么整合"的决策 markdown | `docs/superpowers/decisions/2026-05-25-m-class-integration-cards/` 8 份 md | 2-3h | 无（与 RP-1/2/3 并行） |
| RP-5 | 验证 + 提交：`cargo build` 默认 / `cargo build --no-default-features` / 实机启动桌面端确认 UI 不崩 | `verification/last_result.json` + `claude-progress.txt` + git commit | 1h | RP-1 + RP-2 + RP-3 + RP-4 |

**RP-1 / RP-4 可与 RP-2/3 并行**。RP-5 必须最后。

---

## RP-1: N 类删除（toast_verification）

### 目标

删除 `toast_verification.rs`（224 行）+ 所有引用点。

### Current Truth

见 §4.3。需要 grep 出全部引用。

### Implementation Shape

#### Step 1: 全仓库 grep 引用点

```powershell
cd D:\C_Projects\Agent\cozmio
$pattern = 'toast_verification|send_verification_toast|get_verification_result|reset_verification'
Get-ChildItem -Recurse -Include *.rs,*.js,*.ts,*.json -ErrorAction SilentlyContinue |
    Select-String -Pattern $pattern -SimpleMatch:$false |
    Format-Table Path, LineNumber, Line -AutoSize
```

**预期匹配位置**：
- `cozmio/src-tauri/src/toast_verification.rs` 自身
- `cozmio/src-tauri/src/main.rs` `mod` 声明 + invoke_handler 注册
- `cozmio/src-tauri/src/commands.rs` 可能有 `pub use` 或直接定义的 command
- 前端 `cozmio/src-tauri/src/components/**/*.js` 可能有 invoke 调用（如有，**停止 RP-1** 并上报，因为前端在用就不是纯死代码）

#### Step 2: 确认前端无依赖

```powershell
Get-ChildItem cozmio/src-tauri/src/components -Recurse -Include *.js |
    Select-String -Pattern 'send_verification_toast|get_verification_result|reset_verification|toast_verification' -SimpleMatch:$false
```

**判定**：
- 0 匹配 → 进 Step 3
- ≥ 1 匹配 → **立即停止 RP-1**，把匹配位置写进报告上报。前端如果在调，说明审计判定 N 错了，要重新评估为 K 或 A

#### Step 3: 删除 + 清引用

1. `delete_file cozmio/src-tauri/src/toast_verification.rs`
2. `main.rs` 删 `mod toast_verification;` 一行
3. `main.rs` 删 invoke_handler 列表里 `send_verification_toast / get_verification_result / reset_verification` 三行（如有）
4. `commands.rs` 删相关 `pub use` 或 command 定义（按 Step 1 结果）

#### Step 4: 编译验证

```powershell
cd cozmio/src-tauri
cargo build -p cozmio --bin cozmio 2>&1 | Select-Object -Last 30
```

预期 `Finished` 无错。

### 完成标志

- [ ] `toast_verification.rs` 不存在
- [ ] `cargo build` 退出 0
- [ ] 全仓库 0 引用 `toast_verification` / `send_verification_toast` / `get_verification_result` / `reset_verification`

### 自我审查（A-F）

- A. 改动数量：删 1 文件 + 改 2-3 文件
- B. 决策已锁：前端有引用就停，没引用就删
- C. 不破坏现有：没人在用
- D. 不引入语义字段
- E. 测试覆盖：cargo build
- F. 用户体验：N/A（功能本来就没接通）

---

## RP-2: 新增 `legacy` feature + `archive/` 子目录

### 目标

为 RP-3 的 A 类归档准备基础设施：`Cargo.toml` 加 `legacy` feature（默认开启，向下兼容），src 加 `archive/mod.rs`。

### Current Truth

执行者首先读 `cozmio/src-tauri/Cargo.toml` 看 `[features]` 段当前内容。

### Implementation Shape

#### Step 1: 修改 `Cargo.toml`

定位 `[package]` 段后、`[dependencies]` 段前，加（或扩展现有 `[features]`）：

```toml
[features]
default = ["legacy"]
# `legacy` gates the archived "popup + executor dispatch" stack (autonomy /
# decision_queue / shadow_mode / executor / task_proposal_commands /
# popup_tool / prompt_context / context_admission / context_compiler /
# task_context_protocol / recovery / executor_adapter /
# executor_session_registry / executor_suggestion_commands /
# self_iteration). These modules implement the v0 "model judges +
# popup + executor dispatch" flow and are kept compilable so the
# legacy desktop UI keeps working, but they do NOT participate in
# the active main line (fact_stream + screen_memory + recall_agent
# + memory_curator). To compile a clean main-line-only binary:
#   cargo build --no-default-features
legacy = []
```

如果 `[features]` 已存在，**只添加 `legacy = []`** 并把 `default` 改为含 `legacy`，**不删除已有 feature**。

#### Step 2: 创建 `cozmio/src-tauri/src/archive/mod.rs`

```rust
//! Archived legacy modules.
//!
//! Modules under this directory implement the v0 "model judgment + popup
//! + executor dispatch" product flow. They compile only when the
//! `legacy` feature is on (which is the default to preserve the
//! current desktop UI).
//!
//! Main-line modules (fact_stream / screen_memory / recall_agent /
//! memory_curator / agent_query_api / model_call_coordinator) live
//! at `cozmio/src-tauri/src/` top level and are NOT archived.
//!
//! When the v0 flow is reactivated (post Memory Curator v2 +
//! Recall Agent maturation), some of these will be reclaimed back
//! into the main line. See
//! `docs/superpowers/audits/2026-05-25-b-class-code-disposition-audit.md`
//! for the disposition table.

pub mod autonomy;
pub mod context_admission;
pub mod context_compiler;
pub mod decision_queue;
pub mod executor;
pub mod executor_adapter;
pub mod executor_session_registry;
pub mod executor_suggestion_commands;
pub mod popup_tool;
pub mod prompt_context;
pub mod recovery;
pub mod self_iteration;
pub mod shadow_mode;
pub mod task_context_protocol;
pub mod task_proposal_commands;
```

注意：`context_admission` 和 `executor_session_registry` 在审计里 **没有显式列在 mod.rs 顶层**，但都是 A 类。RP-3 要确认它们目前的 mod 声明位置（可能是 `mod` 文件而不是单文件）。

### 完成标志

- [ ] `Cargo.toml` 含 `[features]` 且 `legacy` 在 default
- [ ] `cozmio/src-tauri/src/archive/mod.rs` 存在
- [ ] `cargo build`（默认 features）通过
- [ ] `cargo build --no-default-features` 应该**还编译不过**（还没把 mod 移过来），所以这一步不要求 no-default 通过——RP-3 完成才要求

### 自我审查（A-F）

- A. 改动数量：1 个 Cargo.toml + 1 个新 mod.rs
- B. 决策已锁：feature 名 `legacy`、默认开启、mod.rs 列 15 个模块名
- C. 不破坏现有：default features 包含 legacy，行为不变
- D. 不引入语义字段
- E. 测试覆盖：cargo build 默认配置
- F. 用户体验：无变化

---

## RP-3: A 类 15 模块迁移到 archive/ + 全部 cfg gating

### 目标

把 15 个 A 类 .rs 文件 / 子目录从 `src/` 移到 `src/archive/`，并在 `main.rs` / `commands.rs` 等所有引用点加 `#[cfg(feature = "legacy")]` 守卫。

`cargo build` 默认（含 legacy）必须通过；`cargo build --no-default-features` 也必须通过（确认主线不依赖任何 A 类）。

### Current Truth

15 个 A 类模块：

```
autonomy.rs                       (203 lines)
context_admission.rs              (165)
context_compiler.rs               (132)
decision_queue.rs                 (394)
executor.rs                       (243)  ← 已是 #[cfg(test)]
executor_adapter.rs               (903)
executor_session_registry.rs      (273)
executor_suggestion_commands.rs   (98)
popup_tool.rs                     (116)
prompt_context/                   (1645 dir)
recovery.rs                       (747)
self_iteration.rs                 (693)
shadow_mode.rs                    (807)
task_context_protocol.rs          (604)
task_proposal_commands.rs         (438)
```

引用点（基于 §4.2 grep）：
- `main.rs` 中 `mod` 声明（15 处，注意 `executor` 已是 `#[cfg(test)] mod executor;`）
- `main.rs::commands` 内部 `use shadow_mode::{...}` + `use task_proposal_commands::{...}`
- `main.rs::manage(autonomy::AutonomyState::new())` 第 263 行
- `main.rs::invoke_handler!` 列表 ~30 个 command（autonomy::* / decision_queue::* / recovery::* / executor_suggestion_commands::* / shadow_mode::* / task_proposal_commands::* / 等）
- 可能还有：lib.rs / 其他 *.rs 文件 cross-reference

### Implementation Shape

#### Step 1: 用 `git mv` 物理移动文件（保留 git history）

```powershell
cd D:\C_Projects\Agent\cozmio
git mv cozmio/src-tauri/src/autonomy.rs              cozmio/src-tauri/src/archive/autonomy.rs
git mv cozmio/src-tauri/src/context_admission.rs     cozmio/src-tauri/src/archive/context_admission.rs
git mv cozmio/src-tauri/src/context_compiler.rs      cozmio/src-tauri/src/archive/context_compiler.rs
git mv cozmio/src-tauri/src/decision_queue.rs        cozmio/src-tauri/src/archive/decision_queue.rs
git mv cozmio/src-tauri/src/executor.rs              cozmio/src-tauri/src/archive/executor.rs
git mv cozmio/src-tauri/src/executor_adapter.rs      cozmio/src-tauri/src/archive/executor_adapter.rs
git mv cozmio/src-tauri/src/executor_session_registry.rs cozmio/src-tauri/src/archive/executor_session_registry.rs
git mv cozmio/src-tauri/src/executor_suggestion_commands.rs cozmio/src-tauri/src/archive/executor_suggestion_commands.rs
git mv cozmio/src-tauri/src/popup_tool.rs            cozmio/src-tauri/src/archive/popup_tool.rs
git mv cozmio/src-tauri/src/prompt_context          cozmio/src-tauri/src/archive/prompt_context
git mv cozmio/src-tauri/src/recovery.rs              cozmio/src-tauri/src/archive/recovery.rs
git mv cozmio/src-tauri/src/self_iteration.rs        cozmio/src-tauri/src/archive/self_iteration.rs
git mv cozmio/src-tauri/src/shadow_mode.rs           cozmio/src-tauri/src/archive/shadow_mode.rs
git mv cozmio/src-tauri/src/task_context_protocol.rs cozmio/src-tauri/src/archive/task_context_protocol.rs
git mv cozmio/src-tauri/src/task_proposal_commands.rs cozmio/src-tauri/src/archive/task_proposal_commands.rs
```

#### Step 2: 改 `main.rs` 顶部 mod 声明

删除 line 3-58 范围内的 15 个 A 类 `mod` 声明，替换为：

```rust
#[cfg(feature = "legacy")]
mod archive;
```

注意：`mod executor;` 当前已经是 `#[cfg(test)] mod executor;` —— 移到 `archive/` 后，archive/mod.rs 里也要保留 `#[cfg(test)] pub mod executor;` 保留语义。

#### Step 3: 改 `main.rs::commands` 模块（line 186 附近）

找到 `mod cozmio { ... }` 和 `use shadow_mode::{...}`、`use task_proposal_commands::{...}`：

```rust
// 改前：
use shadow_mode::{
    accept_shadow_proposal_command, ...
};

// 改后：
#[cfg(feature = "legacy")]
use crate::archive::shadow_mode::{
    accept_shadow_proposal_command, ...
};
```

#### Step 4: 改 `main.rs::manage(autonomy::AutonomyState::new())`

```rust
// 改前：
.manage(AppState::new())
.manage(autonomy::AutonomyState::new())

// 改后：
.manage(AppState::new())
```

加 cfg 包裹：
```rust
.manage(AppState::new());
#[cfg(feature = "legacy")]
let builder = builder.manage(crate::archive::autonomy::AutonomyState::new());
```

或者更干净的写法：在 builder 链上用 cfg。**子 agent 自己选最不破坏现有结构的写法**。

#### Step 5: 改 `main.rs::invoke_handler!` 列表

把 ~30 个 A 类 command 用 cfg 拆分成两段：

```rust
let handler_main = tauri::generate_handler![
    // 主线 + K 类 + M 类（约 70 个）
    get_config, save_config, ..., recall_close_session,
];

#[cfg(feature = "legacy")]
let handler_legacy = tauri::generate_handler![
    autonomy::get_autonomy_config,
    decision_queue::list_decisions,
    // ...剩下 ~30 个 A 类
];

// builder 上用：
let builder = tauri::Builder::default()
    .invoke_handler(handler_main);
#[cfg(feature = "legacy")]
let builder = builder.invoke_handler(handler_legacy);
```

注意：`tauri::Builder` 一次只能 `invoke_handler` 一次。**实际写法以 Tauri 2 真实 API 为准**——子 agent 必须先看 `tauri::Builder::invoke_handler` 文档，可能要把 legacy commands 也合到 main 列表里再用 cfg gate 每行。

最简方案：保持单 invoke_handler!，每行加 cfg：

```rust
.invoke_handler(tauri::generate_handler![
    get_config, save_config, ...,                          // 主线 + K
    #[cfg(feature = "legacy")] autonomy::get_autonomy_config,
    #[cfg(feature = "legacy")] autonomy::set_autonomy_mode,
    // ...
])
```

`tauri::generate_handler!` 是否支持 inline cfg —— **子 agent 必须先验证**，不支持就用上面的 builder 拆分写法。

#### Step 6: 编译验证两种 features 配置

```powershell
cd D:\C_Projects\Agent\cozmio\cozmio\src-tauri

# 默认（含 legacy）必须过
cargo build -p cozmio --bin cozmio 2>&1 | Select-Object -Last 30

# no-default-features 也必须过（证明主线不依赖任何 A 类）
cargo build -p cozmio --bin cozmio --no-default-features 2>&1 | Select-Object -Last 30
```

**两种都通过**才算完成。**no-default-features 编译失败 = 主线某处依赖了 A 类**——必须找出来上报，不能强行加 cfg 绕。

### 测试要求

不需要新自动化测试。本 RP 是结构调整，编译通过就是测试。

### Key Path Tracing

```
git mv 15 个文件 → src/archive/
↓
main.rs:
  - 删除 15 个 mod 声明
  - 加 #[cfg(feature="legacy")] mod archive;
  - cfg-gate 所有 use crate::archive::*
  - cfg-gate manage(AutonomyState::new())
  - cfg-gate invoke_handler! 中 ~30 个 A 类 command
↓
cargo build (default = legacy on) → 编译通过（行为不变）
cargo build --no-default-features  → 编译通过（主线干净）
```

### 完成标志

- [ ] 15 个 .rs 文件 + 1 个目录在 `src/archive/` 下
- [ ] `src/archive/mod.rs` 列出 15 个 pub mod
- [ ] `main.rs` 顶部 mod 声明删除了对应 15 行
- [ ] `cargo build`（默认）通过
- [ ] `cargo build --no-default-features` 通过
- [ ] `git diff --stat` 主要是 rename + cfg 加法，没有 logic 改动

### 自我审查（A-F）

- A. 改动数量：15 个文件 git mv + main.rs ~50 行改动 + commands.rs ~10 行改动 + 1 个 archive/mod.rs
- B. 决策已锁：feature 名 / cfg 守卫位置 / 默认开启行为
- C. 不破坏现有：默认 legacy 开启，前端 UI 仍能调到所有 A 类 command
- D. 不引入语义字段
- E. 测试覆盖：两种 feature 配置都要 build 过
- F. 用户体验：默认无变化；想要主线干净 build 就加 `--no-default-features`

### 失败兜底

如果 `cargo build --no-default-features` 失败，说明主线某处依赖了 A 类。**不要**强行加 cfg 把主线代码也 gate 掉。**正确做法**：
1. 找出依赖位置（编译错误会指出来）
2. 报告给计划制定者
3. 这意味着审计错把 K/M 当成 A，需要重新分类

---

## RP-4: M 类 8 模块决策卡片

### 目标

给每个 M 类模块写一份"应该怎么整合"的决策 markdown。**不实施整合**——决策都没拍板。

输出 8 个文件到 `docs/superpowers/decisions/2026-05-25-m-class-integration-cards/`。

### Current Truth

8 个 M 类模块（来自审计）：

| 模块 | 大小 | 应迁移到 |
|---|---|---|
| `experience_recorder.rs` | 739 | 待评估：fact_stream 输入管道 OR memory_curator consumption |
| `resonance.rs` | 312 | recall_agent 工具层（grep_memory / search_memory） |
| `memory_protocol.rs` | 790 | memory_curator |
| `memory_compaction.rs` | 1415 | memory_curator dream 阶段 |
| `daily_dream.rs` | 474 | memory_curator dream 阶段 |
| `daily_dream_commands.rs` | 153 | 随 daily_dream 迁移 |
| `distill_commands/` | 1980 | 待评估：替换为 curator 内置 backend OR 保留为可插拔 |
| `memory_consolidation/` | 2574 | 核心迁移目标，废弃 cozmio.db 路径 |

### Implementation Shape

每个 M 类模块产出一份决策卡（markdown 文件），路径：
```
docs/superpowers/decisions/2026-05-25-m-class-integration-cards/<module-name>.md
```

每张卡片严格按以下模板：

```markdown
# M-Card: <模块名>

Date: 2026-05-25
Status: Decision pending
Source: docs/superpowers/audits/2026-05-25-b-class-code-disposition-audit.md
Module: cozmio/src-tauri/src/<path>
Lines: <N>

## 1. 这个模块做什么（机械描述，不主观判断）

读 doc comment + pub fn/struct 列表，3-5 句话描述。

## 2. 跟主线哪个模块功能重叠

对照主线 6 个模块（fact_stream / screen_memory / recall_agent / memory_curator /
agent_query_api / model_call_coordinator）逐个看，找出**功能重叠**或**数据流交叉**的位置。

## 3. 数据流对比

老路径（M 类当前实现）：
```
<input> → <处理> → <存储位置>
```

新路径（主线对应实现）：
```
<input> → <处理> → <存储位置>
```

## 4. 整合方向选项（A/B/C，至少 2 个）

### 选项 A: 直接替换
将 <M 类模块> 的功能完全由 <主线模块> 接管。
- 优点：架构干净
- 缺点：可能丢失 <某能力>
- 工作量：约 X 小时

### 选项 B: 数据迁移 + 保留接口
将 <M 类模块> 的旧 DB / 文件迁移到主线格式，但保留向后兼容接口一段时间。
- 优点：渐进
- 缺点：双写一段时间
- 工作量：约 X 小时

### 选项 C: 拆出可复用部分
将 <M 类模块> 中的 <某函数 / 某结构> 拆为通用 lib，主线和 archive 都可用。
- ...

## 5. 决策依据

按 AGENTS.md "系统本质 vs 产品入口" 原则：
- 系统本质层影响：...
- 产品入口层影响：...
- 元设计原则违规风险：...

## 6. 推荐选项

<推荐 A/B/C 之一> ，理由：...

## 7. 阻塞条件

实施前必须先满足：
- [ ] memory_curator v2 hardening 完成（Plan 2026-05-24-memory-curator-v2）
- [ ] GPU 加速完成（Plan 2026-05-24-gpu-acceleration）
- [ ] 至少 N 天真实用户使用，积累 trace 数据

## 8. 不做整合的代价

如果**不**整合（保留双轨）会怎样：
- 数据双写
- 维护成本翻倍
- ...

## 9. 用户决策签字

[ ] 选项 <X> 被批准，可以开始实施。
[ ] 选项 <X> 被批准，但等到 <某条件> 满足后实施。
[ ] 拒绝所有选项，保留双轨。

签字日期：____
```

#### 卡片清单

子 agent 需产出这 8 张：

1. `experience-recorder.md`
2. `resonance.md`
3. `memory-protocol.md`
4. `memory-compaction.md`
5. `daily-dream.md`（合并 daily_dream + daily_dream_commands）
6. `distill-commands.md`
7. `memory-consolidation.md`
8. `INDEX.md` — 一页表格汇总 8 张卡片的状态 / 推荐选项 / 阻塞条件

### 测试要求

不需要测试。这是文档产物。验证标准：

- [ ] 8 张卡片全部存在
- [ ] 每张卡片所有 9 个章节都填了内容
- [ ] 每张卡片至少给 2 个选项 + 1 个推荐
- [ ] INDEX.md 一页能看完所有 M 类整合状态

### 完成标志

- [ ] `docs/superpowers/decisions/2026-05-25-m-class-integration-cards/` 目录存在
- [ ] 8 张卡片 + 1 个 INDEX 共 9 个 .md 文件落盘
- [ ] 用户读 INDEX 一页就能拍板

### 自我审查（A-F）

- A. 改动数量：9 个新 markdown
- B. 决策已锁：模板严格 / 章节固定 / 选项至少 2 个
- C. 不破坏现有：纯文档
- D. 不引入语义字段
- E. 测试覆盖：N/A
- F. 用户体验：用户拿到一份"M 类怎么处置"的决策清单

---

## RP-5: 验证 + 提交

### 目标

RP-1/2/3/4 全部完成后，跑完整验证 + 更新 flywheel 文件 + git commit。

### Implementation Shape

#### Step 1: 多配置编译

```powershell
cd D:\C_Projects\Agent\cozmio\cozmio\src-tauri

# 默认（含 legacy）
cargo build -p cozmio --bin cozmio 2>&1 | Select-Object -Last 30

# no-default-features
cargo build -p cozmio --bin cozmio --no-default-features 2>&1 | Select-Object -Last 30

# 测试
cargo test -p cozmio 2>&1 | Select-Object -Last 50
```

三个都必须通过。

#### Step 2: 实机启动桌面端验证 UI

```powershell
# 启动 dev 模式
cd cozmio/src-tauri
npx tauri dev
```

子 agent 用 `control_pwsh_process action=start` 启动这条命令，等 30 秒。

**实机检查清单**：
- [ ] 桌面端窗口正常启动
- [ ] sidebar 能切换到 Sessions / Settings
- [ ] StatusPanel 不报错（不要求点按钮真触发，只要求 UI 渲染不崩）
- [ ] cozmio.log 末尾没有 "module not found" / "command not found" 类错误

不要求**点击 A 类的 UI 按钮真的工作**——legacy 默认开启所以应该工作，但本 RP 不验证业务逻辑。

#### Step 3: 更新 flywheel

`verification/last_result.json` 追加：

```json
{
  "eval_name": "b_class_archive_2026-05-25",
  "generated_at": "2026-05-25T<HH:MM>:00Z",
  "status": "pass",
  "scope": "N 类删除 + A 类归档到 archive/ + legacy feature gating + M 类决策卡片",
  "rp_summary": {
    "rp_1_n_class_delete": "PASS — toast_verification.rs 删除",
    "rp_2_legacy_feature": "PASS — Cargo.toml + archive/mod.rs",
    "rp_3_a_class_archive": "PASS — 15 模块迁移 + cargo build 双配置通过",
    "rp_4_m_class_cards": "PASS — 8 张决策卡片 + INDEX 落盘",
    "rp_5_verification": "PASS — 桌面端启动验证通过"
  },
  "files_touched": [
    "cozmio/src-tauri/Cargo.toml",
    "cozmio/src-tauri/src/main.rs",
    "cozmio/src-tauri/src/archive/<15 modules>",
    "docs/superpowers/decisions/2026-05-25-m-class-integration-cards/<8 cards + INDEX>"
  ]
}
```

`feature_list.json` 加 `B-CLASS-ARCHIVE-2026-05-25` 条目。

`claude-progress.txt` Current focus 加：
```
- B 类代码归档 + M 类决策卡片 COMPLETE (2026-05-25):
  N 类删 1 个文件 224 行；A 类 15 模块迁移到 src/archive/ 用 cfg(feature="legacy") 守卫；
  cargo build 默认 + --no-default-features 双通过；M 类 8 张决策卡片落盘等用户拍板。
```

#### Step 4: git commit + push

```powershell
git add -A
git status  # 确认改动符合预期
git commit -m "[AGENTS.md] refactor: archive A-class modules under cfg(legacy) + N-class delete + M-class decision cards"
# 不 push，等用户审 commit
```

### 完成标志

- [ ] `cargo build` 默认 + `--no-default-features` 都通过
- [ ] `cargo test -p cozmio` 通过
- [ ] 桌面端 dev 启动 UI 不崩
- [ ] `verification/last_result.json` 更新
- [ ] `feature_list.json` + `claude-progress.txt` 更新
- [ ] git commit 落到本地（不 push）

### 自我审查（A-F）

- A. 改动数量：3 个 metadata 文件 + 1 个 git commit
- B. 决策已锁：commit message 含 [AGENTS.md] 前缀（因 ≥ 2 点改动）
- C. 不破坏现有：纯收尾
- D. 不引入语义字段
- E. 测试覆盖：cargo build x2 + cargo test + 实机启动
- F. 用户体验：拿到一份完整 verification 凭证

---

## 6. 落地顺序

```
RP-1 (N delete) ─┐
RP-2 (feature)  ─┤
RP-4 (M cards)  ─┴── 三个并行（不同对象）
                          ↓
                      RP-3 (A archive)  ← 串行，依赖 RP-2
                          ↓
                      RP-5 (verify+commit)
```

执行者用 `subagent-driven-development` skill：
- **3 个并行子 agent**：RP-1 / RP-2 / RP-4
- **1 个串行子 agent**：RP-3（依赖 RP-2 的 archive/mod.rs + Cargo.toml feature）
- **1 个串行子 agent**：RP-5

---

## 7. Risk → Detection 映射

| 风险 | 何时暴露 | Detection |
|---|---|---|
| RP-1 toast_verification 前端在用 | grep 出 ≥ 1 匹配 | RP-1 Step 2 设了 stop gate |
| RP-2 已有 [features] 段被覆盖 | 旧 feature 失效 | 子 agent 必须先读再写 |
| RP-3 主线意外依赖 A 类 | --no-default-features 编译错 | 编译错误指出位置 → 上报 |
| RP-3 tauri::generate_handler! 不支持 inline cfg | RP-3 编译错 | 切换到 builder 拆分写法（spec 里写了备选） |
| RP-3 manage(AutonomyState) 删了启动 panic | 实机 cargo run 崩 | RP-5 实机验证捕获 |
| RP-4 M 卡片质量太差用户拍不了板 | 用户读完仍不知选哪个 | spec 强制每张卡 2+ 选项 + 推荐 + 阻塞条件 |
| RP-3 git mv 丢了 history | git log 看不到旧文件 | git mv 标准操作不会丢；commit 后 verify |
| RP-5 cargo test 因 [cfg(test)] mod executor 失败 | 测试编译错 | archive/mod.rs 保留 #[cfg(test)] pub mod executor; |

---

## 8. 口子词扫描清单

```powershell
cd D:\C_Projects\Agent\cozmio
$forbidden = @(
    'importance', 'is_oscillating', 'is_focused', 'just_arrived',
    'last_switch_direction', 'stuck', 'task_stage', 'user_intent',
    'workspace_hint', 'urgency', 'auto_remember_model_output'
)
$diffFiles = git diff --name-only HEAD~3..HEAD
foreach ($w in $forbidden) {
    foreach ($f in $diffFiles) {
        if (Test-Path $f) {
            $hits = Select-String -Path $f -Pattern $w -SimpleMatch -ErrorAction SilentlyContinue
            if ($hits) { Write-Error "FORBIDDEN WORD '$w' in $f"; exit 1 }
        }
    }
}

# Scope 出格保护
foreach ($f in $diffFiles) {
    $allowed = (
        $f -match '^(cozmio/src-tauri/(Cargo\.toml|src/archive/|src/main\.rs|src/commands\.rs|src/toast_verification\.rs)' +
        '|verification/last_result\.json' +
        '|claude-progress\.txt' +
        '|feature_list\.json' +
        '|docs/superpowers/(plans|decisions)/2026-05-25-)'
    )
    if (-not $allowed) {
        Write-Error "OUT OF SCOPE: $f"
        exit 1
    }
}
```

注：本计划允许动 commands.rs 因为 §4.2 已确认 commands 模块依赖 shadow_mode / task_proposal_commands。

---

## 9. 自我审查（计划层面 A-F）

- A. **每个 RP 可独立交付**：✅ RP-1/2/4 并行；RP-3 依赖 RP-2；RP-5 串行
- B. **没给执行者留决策熵**：每步给死命令 + cfg 写法 + 失败兜底 + 编译验证
- C. **可并行**：3 个并行 + 2 个串行
- D. **不改 spec 既有概念**：4 份屏幕记忆 spec / 主线协议全部不动
- E. **挂得上 flywheel**：RP-5 更新所有 metadata 文件
- F. **整体闭环**：RP-3 完成时 cargo build 双配置都过 = 主线干净 + 默认行为不变 = 完整凭证

---

## 10. Done Criteria（全部满足才算完）

- [ ] RP-1: toast_verification.rs 删 + 引用清干净 + cargo build 通过
- [ ] RP-2: Cargo.toml `legacy` feature + `archive/mod.rs` 落盘 + 默认 cargo build 通过
- [ ] RP-3: 15 个 A 类模块在 `src/archive/` + cargo build 默认 + --no-default-features 双通过
- [ ] RP-4: 8 张 M 卡片 + 1 个 INDEX 落到 `docs/superpowers/decisions/2026-05-25-m-class-integration-cards/`
- [ ] RP-5: cargo test 通过 + 桌面端 dev 启动 UI 不崩 + metadata 三件套更新 + git commit
- [ ] §8 口子词扫描通过
- [ ] §8 scope 出格扫描通过
- [ ] AGENTS.md 同步（已经在我们这个窗口改过——执行者**只验证**不再改）

---

## 11. Out of Scope（明确不做的事）

- **不动 K 类**（保留整合是更长期的事，需要逐个想清楚怎么整合到主线）
- **不实施 M 类整合**（仅产出决策卡片，等用户拍板）
- **不动 A 类内部代码**（仅迁移位置 + 加 cfg gate，不改 logic）
- **不动主线代码**（fact_stream / screen_memory / recall_agent / memory_curator / agent_query_api / model_call_coordinator）
- **不删 K/M 类任何文件**
- **不改任何 schema / 协议**
- **不改前端**（前端调用的 A 类 command 在 legacy 默认开启时仍然能调到）
- **不阻塞** v2 hardening / GPU plan / OCR 独立线
- **不部署到 cozmio.net**

---

## 12. Glossary

- **K/M/A/N 分类**：来自 2026-05-25 审计，K=保留 / M=重构迁移 / A=归档 / N=删
- **legacy feature**：Cargo.toml 中的 cfg feature 标志，默认开启保留 v0 行为；`--no-default-features` 关闭
- **A 类归档**：物理移到 `src/archive/` + 用 `#[cfg(feature = "legacy")]` 守卫所有引用，编译时可选择不编
- **M 卡片**：每个 M 类模块的"应该怎么整合"决策 markdown，9 章节模板，等用户拍板
- **系统本质 vs 产品入口**：AGENTS.md 第二硬约束。本计划严格只动归档 / 文档，不碰主线（系统本质层）也不碰前端入口（产品入口层）

---

## 13. Tier 锁定

本计划是 **Tier 2（锁定计划）**。

理由：
- 多文件结构调整（15 个 .rs 物理位置变化）
- Cargo features schema 改动
- Tauri 2 generate_handler 行为依赖
- 双配置编译验证
- 桌面 UI 实机验证

不允许跳过任何 RP。

---

## 14. 衔接

本计划锁定后：

- 执行者用 `subagent-driven-development` skill：
  - **3 个并行子 agent**：RP-1 / RP-2 / RP-4
  - **1 个串行子 agent**：RP-3（要 RP-2 完成）
  - **1 个串行子 agent**：RP-5（要 RP-1+2+3+4 完成）
- 每个 RP 完工时用 `verification-before-completion` skill 跑各自 Done Criteria
- RP-5 完成后用户审 git diff，审过再 push

**对其他计划的影响**：
- v2 hardening plan：不阻塞（v2 改 memory_curator，本计划不动 memory_curator）
- GPU plan：不阻塞（GPU 改环境配置 + bench.rs，本计划不动）
- OCR 独立线：不阻塞

**M 类卡片产出后**：
用户拍板每张卡的"选项 A/B/C"。每张卡片单独立项一个 plan 实施整合。**不要**把 8 个 M 类合到一个 plan 里——每个都是一个独立的迁移工程。
