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

## 模块规范

每个 cozmio_* crate 遵循：lib.rs（re-export）/ types.rs / store.rs / ops.rs / schemas.rs / tools.rs / error.rs。lib.rs 不写业务逻辑；ops.rs 不直接依赖 store.rs；域内工具放自己的 tools.rs；单文件 ≤ 400 行。

## 编码规范

- 禁止 `unwrap()` 在非测试代码；日志禁止 `println!`、禁止含密钥/用户数据
- 不在 master 上直接写代码；branch 命名 `fix|feat|refactor/<描述>`
- 新增 public 函数必须有单元测试；模型输出验证型必须有固定样本集

## PR 质量门

详见 `.github/workflows/pr-ci.yml`。

- **Hard gate**：`cargo build --workspace` + `cargo test --workspace` + FORBIDDEN_FIELDS 扫描
- **Soft gate**（逐步收紧为 hard）：`cargo fmt --check` + `cargo clippy` + 文件行数 ≤ 400

## 产品方向

Cozmio 是面向真实任务现场的连续状态层 / Agent OS。它知道用户当前处在哪个状态、什么发生了变化、下一步应该如何推进。

**屏幕记忆是信息获取的基础层，不是产品方向**。它给推理记忆层喂事实，让 agent 合成"用户在做什么、刚才发生了什么"。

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
│  recall_agent      ← ReAct + 4 工具 + 现场合成   │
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

## 项目铁律

### 语义边界（第一硬约束）

> 不要让代码传递"意图"，要让 Agent 合成"事实"。代码只提供时间、来源、窗口、原文、反馈、执行结果这些事实边界；语义解释权必须属于 Agent。

**允许传给模型的**：可验证事实（时间戳、窗口标题、进程名、操作 ID、原始输出、文件路径、时长、计数）+ 机械索引（source/session/trace id、新近度、检索分数）+ 工具描述。

**禁止传给模型的**：代码推断的语义标签（`is_oscillating` / `just_arrived` / `last_switch_direction` / `stuck` / `task_stage` 这类）+ 代码解析模型输出再路由行为 + 用户反馈前自动写入记忆 + 硬编码的用户意图 / 工作流阶段。

如果需要语义摘要，必须由模型生成，并附带来源、时间戳、provenance 一起存储。

**FORBIDDEN_FIELDS（CI 静态扫描）**：`is_oscillating` / `just_arrived` / `last_switch_direction` / `stuck` / `task_stage` / `user_intent` / `workspace_hint` / `urgency` / `importance` / `is_focused` / `auto_remember_model_output`

### Bronze / Silver / Gold 三层（数据元设计）

详见 `docs/superpowers/specs/2026-05-25-bronze-silver-gold-anchor.md`。

- **Bronze**（原始世界）：屏幕 OCR、视频帧、焦点轨、trace JSONL。append-only 不可改。任何下游崩了都能从 Bronze 重做。
- **Silver**（机械派生）：从 Bronze 物化的视图 / 索引 / 关联。**只允许重排 / 关联 / 搬运**，禁止任何"基于阈值 / 类别 / 通常情况"的过滤——那是隐含的语义判断。
- **Gold**（模型消费）：工具调用时返回的形状。语义在这层由模型现场合成，不进存储。

代码不允许过滤事实。OCR 看到 `"×"` 是关闭按钮还是 Excel 数据 —— 代码不知道，留给模型。

### 主线接线（M1 / M2 / M3 三层证据）

详见 `docs/superpowers/specs/2026-05-26-mainline-wiring-anchor.md`。

写代码 ≠ 接进主线。任何"完成"声明三件事**全过**才算：

- **M1**：master 有 commit（不是工作树 dirty / 不是 worktree 分支 / 不是 stash）
- **M2**：main.rs setup 真 spawn（feature flag 默认 ON 或不依赖 feature flag）
- **M3**：cozmio.log / 数据库 / md 目录有 fresh 时间戳产物

任何一层没过 = 没接进主线。review 必须打回。

### Recall Agent 循环 / 工具 / 故障锚点

详见 `docs/superpowers/specs/2026-05-26-recall-agent-loop-tool-fault-anchor.md`。
Agent 制作与聊天闭环方法论详见 `docs/superpowers/specs/2026-05-31-agent-loop-methodology.md`。
Stage 1 上下文压缩 / 通用工具 / 子 Agent 隔离设计详见 `docs/superpowers/specs/2026-05-31-stage1-context-compression-and-world-agent-design.md`。
Stage 1 修正版目标与验收标准详见 `cozmio_stage1_targets.md`（路线图，不是 schema；不允许把自然语言例子变成代码字段）。
旧模块激活边界详见 `docs/superpowers/specs/2026-05-31-legacy-module-activation-design.md`。

**Gate-0（Stage 1 必跑护栏）**：每次 Stage 1 实现后必须运行 `powershell -NoProfile -ExecutionPolicy Bypass -File verification/scan_stage1_no_field_protocols.ps1`，exit 0 才能继续。Gate-0 阻止 `recap_card`、`page_anchor`、`flow_candidate`、`skill_draft`、`session_search`、`skill_search` 进入主线实现。

- ChatResponseStatus 四态（Complete / ToolCallsRequested / LengthLimitReached / EmptyCompletion）必须显式 match，禁止 fall-through
- 五层异常透传：L1 HTTP EOF → L2 Provider → L3 Reactor → L4 Tauri → L5 Chat.js，每层禁止吞异常
- 工具 ≤ 7，grep + read 双工具模型，工具不替模型做语义判断
- reactor 不能替模型说话（禁止注入 retry / 伪造 final answer / 合成占位文本）
- 正常终态必须是模型产生最终 assistant message；工具调用、provider_ended、`[DONE]` 都不是用户可见回答
- 聊天页 session 是短期上下文的一部分，panel 切换不能销毁会话；app close / 明确关闭才写 SessionEnd
- 工具结果和错误返回只允许使用 display path (如 alias-relative path) 且排除 canonical absolute path，杜绝向模型暴露绝对物理根路径和文件大小元数据

## 当前优先级

**激活推理记忆层**（recall_agent + memory_curator + model_call_coordinator）。

具体含义：
1. recall_agent 真的能从用户一句问题出发，调 4 工具、读屏幕证据 + 长期记忆，给出引用 [frame_id:.../segment_id:...] 的答案
2. memory_curator 真的因为用户使用而触发飞轮（trace tokens 累积 / thumbs_down / md 超大），写出第一份非合成的 lessons.md / procedures.md
3. consumption.jsonl 真的有 round-trip 证据：Curator 写的某条 md 后续被 Recall 通过 grep_memory 命中并改变答案

**未来阶段（不在当前优先级）**：决策触发层激活（让 main_loop 用 recall_agent 而不是单次 model_client 调用）、入口层升级（"恢复现场"卡片）、入口层多 executor 派发。等推理记忆层有真 baseline 数据再决策。

## 完成标准

实现 ≠ 完成。任务只有以下全部满足才视为完成：

- 验证命令真的跑过（不接受 `cargo check` / 信心 / "理应通过"）
- M1 / M2 / M3 接线证据齐（见上）
- 结果记录在 `verification/last_result.json`
- `feature_list.json` 反映实际状态
- `claude-progress.txt` 包含下一 session 交接
- 改动跨 ≥ 2 个核心点（语义边界 / 四层栈模块归属 / 优先级 / 三层数据 / 接线契约）时，AGENTS.md 同步更新，commit message 第一行加 `[AGENTS.md]` 前缀

### CI 证据（PR 合入前必须）

- PR CI hard gate 全部通过（build + test + semantic-boundary）
- PR CI soft gate 无新增 violation（fmt / clippy / file-size）
- 新增代码有测试覆盖

### 本地验证命令

```bash
cd cozmio && cargo build --workspace && cargo test --workspace
```

Session 飞轮：开始读 `claude-progress.txt`、`feature_list.json`、`AGENTS.md`、git history；结束更新这三个 + 必要时同步 AGENTS.md。
