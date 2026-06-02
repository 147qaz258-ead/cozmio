# Stage 1 Plan 03：Subagent / Task Runtime 与 Message Stream UI

日期：2026-05-31

输入 spec：
- `docs/superpowers/specs/2026-05-31-stage1-context-compression-and-world-agent-design.md`
- `docs/superpowers/specs/2026-05-31-legacy-module-activation-design.md`

Tier：2

## Current Truth

- Claude Code subagent 的关键是按需委派和上下文隔离，不是固定工作流。
- Cozmio 现有 Chat UI 已能渲染 tool/error/thinking 的一部分。
- 旧 `executor_adapter.rs` 有事件白名单和 transcript ref，可拆成 `external_task_trace`。

## Acceptance Evidence

- Gate-0 exit 0。
- 子 Agent fixture 产生 `agents/subagents/<parent-session-id>/agent-<agent-id>.jsonl`。
- 主 history 只追加子 Agent final result 或 output path。
- UI 显示 subagent running/completed。
- `node --check cozmio/src-tauri/src/components/Chat.js` exit 0。
- `cargo check -p cozmio --bin cozmio` exit 0。

## RP-1：Agent Tool Schema

**Current Truth**
- 当前工具集是 read/grep/glob，缺少隔离长任务的 agent/task 工具。

**Implementation Shape**
- 新增 `agent` 或 `task` 工具。
- 输入只包含机械信息：
  - directive text
  - allowed tools
  - cwd/root
  - max turns
  - parent session id
- 不包含业务语义字段。

**Key Path Tracing**

```text
main model tool_call(agent)
  -> create subagent session
  -> run independent loop
  -> write subagent transcript
  -> return final text/path to main model
```

**Risk -> Detection**

| 风险 | 检测 |
|---|---|
| 每次都固定调用 subagent | bench detects calls in simple case |
| 子 Agent 递归创建子 Agent | guard detects parent marker |
| 子 Agent transcript 污染主 history | history test |

**Acceptance Evidence**
- simple chat case has no agent tool call。
- broad-search fixture has one agent tool call。

## RP-2：Subagent Transcript Store

**Current Truth**
- Existing recall traces are not subagent-isolated.

**Implementation Shape**
- 新建：

```text
agents/subagents/<parent-session-id>/agent-<agent-id>.jsonl
```

- Append:
  - user directive
  - assistant message
  - tool call
  - tool result
  - error
  - final text

**Key Path Tracing**

```text
subagent loop
  -> transcript append per event
  -> final result returned to parent
```

**Risk -> Detection**

| 风险 | 检测 |
|---|---|
| transcript missing tool result | pairing test |
| huge transcript read into parent | parent result size test |

**Acceptance Evidence**
- JSONL exists and has tool_call/tool_result pairs。

## RP-3：Task Output File

**Current Truth**
- Claude Code task output lands in file and UI tails it.
- Cozmio lacks generic output file path for background agent work.

**Implementation Shape**
- Add task output path:

```text
agents/tasks/<task-id>.output.md
```

- UI can tail last bytes and open full file.
- Main Agent receives file path and short final text.

**Key Path Tracing**

```text
long subagent/task output
  -> output.md
  -> UI tail
  -> parent final result includes path
```

**Risk -> Detection**

| 风险 | 检测 |
|---|---|
| huge output enters main context | max result test |
| output file not readable by read tool | path allowlist test |

**Acceptance Evidence**
- output.md exists and `read` can read it.

## RP-4：Message Stream UI

**Current Truth**
- Chat.js currently has tool/error rendering but no subagent/task/compact boundary.

**Implementation Shape**
- Extend registry/rendering for:
  - subagent_started
  - subagent_completed
  - task_output_path
  - compact_boundary
- No business field rendering.

**Key Path Tracing**

```text
backend RawChunk
  -> Chat.js renderChunk
  -> visible status/file/error/text
```

**Risk -> Detection**

| 风险 | 检测 |
|---|---|
| UI parses business fields | Gate-0 |
| subagent finishes but final answer absent | bench tool-then-final |

**Acceptance Evidence**
- JS syntax pass。
- UI snapshot/manual fixture shows subagent status and final answer。

## M1/M2/M3

- M1：commits include agent tool and UI rendering。
- M2：agent tool exposed in recall tool specs, not fixed workflow。
- M3：fresh subagent transcript and task output file.

## A-F 自审

- A-F satisfied by explicit RPs and mechanical evidence.
