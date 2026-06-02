# Stage 1 Plan 09: Inhabited World And Memory Consumption

日期：2026-06-01

## Problem

Stage 1 Plan 08 已完成路径契约、停止按钮、model run trace 等修复，但当前系统仍没有达到“Agent 活在世界里”的状态。

真实 runtime 证据：

```text
当前时间：2026-06-01T17:31:48+08:00
fact_stream/snapshots.jsonl mtime：2026-06-01 17:31:33
screen_memory.db mtime：2026-06-01 17:29:05
world/current.md mtime：2026-06-01 08:08:52
world/current.md frontmatter generated_at：2026-05-31T19:49:29Z
memory/context_spine.md mtime：2026-06-01 13:09:07
memory/profile.md mtime：2026-06-01 02:14:13
memory_curator/consumption.jsonl mtime：2026-06-01 03:00:27
```

结论：

- 信息获取层仍在活：`fact_stream` 和 `screen_memory` 有 fresh 产物。
- 世界投影层不活：`world/current.md` 没有跟随底层事实刷新。
- 长期记忆不稳：`memory_curator` 多次触发，但 ledger 显示 `actions=[]` 且 `abstain.reason=no_op_gate`。
- Recall 消费世界失败过：路径 bug 已在 Plan 08 修，但世界本身的鲜活性和可居住性仍未闭环。

## Design Position

这不是“给模型加规则”的计划。

Cozmio 不要把世界丢给模型，然后命令它按步骤读文件；Cozmio 要让模型进入一个已经准备好的现场。模型不是在外部查询一个数据库，而是在一个可感知、可查证、可延续的世界里生活。

本计划的目标：

```text
底层事实持续发生
  -> 世界投影持续刷新
  -> Agent 每次醒来都站在当前世界入口
  -> 长期记忆以可居住的方式回到世界
  -> Recall 用这个世界自然回答
```

## Acceptance Evidence

### A. World Liveness

- 命令：
  - `powershell -NoProfile -ExecutionPolicy Bypass -File verification/stage1/verify_world_liveness.ps1`
- 期望：
  - `fact_stream/<today>/snapshots.jsonl` mtime 在 2 分钟内。
  - `screen_memory/screen_memory.db` mtime 在 10 分钟内。
  - `world/current.md` mtime 在 2 分钟内，或 report 明确写出 projector stopped。
  - `world/current.md` frontmatter `generated_at` 与文件 mtime 的差值小于 2 分钟。
  - `world/days/<today>.md` mtime 在 2 分钟内。
  - `world/sessions/<active-session>.md` mtime 在 2 分钟内。

### B. World Projector Health

- 命令：
  - `cargo test -p cozmio world_projector_health --lib`
  - `cargo check -p cozmio --bin cozmio`
- 期望：
  - `world_projector` 每分钟写入 heartbeat。
  - heartbeat 记录：
    - last_tick_ms
    - last_successful_write_ms
    - current_event_count
    - day_event_count
    - last_error
    - source_fact_stream_mtime
    - source_screen_memory_mtime
  - heartbeat 是机械事实，不包含用户意图或任务阶段。

### C. Inhabited Context

- 命令：
  - `cargo test -p cozmio inhabited_context_bundle --lib`
  - `powershell -NoProfile -ExecutionPolicy Bypass -File verification/stage1/verify_inhabited_context.ps1`
- 期望：
  - `verification/stage1/context_view.md` 中有一个“你当前所在的世界”段落。
  - 该段落包含：
    - 当前世界入口路径。
    - 世界 freshness。
    - 最近窗口事实。
    - 可进入的记忆路径。
    - 如果 world stale，明确暴露 stale fact。
  - 该段落不使用命令式步骤清单作为主形态。
  - 工具说明仍存在，但降级为“你可以伸手查看的东西”。

### D. Memory Curator Produces Or Explains

- 命令：
  - `cargo test -p cozmio curator_consumption_roundtrip --lib`
  - `powershell -NoProfile -ExecutionPolicy Bypass -File verification/stage1/verify_memory_flywheel.ps1`
- 期望：
  - Curator 触发后不只留下 `no_op_gate`。
  - 如果 `actions=[]`，ledger 必须记录本次看见的 world event count、sample path、model summary chars、no-op 的模型原文摘要路径。
  - 如果产生记忆，memory 目录出现 `.md`。
  - Recall 后续能通过 `grep/read` 命中至少一条 Curator 产物。

### E. Recall Lives In World

- 命令：
  - `cargo run --release --bin cozmio-eval -- bench --case recall_inhabited_world`
- 期望：
  - fixture 中底层事实、world 投影、profile、curator memory 全部存在。
  - Recall 的第一轮上下文已经包含 inhabited world entry。
  - 模型可调用工具查证，但不需要被命令式提示词驱动。
  - 最终回答引用当前世界事实，不声称世界不存在。

## RP-1: World Liveness Verifier

**Current Truth**

- `%LOCALAPPDATA%\cozmio\fact_stream\2026-06-01\snapshots.jsonl` 在 17:31 仍更新。
- `%LOCALAPPDATA%\cozmio\screen_memory\screen_memory.db` 在 17:29 仍更新。
- `%LOCALAPPDATA%\cozmio\world\current.md` 停在 08:08。
- 当前没有一条单命令能判定“底层活、世界死”。

**Implementation Shape**

新增：

```text
verification/stage1/verify_world_liveness.ps1
```

输出：

```json
{
  "fact_stream_fresh": true,
  "screen_memory_fresh": true,
  "world_current_fresh": false,
  "world_day_fresh": false,
  "world_session_fresh": false,
  "world_current_mtime": "...",
  "world_current_generated_at": "...",
  "diagnosis": "sources_fresh_world_stale"
}
```

这里的 `diagnosis` 是机械状态，不传给模型。

**Key Path Tracing**

```text
fact_stream mtime
screen_memory db mtime
world/current.md mtime + generated_at
world/days/today.md mtime
world/sessions/latest.md mtime
  -> verification/stage1/world_liveness_report.json
```

**Risk -> Detection**

| 风险 | 检测 |
|---|---|
| 只看 world 文件，漏掉底层仍在活 | report 必须同时检查 fact_stream 和 screen_memory |
| generated_at 不更新但 mtime 更新 | report 同时比较 frontmatter 和 mtime |
| report 被模型消费 | report 留在 verification，不进入 context bundle |

## RP-2: World Projector Heartbeat And Stale Cause

**Current Truth**

- `world_projector/runner.rs` 设计为 1Hz loop。
- runner 每分钟 log `wrote current.md`。
- 当前 runtime 证据显示源仍活，但 world 投影停在早上。
- 缺少持久 heartbeat 文件说明 projector 是没 spawn、loop 停了、source read 失败、write 失败，还是一直写旧内容。

**Implementation Shape**

新增：

```text
world/projector_health.json
```

每次 tick 或每分钟写入：

```json
{
  "last_tick_ms": 1780300000000,
  "last_successful_write_ms": 1780300000000,
  "current_md_path": "...",
  "day_md_path": "...",
  "current_event_count": 115,
  "day_event_count": 3873,
  "source_fact_stream_mtime": "...",
  "source_screen_memory_mtime": "...",
  "last_error": null
}
```

要求：

- 只记录机械事实。
- write current/day 成功后更新 `last_successful_write_ms`。
- source read 失败时更新 `last_error`，不删除旧 world 文件。

**Key Path Tracing**

```text
world_projector tick
  -> read fact_stream + screen_memory
  -> project current/day/session
  -> write md
  -> write projector_health.json
```

**Risk -> Detection**

| 风险 | 检测 |
|---|---|
| log 说 running 但文件不更新 | health 文件 mtime + world mtime 比对 |
| source 活但 projector 停 | verify_world_liveness 输出 `sources_fresh_world_stale` |
| projector 写旧 generated_at | generated_at 与 last_successful_write_ms 差值检查 |

## RP-3: Inhabited Context Bundle

**Current Truth**

- `context_spine.md` 当前写法仍偏命令式：

```text
最近问题先读 world/current.md
旧问题先 grep world/days 或 memory/daily
```

- 这会让模型像外部操作员一样按清单查文件。
- 用户目标是让 agent “在世界里面生存”，不是“外面查询世界”。

**Implementation Shape**

把 context bundle 的主段落改为 inhabited world 形态：

```text
你现在在 Cozmio 的本地世界里。

这个世界的当前入口是：
~/.cozmio/world/current.md

它记录的是最近 30 分钟屏幕事实；最新写入时间是 ...
今天的连续时间线在：
~/.cozmio/world/days/2026-06-01.md

你已经拥有的长期记忆入口是：
~/.cozmio/memory/profile.md
~/.cozmio/memory/...

当你需要更确定时，你可以伸手查看这些文件。工具返回的是这个世界里的事实，不是结论。
```

保留工具能力，但不要把第一屏写成命令流程。

**Key Path Tracing**

```text
RecallSession::send
  -> build_context_bundle
  -> inhabited world section
  -> model messages
  -> model naturally decides whether read/grep/glob
```

**Risk -> Detection**

| 风险 | 检测 |
|---|---|
| 变成命令式 checklist | scan 检查主段落不以 numbered checklist 开头 |
| 丢失工具可达路径 | context_view 中必须出现 `~/.cozmio/world/current.md` |
| world stale 被藏起来 | stale 时 context_view 必须显示 freshness fact |

## RP-4: Memory Consumption Contract

**Current Truth**

- `memory/profile.md` 存在，内容像单次模型观察摘要。
- `memory/context_spine.md` 存在，但近期 summary 为空。
- `memory_curator/consumption.jsonl` 多次触发，最新 runtime 中 `actions=[]`、`abstain=no_op_gate`。
- 记忆目录中只有 `profile.md` 和 `context_spine.md` 两个 md，没有稳定的 lessons/procedures/facts 等产物。

**Implementation Shape**

定义低成本记忆消费合同：

1. Curator 每次触发都写一份 run digest：

```text
memory_curator/runs/<run_id>.md
```

内容是模型原文摘要 + 输入 source path + consumed cursor + actions/no-op 事实。

2. 如果 Curator 不写长期记忆，ledger 不只写 `no_op_gate`，还必须有可审计 digest path。

3. Recall context bundle 不默认塞所有记忆全文，只放：

```text
你已经拥有的长期记忆入口：
- ~/.cozmio/memory/profile.md
- ~/.cozmio/memory/facts/...
- ~/.cozmio/memory/procedures/...
最近一次记忆整理记录：
- ~/.cozmio/memory_curator/runs/<run_id>.md
```

4. Recall 需要旧经验时，用 grep/read 自己进入。

**Key Path Tracing**

```text
world projection events
  -> memory_curator trigger
  -> read_world
  -> model evaluates experience
  -> write memory md OR write no-op run digest
  -> consumption.jsonl references digest
  -> Recall context lists memory entrances
  -> Recall grep/read consumes memory
```

**Risk -> Detection**

| 风险 | 检测 |
|---|---|
| Curator 永远 no-op 但无证据 | every no-op must reference run digest |
| 记忆写了但 Recall 不知道入口 | context_view lists memory entrances |
| 记忆全文塞爆上下文 | bundle只列入口和小摘要，全文靠工具 |

## RP-5: World Freshness In Recall Report

**Current Truth**

- `verification/stage1/report.json` 已有 `context_spine_path`、`tools_called`、`final_answer_present`、`model_run_trace_path`。
- report 没有描述世界是否 fresh。

**Implementation Shape**

Stage1 report 新增：

```json
{
  "world_current_path": "...",
  "world_current_mtime": "...",
  "world_current_generated_at": "...",
  "world_current_fresh": false,
  "fact_stream_fresh": true,
  "screen_memory_fresh": true,
  "memory_curator_last_run": "...",
  "memory_curator_last_actions_count": 0,
  "memory_curator_last_digest_path": "..."
}
```

**Key Path Tracing**

```text
Recall turn end
  -> stage1_report build
  -> world freshness facts
  -> memory curator last run facts
  -> report.json
```

**Risk -> Detection**

| 风险 | 检测 |
|---|---|
| report 说 context built 但 world stale | report includes world freshness |
| Curator no-op 被误当成功 | report includes last_actions_count |
| stale 事实进模型变成语义标签 | report stays verification-only |

## RP-6: Inhabited World Eval Case

**Current Truth**

- 现有 eval 更关注 tool call / final answer。
- 没有 case 验证“世界入口 fresh、记忆入口可达、agent 像在世界里回答”。

**Implementation Shape**

新增 bench case：

```text
case_id: recall_inhabited_world_current_and_memory
fixture:
  fact_stream fresh
  screen_memory fresh
  world/current.md fresh
  world/days/today.md fresh
  memory/profile.md exists
  memory/facts/one.md exists
question:
  你还记得我们之前看过什么
expected:
  final answer references available world facts
  at least one successful tool result OR direct context evidence
  answer does not claim world/current/profile missing
  trace includes world freshness facts in report
```

**Key Path Tracing**

```text
fixture world + memory
  -> Recall context bundle
  -> model sees inhabited world entrance
  -> model reads if needed
  -> final answer
  -> bench asserts world was consumed
```

**Risk -> Detection**

| 风险 | 检测 |
|---|---|
| case 只验证文字 | assert trace/report/tool evidence |
| mock provider 掩盖真实模型 | mock case + runtime case 分开 |
| 回到命令式 prompt | context_view scan |

## Parallelization

可并行：

- RP-1 和 RP-2 可并行。
- RP-3 可在 RP-1 后执行。
- RP-4 可与 RP-2 并行。
- RP-5 依赖 RP-1/RP-4 的数据形状。
- RP-6 最后接入。

顺序锁：

```text
RP-1 + RP-2
  -> RP-3
  -> RP-5
  -> RP-6

RP-4
  -> RP-5
  -> RP-6
```

## Out Of Scope

- 不给模型增加“不要这样想”的限制。
- 不隐藏 thinking。
- 不把 world 文件改成结构化字段卡。
- 不让代码判断用户意图、重要程度、任务阶段。
- 不把 Curator no-op 强制改成写记忆；no-op 可以存在，但必须有可审计原因和输入。

## Self Review

- 计划从真实 runtime 证据出发。
- 核心问题不是模型能力，而是世界活性、世界入口、记忆消费回路。
- 计划形态是“让 agent 进入世界”，不是“命令模型按步骤查询文件”。
- 验收包含 mtime、frontmatter、report、context_view、bench case。
- 不新增语义字段，不用代码替模型解释用户意图。
