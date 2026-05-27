# 旧主动性 / 决策 / 记忆 v1 模块退役计划

Date: 2026-05-27
Type: Tier 2 计划(13 模块 archive,影响 main.rs / commands / front-end IPC)
Status: Drafted, awaiting user accept

## Anchors / Inputs

- 上游 spec(精神来源,不修改):
  - `docs/superpowers/specs/2026-05-27-world-anchor.md` §6.7(主动性必须涌现,禁止代码触发)
  - `docs/superpowers/specs/2026-05-27-event-projection-and-curated-notes-spec.md`(已 v2 锁,新主动性走 markdown view + 工具放权)
  - `docs/superpowers/specs/2026-05-26-mainline-wiring-anchor.md`(M1/M2/M3)
- 历史依据(本计划遵循其分类边界,但**重新逐一验证**而不是机械执行):
  - `docs/superpowers/audits/2026-05-25-b-class-code-disposition-audit.md`(2 天前的 audit)
  - `docs/superpowers/audits/2026-05-25-b-class-disposition-final-report.md`
- 批判依据:`docs/superpowers/research/2026-05-27-cozmio-world-critique-report.md` §5(红层即墓地)

## 这份计划干什么

按"功能设计错 vs 缺自动化"两分,**只埋 A 类(功能设计错的)**。B 类(写入断了但功能本身对)做调查 RP 决定修 or 不修。

不依赖 audit 机械执行——audit 给的是分类基础,本计划重新读代码验证依据,确保埋的每一个模块**都有明确的"功能错在哪 / 谁取代了它"**。

## 不属于本计划

- world projector(`projection-bootstrap-now-md-plan.md`)继续走,本计划不冲突
- recall_agent / memory_curator / fact_stream / screen_memory 不动
- ledger.rs 真死代码确认后埋,但 dashboard_commands / eval_commands 的 ledger 调用**重构**而不是埋(它们是 KEEP)
- 红层产物目录的物理清理(shadow-proposals.jsonl / event-log/* / decisions/* / recovery/*) — 不在本计划。本计划只埋代码,产物留作历史档案
- 前端 UI 字段裁剪(decision_queue 列表 / shadow proposals 面板等) — 本计划只把后端数据返回空 + 同步 invoke_handler 列表;UI 端的"该面板被废"由前端独立 PR 处理

---

## Flywheel Bootstrap

- `claude-progress.txt`: 存在
- `feature_list.json`: current_task_id = CURATOR-EVOLUTION-AND-BOOTSTRAP-2026-05-27;本 plan 落地后切换为 DEPRECATION-OF-OLD-ACTIVE-AND-DECISION-2026-05-27
- `verification/last_result.json`: 存在
- HEAD: `6c38ca43` `fix(settings): repair duplicated try-block syntax error breaking webview`

---

## Current Truth(逐模块从仓库读出来的真实状态)

### A 类(功能设计错,埋,共 13 模块)

#### A1. `shadow_mode.rs`(858 行)

**调用方**:
- `commands/mod.rs::dispatch_self_iteration_session` 检查 `config.shadow_mode_enabled` 决定走 shadow 还是直接派发
- `main.rs` invoke_handler 注册 9 个 IPC: `get_shadow_mode_state` / `list_shadow_proposals` / `get_shadow_proposal_command` / `accept_shadow_proposal_command` / `reject_shadow_proposal_command` / `convert_shadow_proposal_to_session` / `create_eval_case_from_shadow_rejection` / `list_decision_items` / `resolve_decision_item` / `run_shadow_behavior_evals`
- 内部调 `trace_ledger::append_factual_event` 写 shadow_proposal_created / accepted / rejected / converted / behavior_eval_run / shadow_eval_case_created
- 调 `dispatch_self_iteration_session_direct`(commands/mod.rs)

**功能错在哪**(world-anchor §6.7 + event-projection spec):
- shadow_mode 是"代码生成提案 → 用户审核"模式
- 这是 v1 主动性:代码按规则触发,不是模型从在场感官中决定要发声
- §6.7 明确禁:"不许写 if 用户切窗口 5 次以上 then AI 主动提醒 X"

**取代方案**:Curator 飞轮 + recall_agent 自己决定要不要写笔记

**埋法**:
- 移到 `archive/legacy_decision_layer/shadow_mode.rs`,加 `#[cfg(feature = "legacy")]` 文件级守卫
- main.rs `mod shadow_mode;` 同样加守卫
- main.rs invoke_handler 中 9 个 shadow IPC 包裹同样守卫(legacy off 时不注册)
- `commands/mod.rs::dispatch_self_iteration_session` 删除 shadow 分支(因为 self_iteration 也埋,这函数整个会消失)

#### A2. `decision_queue.rs`(441 行)

**调用方**:
- main.rs invoke_handler: `decision_queue::list_decisions` / `resolve_decision` / `dismiss_decision`
- 没找到其他后端模块调用

**功能错在哪**:依附 shadow_mode + popup_tool 的提案模式。批判报告 §5.3:"它不在消化复杂度,在制度化复杂度"

**取代方案**:无(新形态主动性不入队列)

**埋法**:同 A1

#### A3. `recovery.rs`(821 行)

**调用方**:
- main.rs invoke_handler: `analyze_session_failure` / `list_recovery_records` / `update_recovery_status` / `record_recovery_outcome_command`
- 无其他后端调用方

**功能错在哪**:失败分类 + 状态机依附 executor 派发流程(executor 也是 A 类要埋的)

**取代方案**:无(新形态外部 agent 自管失败)

**埋法**:同 A1,4 个 IPC 守卫

#### A4. `self_iteration.rs`(772 行)

**调用方**:
- `commands/mod.rs::create_self_iteration_session` 包裹 `self_iteration::create_self_iteration_session`
- `commands/mod.rs::dispatch_self_iteration_session` 包裹 `self_iteration::dispatch_self_iteration_session_direct`
- `commands/mod.rs::record_session_feedback` 调 `self_iteration::self_iteration_trigger().record_unfavorable_feedback()`(`feedback_kind == "not_useful"` 分支)
- main.rs invoke_handler: `create_self_iteration_session` / `dispatch_self_iteration_session` / `confirm_pending_task_by_token` / `cancel_pending_task_by_token`(后两个可能跟 self_iteration 关联,需要验证)
- shadow_mode 调 `create_shadow_proposal_from_self_iteration`

**功能错在哪**:违反 world-anchor §6.7 同 shadow

**取代方案**:Curator 飞轮

**埋法**:同 A1。`record_session_feedback` 中 `not_useful` 分支删除 self_iteration 调用(用户负反馈仍记录,但不触发 self_iteration)

#### A5. `task_context_protocol.rs`(653 行)+ A6. `task_proposal_commands.rs`(482 行)

**调用方**:
- `state_commands.rs::build_task_proposals` 调 `task_context_protocol::load_current_task_context_prompt_packet` + `task_proposal_commands::list_task_proposals`,塞进 `StateUpdate.task_proposals`
- main.rs invoke_handler: `create_task_proposal` / `list_task_proposals` / `accept_task_proposal` / `edit_accept_task_proposal` / `reject_task_proposal` / `defer_task_proposal`

**功能错在哪**:把"任务"显式建模成 brief + amendments 的状态机文件;cozmio 不是任务工具(world-anchor §1)

**取代方案**:无(用户用滴答清单 / Notion);cozmio 用户告诉任务用 chat 直接写,记录到 memory/ 即可

**埋法**:同 A1。`state_commands.rs::build_task_proposals` 改为返回空 vec(`StateUpdate.task_proposals` 字段保留兼容前端,但永远空);6 个 task IPC 守卫

#### A7. `autonomy.rs`(226 行)

**调用方**:
- main.rs `manage(autonomy::AutonomyState::new())` — 注入到 Tauri state
- main.rs invoke_handler: `autonomy::get_autonomy_config` / `set_autonomy_mode` / `update_autonomy_budget` / `reset_autonomy_usage`
- `main_loop.rs:792` `app_handle.state::<crate::autonomy::AutonomyState>()` — 在 popup gate 处用

**功能错在哪**:控制 popup 弹窗预算;popup 模式已死(start_main_loop 在 `#[cfg(feature = "legacy_popup_loop")]` 默认 off)

**取代方案**:无(新主动性不弹窗)

**埋法**:同 A1。`main_loop.rs` 整个 popup gate 段也是 A 类(在 legacy_popup_loop feature 下),同步守卫

#### A8. `popup_tool.rs`(139 行)

**调用方**:`main_loop.rs:702-738` 的 popup_inspection 段(整段已在 legacy_popup_loop feature 下,因为 start_main_loop 在该 feature 下)

**功能错在哪**:解析 `<cozmio_tool_call>` XML;recall_agent 走 JSON tool_calls 不需要 XML 路线

**取代方案**:recall_agent 标准 tool_calls

**埋法**:同 A1。但因为 main_loop popup 段已经在 legacy_popup_loop feature 下,**popup_tool 已经事实上死了**——本 plan 只是把 mod 显式守卫 + 物理移到 archive 让 main.rs 干净

#### A9. `memory_protocol.rs`(869 行)+ A10. `memory_compaction.rs`(1528 行)

**调用方**:
- main.rs `mod memory_protocol;` `mod memory_compaction;`
- 内部互调 + `daily_dream` 调用
- audit 标"被 memory_curator 6-class md 完全取代"

**功能错在哪**:集中式 human_context.md 协议;新 spec(event-projection §3)走分类多文件 memory/<category>/*.md

**取代方案**:memory_curator(已生产)

**埋法**:同 A1。**注意**:audit 中段提到 memory_consolidation 要先做"DB facade 拆分"才能 archive,因为 7 个生产模块调它的 `open_memory_db` / `hot_context_path` / `get_hot_context`。本 plan **不埋 memory_consolidation**,只埋 memory_protocol + memory_compaction。memory_consolidation 留作独立 RP 或下一份 plan

#### A11. `daily_dream.rs`(527 行)+ A12. `daily_dream_commands.rs`(173 行)

**调用方**:
- main.rs invoke_handler: `generate_daily_dream` / `list_daily_dream_artifacts` / `accept_daily_dream_proposal` / `reject_daily_dream_proposal`
- daily_dream 内部调 `commands::list_executor_events` / `session_episode::build_session_episode`

**功能错在哪**:写 cozmio.db 不是 6-class md;Curator 已经吸收"做梦"概念

**取代方案**:Curator nightly schedule(curator-evolution-and-bootstrap-plan.md RP-2 已实现)

**埋法**:同 A1

#### A13. `executor_adapter.rs`(980 行)+ A14. `executor_suggestion_commands.rs`(107 行)

**调用方**:
- main.rs invoke_handler: 7 个 executor IPC + `executor_suggestion_commands::*` 3 个
- `commands/session_commands.rs::ExecutorSessionDetail` 含 `executor_session: Option<ExecutorSession>` / `executor_events: Vec<ExecutorEvent>`
- `daily_dream.rs` 调 `commands::list_executor_events`(daily_dream 也埋,所以这条断了无所谓)

**功能错在哪**:v1 形态的"派发到外部 executor",依赖 IPC + session_episode 字段堆叠;v2 路线是 CLI + markdown,外部 agent 跑 `cozmio world current` 自取数据

**取代方案**:event-projection-and-curated-notes-spec.md §5 锁的 CLI 子命令

**埋法**:同 A1。`commands/session_commands.rs::ExecutorSessionDetail` 的 `executor_session` / `executor_events` / `session_episode` 字段在 legacy off 时变 `Option<()>` 为 `None`(audit 第 164 行已建议)

#### A15. `prompt_context/`(1783 行整目录)+ A16. `context_compiler.rs`(148 行)

**调用方**:
- main.rs `mod prompt_context;` `mod context_compiler;`
- prompt_context 是 popup 上下文组装
- context_compiler 仅被 prompt_context/builder 用

**功能错在哪**:popup 模式已死

**取代方案**:recall_agent 自带 system prompt(已存在)

**埋法**:同 A1。**注意**:prompt_context 内部有 `runtime_recall_trace_dir` 函数(`recall_traces` 路径用),需要确认 recall_agent 主线**不**调它(grep 结果显示 recall_agent 自己有 paths 模块,确认独立)

#### A17. `experience_recorder.rs`(792 行,部分埋)

**调用方**:全仓 5 处 `crate::trace_ledger::append_factual_event` 调用 + cozmio.db `experience_sources` 表

**功能错在哪 / 取代**:audit 处置 "拆成两半"——trace_ledger 调用保留,cozmio.db 写入随 memory_consolidation archive。本 plan **不拆,先整体留观察**——理由:trace_ledger 调用是干净事实日志,埋了会影响 claude_code_observer / memory 调用链。**experience_recorder 不在本 plan 范围**,留独立 RP

#### A18. `session_episode.rs`(358 行)

**调用方**:`daily_dream.rs` + `commands/mod.rs::list_executor_events` 包装层 + `session_commands::ExecutorSessionDetail`

**功能错在哪**:依附 daily_dream + executor

**取代方案**:无

**埋法**:跟随 A11 + A13 一起埋(audit 标 "DELETE-AFTER X = daily_dream + executor 都 archived")

---

### B 类(缺自动化机制,做调查 RP 决定)

#### B1. `ledger.rs`(1509 行)

**调查结论**(已在 plan 写之前完成):
- `LedgerWriter::append` 写 `event-log/<date>.jsonl` + SQLite projection
- 全仓 grep `record_event(` 调用方:**0 处**(除 ledger.rs 自己测试)
- AppState 的 `ledger_manager` 字段:被 `dashboard_commands.rs` + `eval_commands.rs` **读**(SQLite projection),但**没人写**
- 用户磁盘 `event-log/` 目录最新文件 5/6,与"无人调用 record_event"一致

**判定**:**A 类伪装成 B**——event-log 写入断不是 bug,是从来没接通。整个 ledger 是死代码

**埋法**:
- ledger.rs 移 `archive/legacy_ledger/`,加 legacy feature 守卫
- AppState 删 `ledger_manager` 字段(legacy off 时)
- `dashboard_commands.rs` 改为返回空数据(或加 legacy 守卫)
- `eval_commands.rs::evaluate_sample` / `score_eval_case_run` / `import_eval_case_fixtures` 中 `state.ledger_manager.get_trace(trace_id)` 调用改用 trace_ledger 替代(trace_ledger 是 KEEP,本身就在写事件)— **这是重写,不是埋,需要单独 RP**

**结论**:ledger 本体进 A 类埋,但**dashboard_commands 和 eval_commands 的 ledger 调用重写**作为 RP-3(本 plan 内,因为绑定埋动作)

#### B2. event-log 产物目录

**调查结论**:不存在"event-log 写入路径"——它是 ledger 的产物,ledger 死则 event-log 自然死

**判定**:不修不埋。产物目录留作历史档案

#### B3. `recall_traces`

**调查结论**:真实路径是 `recall_agent/traces/`,今天 15:00 还在写,68 个文件。recall_agent 完全活着

**判定**:**误判修正**。recall_agent 不在埋的范围,本来就是 KEEP

---

### C 类(暧昧,后续单独 RP)

| 模块 | 暂留理由 |
|---|---|
| `experience_recorder.rs` | 拆分需要细致工作,其他 A 类模块埋了之后再看哪些调用还活着 |
| `memory_consolidation/` | 7 个生产模块依赖它的 DB facade,先拆 facade 再 archive,工作量大 |
| `built_in_source_adapter.rs` | audit 标 DELETE-AFTER memory_consolidation facade 替换完;暂留 |
| `relay_bridge` | KEEP 但跟 executor_adapter 角色重叠;待 cozmio 是否真做 relay 决策后再判 |

---

## Acceptance Evidence(Success Picture → 验收证据翻译)

### Success Picture(本 plan 视角)

**主路径**:
1. 开发者 `cargo build -p cozmio --bin cozmio` 默认 feature → exit 0
2. 开发者 `cargo build -p cozmio --bin cozmio --features legacy` → exit 0
3. main.rs 不再 `mod` A 类模块(默认 feature 下)
4. Tauri invoke_handler 列表瘦身(默认 feature 下不含 A 类 IPC)
5. 启动 cozmio.exe,UI 加载正常,聊天面板可用,recall_agent / Curator 工作不受影响
6. 前端 UI 调旧 IPC(如 list_shadow_proposals / list_decisions)返回 IPC not found 错误(可接受;前端 PR 单独清理)

**边界**:
- `commands/session_commands.rs::ExecutorSessionDetail` 的 executor_session / executor_events / session_episode 字段在默认 feature 下永远 None
- `state_commands::build_task_proposals` 返回空 vec
- `commands/mod.rs::record_session_feedback` 中 `not_useful` 分支不再触发 self_iteration

**失败**:
- main.rs 编译错(某 mod 拼错 / 某 IPC 漏守卫) → cargo build fail
- 默认 feature 下启动崩溃(因为某 trait impl / Tauri state 注入断了) → 启动 cozmio.log 出现 panic
- legacy feature 下旧路径仍能用(用作回归保险)

### 翻译

#### 编译 → 验收证据
- 命令:`cargo check -p cozmio --lib` exit 0
- 命令:`cargo check -p cozmio --bin cozmio` exit 0
- 命令:`cargo check -p cozmio --bin cozmio --features legacy` exit 0(回归)
- 命令:`cargo test -p cozmio --lib` exit 0(KEEP 模块测试不受 archive 影响)

#### main.rs 瘦身 → 验收证据
- `grep -nE "^mod (shadow_mode|decision_queue|recovery|self_iteration|task_context_protocol|task_proposal_commands|autonomy|popup_tool|memory_protocol|memory_compaction|daily_dream|daily_dream_commands|executor_adapter|executor_suggestion_commands|prompt_context|context_compiler|session_episode|ledger);" cozmio/src-tauri/src/main.rs` 命中行**全部**在 `#[cfg(feature = "legacy")]` 守卫下
- `grep -nE "^mod world_projector;|^mod fact_stream;|^mod screen_memory;|^mod recall_agent;|^mod memory_curator;" cozmio/src-tauri/src/main.rs` 命中且**无** feature 守卫(确认 KEEP 模块未误伤)

#### IPC 列表 → 验收证据
- 默认 feature 下 invoke_handler! 宏内**不含**:`list_shadow_proposals`/`get_shadow_mode_state`/`accept_shadow_proposal_command`/`reject_shadow_proposal_command`/`convert_shadow_proposal_to_session`/`create_eval_case_from_shadow_rejection`/`run_shadow_behavior_evals`/`list_decision_items`/`resolve_decision_item`/`list_decisions`/`resolve_decision`/`dismiss_decision`/`analyze_session_failure`/`list_recovery_records`/`update_recovery_status`/`record_recovery_outcome_command`/`create_self_iteration_session`/`dispatch_self_iteration_session`/`get_autonomy_config`/`set_autonomy_mode`/`update_autonomy_budget`/`reset_autonomy_usage`/`create_task_proposal`/`list_task_proposals`/`accept_task_proposal`/`edit_accept_task_proposal`/`reject_task_proposal`/`defer_task_proposal`/`generate_daily_dream`/`list_daily_dream_artifacts`/`accept_daily_dream_proposal`/`reject_daily_dream_proposal`/`list_executor_adapters`/`list_executor_sessions`/`list_executor_events`/`get_executor_session_detail`/`list_executor_memory_suggestions`/`accept_executor_memory_suggestion`/`ignore_executor_memory_suggestion`
- 静态扫描脚本:`pwsh verification/scan_deprecation_mod_and_ipc.ps1` exit 0

#### 运行时 → 验收证据
- 启动 cozmio.exe,等 30 秒,cozmio.log 无 panic
- recall_agent 仍可发起 session(`recall_start_session` IPC 仍可用)
- Curator trigger loop 仍 spawn(cozmio.log 出现 `[memory_curator] starting trigger loop`)
- world projector(若 RP-1 已 land)仍 spawn

#### 物理目录 → 验收证据
- `cozmio/src-tauri/src/archive/legacy_decision_layer/` 含 shadow_mode.rs / decision_queue.rs / recovery.rs / self_iteration.rs / task_context_protocol.rs / task_proposal_commands.rs / autonomy.rs
- `cozmio/src-tauri/src/archive/legacy_popup/` 含 popup_tool.rs / prompt_context/ / context_compiler.rs
- `cozmio/src-tauri/src/archive/legacy_memory_v1/` 含 memory_protocol.rs / memory_compaction.rs / daily_dream.rs / daily_dream_commands.rs
- `cozmio/src-tauri/src/archive/legacy_executor_layer/` 含 executor_adapter.rs / executor_suggestion_commands.rs / session_episode.rs
- `cozmio/src-tauri/src/archive/legacy_ledger/` 含 ledger.rs

### 不在验收范围

- 红层产物目录物理清理(`%LOCALAPPDATA%\cozmio\shadow-mode\` 等)
- 前端 UI 移除被废 IPC 的调用(单独 PR)
- experience_recorder / memory_consolidation 拆分(C 类后续 RP)
- 新主动性 / 新决策 / 新派发的设计(独立 spec)

---

## RP 列表

### RP-1:创建 archive 目录结构 + Cargo.toml legacy feature

**Current Truth**

- 文件:`cozmio/src-tauri/src/` 不存在 `archive/` 目录(已确认)
- 文件:`cozmio/src-tauri/Cargo.toml` 当前 `[features]` 字段:**已存在 `legacy_popup_loop = []`**(start_main_loop 在用),**还需新增** `legacy = []` 用作总闸,或者复用 `legacy_popup_loop`
- 决策:**复用 `legacy_popup_loop`** 作为旧形态总闸,避免 feature 名爆炸。所有 archive 模块都用 `#[cfg(feature = "legacy_popup_loop")]`

**Implementation Shape**

```
cozmio/src-tauri/src/archive/
├── mod.rs                          # pub mod legacy_decision_layer; pub mod ... 全部 #[cfg(feature = "legacy_popup_loop")]
├── legacy_decision_layer/
│   ├── mod.rs                      # 列出子模块
│   └── (空,RP-2 移入)
├── legacy_popup/
│   ├── mod.rs
│   └── (空)
├── legacy_memory_v1/
│   ├── mod.rs
│   └── (空)
├── legacy_executor_layer/
│   ├── mod.rs
│   └── (空)
└── legacy_ledger/
    ├── mod.rs
    └── (空)
```

`archive/mod.rs`:

```rust
//! Archived modules — old forms superseded by world_projector / memory_curator
//! / recall_agent. Kept under `legacy_popup_loop` feature for regression /
//! historical access. Not built by default.
//!
//! Anchor: docs/superpowers/plans/2026-05-27-deprecation-of-old-active-and-decision-modules-plan.md

#[cfg(feature = "legacy_popup_loop")]
pub mod legacy_decision_layer;

#[cfg(feature = "legacy_popup_loop")]
pub mod legacy_popup;

#[cfg(feature = "legacy_popup_loop")]
pub mod legacy_memory_v1;

#[cfg(feature = "legacy_popup_loop")]
pub mod legacy_executor_layer;

#[cfg(feature = "legacy_popup_loop")]
pub mod legacy_ledger;
```

main.rs 加 `mod archive;`(不在 feature 守卫下,因为 archive/mod.rs 自己内部守卫)

**Risk → Detection**

| 风险 | 怎么发现 |
|---|---|
| feature 名跟现有 legacy_popup_loop 冲突或语义错位 | cargo check 默认 feature exit 0;cargo check --features legacy_popup_loop exit 0 |
| archive/mod.rs 漏守卫导致默认 feature 也编 archive | 默认 feature cargo build 检查产物 size 不变(可选) |

**口子词扫描**:无。

**Acceptance Evidence(本 RP)**

- [ ] `Test-Path cozmio/src-tauri/src/archive/mod.rs` True
- [ ] `cargo check -p cozmio --lib` exit 0(RP-1 单独不引入任何旧代码)
- [ ] `cargo check -p cozmio --lib --features legacy_popup_loop` exit 0

---

### RP-2:物理移动 13 模块到 archive 子目录 + main.rs 加守卫

**Current Truth**

13 模块在 src-tauri/src/ 下(已 grep 确认):
- `shadow_mode.rs` / `decision_queue.rs` / `recovery.rs` / `self_iteration.rs`
- `task_context_protocol.rs` / `task_proposal_commands.rs` / `autonomy.rs`
- `popup_tool.rs` / `prompt_context/`(整目录) / `context_compiler.rs`
- `memory_protocol.rs` / `memory_compaction.rs`
- `daily_dream.rs` / `daily_dream_commands.rs`
- `executor_adapter.rs` / `executor_suggestion_commands.rs` / `session_episode.rs`
- `ledger.rs`

**Implementation Shape**

#### 2a. 物理移动(用 git mv 保留历史)

```
shadow_mode.rs           → archive/legacy_decision_layer/shadow_mode.rs
decision_queue.rs        → archive/legacy_decision_layer/decision_queue.rs
recovery.rs              → archive/legacy_decision_layer/recovery.rs
self_iteration.rs        → archive/legacy_decision_layer/self_iteration.rs
task_context_protocol.rs → archive/legacy_decision_layer/task_context_protocol.rs
task_proposal_commands.rs→ archive/legacy_decision_layer/task_proposal_commands.rs
autonomy.rs              → archive/legacy_decision_layer/autonomy.rs

popup_tool.rs            → archive/legacy_popup/popup_tool.rs
prompt_context/          → archive/legacy_popup/prompt_context/
context_compiler.rs      → archive/legacy_popup/context_compiler.rs

memory_protocol.rs       → archive/legacy_memory_v1/memory_protocol.rs
memory_compaction.rs     → archive/legacy_memory_v1/memory_compaction.rs
daily_dream.rs           → archive/legacy_memory_v1/daily_dream.rs
daily_dream_commands.rs  → archive/legacy_memory_v1/daily_dream_commands.rs

executor_adapter.rs      → archive/legacy_executor_layer/executor_adapter.rs
executor_suggestion_commands.rs → archive/legacy_executor_layer/executor_suggestion_commands.rs
session_episode.rs       → archive/legacy_executor_layer/session_episode.rs

ledger.rs                → archive/legacy_ledger/ledger.rs
```

#### 2b. archive 子目录的 mod.rs

每个子目录的 mod.rs 显式声明子模块:

```rust
// archive/legacy_decision_layer/mod.rs
pub mod shadow_mode;
pub mod decision_queue;
pub mod recovery;
pub mod self_iteration;
pub mod task_context_protocol;
pub mod task_proposal_commands;
pub mod autonomy;
```

(其余子目录类似)

#### 2c. main.rs 改造

把现有的 13 行 `mod xxx;` 删除(注:autonomy / popup_tool / prompt_context 等),换成:

```rust
// 旧 ↓
mod shadow_mode;
mod decision_queue;
...

// 新 ↓
mod archive;  // archive/mod.rs 内部 legacy_popup_loop feature 守卫

// 跨模块引用方式:
// crate::shadow_mode::xxx → crate::archive::legacy_decision_layer::shadow_mode::xxx
// (legacy_popup_loop feature 下才存在)
```

#### 2d. 残留调用方修补

调用方(commands/mod.rs / state_commands.rs / main_loop.rs 等)有两种处理:

**(i) 调用方在 legacy_popup_loop feature 下** → 路径改成 `crate::archive::legacy_decision_layer::shadow_mode::*`

**(ii) 调用方在主线** → 必须重构(因为主线不能依赖 legacy)

具体清单:

| 调用方 | 调的 A 类模块 | 处理 |
|---|---|---|
| `commands/mod.rs::dispatch_self_iteration_session` | self_iteration + shadow_mode | 整个函数 + invoke_handler 守卫 legacy_popup_loop |
| `commands/mod.rs::create_self_iteration_session` | self_iteration | 同上 |
| `commands/mod.rs::record_session_feedback` 中 `not_useful` 分支 | self_iteration | 删除分支(仍保留 record_session_feedback 主体,这是 KEEP) |
| `commands/state_commands.rs::build_task_proposals` | task_context_protocol + task_proposal_commands | 改返回 `vec![]`(主线代码) |
| `commands/state_commands.rs` 的 `task_proposals` 字段 | (无,字段保留) | StateUpdate.task_proposals 字段保留兼容前端 |
| `commands/session_commands.rs::ExecutorSessionDetail` | executor_adapter + session_episode | executor_session / executor_events / session_episode 字段类型改 `Option<()>`,默认 None(主线) |
| `commands/mod.rs::list_executor_sessions` 等 | executor_adapter | 整组 7 个 IPC 守卫 legacy_popup_loop |
| `commands/mod.rs::ledger_manager` 字段 | ledger | AppState::ledger_manager 字段守卫 legacy_popup_loop |
| `eval_commands.rs::evaluate_sample` 等 | ledger | RP-3 处理(重写,不本 RP) |
| `dashboard_commands.rs::*` | ledger | RP-3 处理(重写) |
| `main_loop.rs:702-738 popup_inspection 段` | popup_tool + autonomy | 已在 legacy_popup_loop feature 下,自动跟随 |
| `main_loop.rs::start_main_loop` | (整函数) | 已在 feature 下 |

#### 2e. invoke_handler 守卫

main.rs 的 `tauri::generate_handler![...]` 宏内,把 A 类 IPC 包在 `#[cfg(feature = "legacy_popup_loop")]`:

```rust
.invoke_handler(tauri::generate_handler![
    // 主线 IPC(全保留)
    get_config,
    save_config,
    get_history,
    ...
    crate::recall_agent::commands::recall_start_session,
    crate::recall_agent::commands::recall_send_message,
    crate::recall_agent::commands::recall_close_session,

    // legacy IPC(feature 守卫)
    #[cfg(feature = "legacy_popup_loop")]
    get_shadow_mode_state,
    #[cfg(feature = "legacy_popup_loop")]
    list_shadow_proposals,
    ... (39 个 legacy IPC,逐个守卫)
])
```

**注**:Rust 的 `#[cfg]` 在宏内有效但需要每个 token 单独标记。本 RP 的实施需要逐行加 `#[cfg]`,工作量大但机械。

**Risk → Detection**

| 风险 | 怎么发现 |
|---|---|
| 物理移动后某 use 路径忘改 → cargo check 报 unresolved import | cargo check exit != 0 |
| invoke_handler 宏内 `#[cfg]` 语法不被 Tauri 接受 | cargo check 报错 → 改用 `#[cfg]` 绑定到函数定义而非宏内引用 |
| AppState::ledger_manager 字段守卫后,KEEP 模块(eval/dashboard)编译断裂 | cargo check 报错 → RP-3 处理 |
| ExecutorSessionDetail 字段类型改 `Option<()>` 后前端 ts 类型断裂 | 前端 PR 单独处理,本 plan 不动前端 |
| 前端 UI 调被废 IPC 失败 → 用户报 bug | 接受;前端 PR 在本 plan 之后跟进 |
| 默认 feature 下编译过但启动 panic(某 KEEP 模块隐藏 legacy 依赖) | cozmio.log 看 panic 栈 |
| `record_session_feedback` 删 self_iteration 分支后用户负反馈丢失 | 主体仍记录,只是不触发自迭代;符合 §6.7 |

**口子词扫描**:本 RP 主要是机械移动 + 守卫,口子词风险低。

**Acceptance Evidence(本 RP)**

- [ ] `cargo check -p cozmio --lib` exit 0
- [ ] `cargo check -p cozmio --bin cozmio` exit 0
- [ ] `cargo check -p cozmio --bin cozmio --features legacy_popup_loop` exit 0
- [ ] `Test-Path cozmio/src-tauri/src/archive/legacy_decision_layer/shadow_mode.rs` True(及其他 12 模块)
- [ ] `Test-Path cozmio/src-tauri/src/shadow_mode.rs` False(及其他 12 模块路径已删除)
- [ ] `grep -E "^mod shadow_mode;|^mod decision_queue;|..." cozmio/src-tauri/src/main.rs` 0 命中(主线 mod 列表已删)
- [ ] `cargo test -p cozmio --lib` exit 0(KEEP 模块测试通过)

---

### RP-3:dashboard_commands + eval_commands 的 ledger 调用重写

**Current Truth**

- `dashboard_commands.rs` 用 `state.ledger_manager.projection().connection()` 跑 SQL count
  - 统计 user_confirmed / user_cancelled / user_dismissed / execution_result_received / execution_error_received
  - 这些都是 popup 时代的事件
- `eval_commands.rs` 用 `state.ledger_manager.get_trace(trace_id)` 拉 trace 全部事件
  - 用在 evaluate_sample / score_eval_case_run / import_eval_case_fixtures

**判定**:
- dashboard_commands 的统计**全部**是 popup / executor 时代事件 → **整个 dashboard 是 legacy 形态** → dashboard_commands 也应该 archive
- eval_commands 的 trace 重建跟 evaluation 系统相关。evaluation 系统是 KEEP(看 main.rs 里 evaluate_sample 等 IPC 还在),所以 eval_commands 的 trace 重建必须**改用 trace_ledger**(KEEP 模块)

**Implementation Shape**

#### 3a. dashboard_commands 整体 archive

`dashboard_commands.rs`(估)整文件移到 `archive/legacy_decision_layer/dashboard_commands.rs`,加 `#[cfg(feature = "legacy_popup_loop")]`,IPC 同样守卫

#### 3b. eval_commands 改用 trace_ledger

`eval_commands.rs::evaluate_sample` 等中:

```rust
// 旧
let events = state.ledger_manager.get_trace(trace_id)?;

// 新
let events = crate::trace_ledger::load_trace_events(trace_id)?;
// 或类似 API,看 trace_ledger 现有 API
```

**Current Truth 确认**:trace_ledger 是否有 `load_trace_events(trace_id)` 这样的 API?

→ 需要 grep `trace_ledger.rs` 查现有公开 API。本 RP 实施时第一步做这件事。如果没有,新增一个公开 API(基于 trace_ledger 的 jsonl 读)。

#### 3c. AppState::ledger_manager 字段移除

```rust
// 旧
pub struct AppState {
    ...
    pub ledger_manager: crate::ledger::LedgerManager,
}

// 新(默认 feature)
pub struct AppState {
    ...
    #[cfg(feature = "legacy_popup_loop")]
    pub ledger_manager: crate::archive::legacy_ledger::ledger::LedgerManager,
}

// new() 初始化对应守卫
```

**Risk → Detection**

| 风险 | 怎么发现 |
|---|---|
| trace_ledger 没有 get_trace 等价 API → 改 eval_commands 失败 | RP 实施第一步 grep 验证 |
| eval_commands 的 trace 重建语义跟原来 ledger.get_trace 不一致 | 单测 evaluate_sample 用真 trace 文件验证 |
| dashboard 整体废了影响某用户在用的视图 | 可接受(这是死视图——event-log 5/6 后无新数据,dashboard 早就空了) |

**口子词扫描**:无。

**Acceptance Evidence(本 RP)**

- [ ] `cargo check -p cozmio --bin cozmio` exit 0(默认 feature)
- [ ] `cargo check -p cozmio --bin cozmio --features legacy_popup_loop` exit 0
- [ ] `grep -E "ledger_manager" cozmio/src-tauri/src/eval_commands.rs` 0 命中
- [ ] `grep -E "ledger_manager" cozmio/src-tauri/src/dashboard_commands.rs` (移到 archive 后)0 命中或文件已不在主线
- [ ] `cargo test -p cozmio --lib eval_commands::` 全 PASS

---

### RP-4:静态扫描 + flywheel 同步

**Implementation Shape**

#### 4a. 静态扫描 `verification/scan_deprecation_mod_and_ipc.ps1`

```powershell
# 1. main.rs 不再 mod 13 个模块(主线)
$main = Get-Content cozmio/src-tauri/src/main.rs -Raw
$archived = @('shadow_mode','decision_queue','recovery','self_iteration',
              'task_context_protocol','task_proposal_commands','autonomy',
              'popup_tool','prompt_context','context_compiler',
              'memory_protocol','memory_compaction','daily_dream','daily_dream_commands',
              'executor_adapter','executor_suggestion_commands','session_episode',
              'ledger')
foreach ($m in $archived) {
  if ($main -match "(?m)^mod\s+$m;") {
    fail "main.rs still has bare 'mod $m;' (should be moved to archive)"
  }
}

# 2. main.rs 必须 mod archive
if ($main -notmatch '(?m)^mod archive;') { fail "main.rs missing 'mod archive;'" }

# 3. 物理文件已移动
foreach ($m in @('shadow_mode','decision_queue','recovery','self_iteration')) {
  if (Test-Path "cozmio/src-tauri/src/$m.rs") { fail "$m.rs still in main src" }
  if (-not (Test-Path "cozmio/src-tauri/src/archive/legacy_decision_layer/$m.rs")) { fail "$m.rs not in archive" }
}
# (其他子目录类似断言)

# 4. invoke_handler 主线列表中无 legacy IPC
# (这条扫描复杂,需要解析 generate_handler 宏内容,可选)

# 5. archive/mod.rs 内部守卫
$archmod = Get-Content cozmio/src-tauri/src/archive/mod.rs -Raw
if ($archmod -notmatch '#\[cfg\(feature\s*=\s*"legacy_popup_loop"\)\]') {
  fail "archive/mod.rs missing legacy_popup_loop feature guard"
}
```

#### 4b. last_result.json + feature_list.json + claude-progress.txt 更新

`last_result.json`:

```json
{
  "eval_name": "deprecation_of_old_active_and_decision_2026-05-27",
  "status": "pass_static_runtime_pending",
  "scope": "RP-1..RP-4 of plan 2026-05-27-deprecation-of-old-active-and-decision-modules-plan.md (13 modules archived under legacy_popup_loop feature)",
  "summary": "13 模块移到 archive/(legacy_decision_layer + legacy_popup + legacy_memory_v1 + legacy_executor_layer + legacy_ledger),全部用 #[cfg(feature='legacy_popup_loop')] 守卫。默认 feature build 干净。invoke_handler 主线列表瘦身。eval_commands 改用 trace_ledger,dashboard_commands 整体 archive。runtime 验证 pending: 启动 cozmio.exe 30 秒不崩 + recall_agent / Curator / world_projector 仍 spawn",
  ...
}
```

`feature_list.json`:加新条目 `DEPRECATION-OF-OLD-ACTIVE-AND-DECISION-2026-05-27`,`current_task_id` 切换。

`claude-progress.txt`:追加交接段。

**Acceptance Evidence(本 RP)**

- [ ] `pwsh verification/scan_deprecation_mod_and_ipc.ps1` exit 0
- [ ] last_result.json / feature_list.json / claude-progress.txt 更新

---

## A-F 自我审查

### A. Spec 输入完整?

- [x] 已读 spec(world-anchor §6.7 / event-projection §1.1 §3 / mainline-wiring §3)
- [x] Success Picture(本 plan 自定义,因为 spec 没专门说退役)的主路径 / 边界 / 失败已翻译
- [x] Reframing 讨论被尊重:不机械执行 audit,逐模块按"功能错 vs 缺机制"重判;ledger 从 B 类改判 A 类有依据(grep 0 调用方)

### B. Current Truth 真实?

- [x] 13 模块的调用方 + 行号 + 路径都从仓库 grep 出来
- [x] start_main_loop 在 legacy_popup_loop feature 下的事实从 main_loop.rs:184 注释 + main.rs:739 log 字面量验证
- [x] ledger record_event 0 调用方从全仓 grep 验证
- [x] recall_agent/traces 真实 mtime 从用户机器 PowerShell 验证
- [x] HEAD 6c38ca43 从 git log 读

### C. 数据流闭环?

- [x] RP-1 数据流:加 archive 模块,不动主线
- [x] RP-2 数据流:模块物理移动 + 调用方两类处理(主线重构 / legacy 守卫)逐一列出
- [x] RP-3 数据流:dashboard archive,eval_commands 改 trace_ledger,AppState 字段守卫
- [x] RP-4 数据流:静态扫描验证 + flywheel

### D. 风险都映射到检测?

- [x] 每个 RP 有 Risk → Detection 表
- [x] mainline-wiring 六条反模式无新引入(本 plan 是减法,不加新 spawn)
- [x] 前端 UI 兼容性:明确不在范围,前端 PR 单独跟进

### E. 口子词清零?

`grep -nE "通常|大概|看起来|视情况|应该|如有必要|approximately|roughly|maybe|probably|if needed" plans/2026-05-27-deprecation-of-old-active-and-decision-modules-plan.md` 期望 0 命中(meta 引用除外)。

### F. 验证可机械执行?

- [x] cargo check / build / test 退出码
- [x] grep + 命中数
- [x] Test-Path 文件存在性
- [x] ps1 脚本 + exit 0
- [x] cozmio.log 字面量匹配

无主观证据。

---

## M1 / M2 / M3 接线证据

| 层 | 命令 | 期望 |
|---|---|---|
| **M1** | `git log master --since=<plan-start>` | 至少 4 条 commit(每 RP 一条) |
| **M2** | 默认 feature build 后 `grep "spawn_world_projector\|spawn_sampler_loop\|memory_curator" cozmio/src-tauri/src/main.rs` | 命中(确认 KEEP 模块未误伤) |
| **M3** | 启动 cozmio.exe → cozmio.log 30 秒内出现:`[fact_stream::runner] standalone sampler loop started` + `[memory_curator] starting trigger loop` + `[world_projector] started`(若已 land);**且**无 `[PANIC]` 行 | 全部命中且无 panic |

---

## 一句话标准

> **4 个 RP:archive 目录建好 + 13 模块物理移走加 feature 守卫 + dashboard/eval 的 ledger 调用重写 + 静态扫描 flywheel。
> 跑通 = 默认 feature cargo build exit 0 + cozmio.exe 启动 30 秒不崩 + recall_agent / Curator / world_projector 仍工作。
> 没跑通 = 没完成。**
