# AGENTS.md

This file provides guidance to Codex (codex.ai/code) when working with code in this repository.

## Build

```bash
cd cozmio && cargo build
cd cozmio/src-tauri && npm run tauri dev
cd cozmio && cargo test
```

## 项目架构

```
cozmio/                          # 主应用
├── cozmio_core/                 # 截图、窗口枚举
├── cozmio_memory/               # 记忆系统
├── cozmio_model/                # 模型封装
├── cozmio-box-worker/           # Box 工作进程
├── cozmio-cli/                  # CLI 工具
├── relay-client/                # 中继客户端
├── relay-engine/                # 中继引擎
├── src-tauri/                   # Tauri 桌面端
├── cozmio_capture/              # 截图模块
├── cozmio_verify/              # 验证模块
└── memory-cli/                  # 记忆 CLI

web/                             # Next.js 前端 + API
├── src/                         # 前端源码
├── api/                         # Fastify API 服务
│   ├── src/
│   └── dist/
└── content/                     # 书籍内容
```

## 产品方向

Cozmio 是面向真实任务现场的连续状态层 / Agent OS。它知道用户当前处在哪个状态、什么发生了变化、下一步应该如何推进。

**屏幕记忆不是产品方向，是信息获取的基础层**。它给推理记忆层喂事实，让 agent 能合成"用户在做什么、刚才发生了什么"。

## 四层栈（核心抽象 — 改动前必看）

```
┌────────────────────────────────────────────────┐
│  入口层 (UI / 用户感知)                        │
│  Chat panel · Sessions · Settings · 状态卡片   │
└────────────────────┬───────────────────────────┘
                     │
┌────────────────────┴───────────────────────────┐
│  决策/触发层 (Agent 主动判断)                  │
│  autonomy / main_loop / notification_manager   │
│  shadow_mode / decision_queue                  │
│  task_proposal_commands / experience_recorder  │
│  self_iteration                                │
└────────────────────┬───────────────────────────┘
                     │
┌────────────────────┴───────────────────────────┐
│  推理/记忆层 (Agent 大脑) ← 当前优先              │
│  recall_agent      ← ReAct + 7 工具 + 现场合成   │
│  memory_curator    ← Sleep-Dream 飞轮 + 6 类 md  │
│  model_call_coordinator ← 单卡 ollama 优先级队列 │
└────────────────────┬───────────────────────────┘
                     │
┌────────────────────┴───────────────────────────┐
│  信息获取层 (事实采集)                         │
│  fact_stream      ← 1Hz 窗口元数据             │
│  screen_memory    ← 视频/OCR/segments          │
│  agent_query_api  ← 工具 HTTP API（带 token）  │
└────────────────────────────────────────────────┘
```

**激活路径**：信息获取层在跑 → 推理记忆层闭环 → 决策触发层接通真实 Recall → 入口层暴露给用户。当前在第 2 步，目标是激活第 3、4 步而**不是新建**。

## 模块职责

**信息获取层**：
- `cozmio_core/` — 截图、窗口枚举
- `src-tauri/src/fact_stream/` — 1Hz 窗口元数据 → JSONL
- `src-tauri/src/screen_memory/` — 视频录制 / OCR / segments / 工具 HTTP handlers
- `src-tauri/src/agent_query_api/` — 工具 HTTP server + token 鉴权

**推理记忆层**：
- `src-tauri/src/recall_agent/` — ReAct 循环 / 7 工具 / 多轮 session / trace 日志 / system prompt always-load INDEX.md
- `src-tauri/src/memory_curator/` — Sleep-Dream 飞轮 / 6 类 md 目录 / supersede 协议 / consumption.jsonl / idle-based trigger（30min idle 门控 + 50k hard limit）/ NO-OP GATE（abstain 筛选）/ INDEX.md 自动重建 / freshness_reminder（age_days + ReminderKind 分类）
- `src-tauri/src/model_call_coordinator.rs` — 单卡 ollama 优先级队列（Critical/High/Medium/Low）

**决策触发层（B 类）**：
- `src-tauri/src/window_monitor.rs` — 窗口监控
- `src-tauri/src/main_loop.rs` — 主循环（截图 + 模型判断 + 通知）
- `src-tauri/src/model_client.rs` — 调用 Ollama /api/generate，返回原始输出
- `src-tauri/src/autonomy.rs` / `notification_manager.rs` / `protocol_handler.rs` / `relay_bridge.rs` — Toast 提案 + 用户确认 + 派发执行
- `src-tauri/src/shadow_mode.rs` / `experience_recorder.rs` / `self_iteration.rs` — 影子提案 + 反馈飞轮
- `src-tauri/src/decision_queue.rs` / `task_proposal_commands.rs` — 显式决策点 + 任务卡

**入口层**：
- `src-tauri/src/components/Chat.js` — Recall agent 对话面板
- `src-tauri/src/components/Sessions/` — 会话列表 / 详情 / 影子提案
- `src-tauri/src/components/StatusPanel.js` / `Settings.js` — 状态栏 + 设置
- `src-tauri/src/main_loop.rs` — 主循环：捕获、调用模型、日志、通知
- `src-tauri/src/memory_consolidation.rs` — 记忆 consolidation

## 语义边界原则（项目第一硬约束）

> 不要让代码传递"意图"，要让 Agent 合成"事实"。代码只提供时间、来源、窗口、原文、反馈、执行结果这些事实边界；语义解释权必须属于 Agent。

传入模型或记忆层的，必须是可验证的时间序列事实（窗口标题、进程名、时间戳、切换次数），不是代码已做出的推断（`is_oscillating`、`just_arrived`、`last_switch_direction`）。

**允许在代码中传入模型的内容**：
- 可验证事实：时间戳、窗口标题、进程名、操作 ID、中继状态、原始输出、文件路径、时长、计数
- 机械索引：source id、session id、trace id、时间戳、新近度、存储键、检索分数
- 工具描述：relay、本地模型、执行 agent 能做什么

**禁止在代码中传入模型的内容**：
- 代码推断的语义标签：`is_oscillating`、`just_arrived`、`last_switch_direction`、`stuck/not stuck`、`task stage`
- 代码解析模型输出为 `Continue/Abstain` 枚举再路由行为
- `auto_remember_model_output` 在用户反馈前写入记忆
- 硬编码的用户意图、工作流阶段、弹出限制

如果需要语义摘要，必须由模型或执行 agent 生成，并附带来源、时间戳和 provenance 一起存储。

**FORBIDDEN_FIELDS（CI 静态扫描）**：`is_oscillating` / `just_arrived` / `last_switch_direction` / `stuck` / `task_stage` / `user_intent` / `workspace_hint` / `urgency` / `importance` / `is_focused` / `auto_remember_model_output`

历史违规位置（已于 2026-05-07 `semantic-boundary-fix-design` 之后清理）：
- `model_client.rs::parse_response()` — 已包入 `#[cfg(test)]`，生产二进制不再编译
- `main_loop.rs:265+283` — InterventionMode 枚举路由已删
- `window_monitor.rs:52-58` — switch_direction 推断已删
- `memory_consolidation.rs:830` — auto_remember_model_output 调用点已删

## AGENTS.md 维护规则

**当某次改动涉及超过 2 个点时，必须先更新本文件再做改动。**

"点"指任一以下：
- 项目铁律 / 语义边界 / FORBIDDEN_FIELDS 新增或修改
- 四层栈某层的模块新增、删除、合并
- 模块职责描述变更（包括从一层挪到另一层）
- 当前优先级层的切换
- "完成标准" / "仓库飞轮" / 维护规则本身的变更

**为什么 2 个**：单点改动可以在 commit message 解释；但凡 ≥ 2 个点同时变，会议 / 会话 / 后续 agent 都需要从 AGENTS.md 而不是 git log 读出真相。AGENTS.md 是 source of truth，不是事后归档。

**怎么判定要不要更新**：
- 改一个文件名 → 不用
- 改一个文件名 + 让它跨层（比如从决策触发层挪到推理记忆层）→ 必须改 AGENTS.md
- 加一个新模块 + 改了语义边界规则 → 必须改 AGENTS.md
- 删除一段历史违规位置 + 加新的违规扫描 → 必须改 AGENTS.md

**改完 AGENTS.md 后**：在 commit message 第一行注明 `[AGENTS.md]` 前缀，方便回溯。

## 当前优先级

**激活推理记忆层**（recall_agent + memory_curator + model_call_coordinator）。

具体含义：
1. recall_agent 真的能从用户一句问题出发，调 7 工具、读屏幕证据 + 长期记忆，给出引用 [frame_id:.../segment_id:...] 的答案
2. memory_curator 真的因为用户使用而触发飞轮（trace tokens 累积 / thumbs_down / md 超大），写出第一份非合成的 lessons.md / procedures.md
3. consumption.jsonl 真的有 round-trip 证据：Curator 写的某条 md 后续被 Recall 通过 grep_memory 命中并改变答案

**未来阶段（不在当前优先级）**：决策触发层激活（让 main_loop 用 recall_agent 而不是单次 model_client 调用）、入口层升级（"恢复现场"卡片）、入口层多 executor 派发。这些等推理记忆层有真 baseline 数据再决策。

## 完成标准

实现 ≠ 完成。任务只有在以下全部满足时才视为完成：

- 验证命令已运行
- 结果记录在 `verification/last_result.json`
- `feature_list.json` 反映实际状态
- `claude-progress.txt` 包含下一 session 交接
- 如果改动涉及 ≥ 2 个点（见上文 AGENTS.md 维护规则），AGENTS.md 已同步更新

## 仓库飞轮

Session 开始：读 `claude-progress.txt`、`feature_list.json`、`AGENTS.md`、git history，选一个 failing/incomplete feature。

Session 结束：运行验证、更新 `feature_list.json`、更新 `claude-progress.txt`、必要时同步 `AGENTS.md`。
