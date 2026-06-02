# Stage 1 Plan 01：World Session Markdown 与 Context Bundle

日期：2026-05-31

输入 spec：
- `docs/superpowers/specs/2026-05-31-stage1-context-compression-and-world-agent-design.md`
- `cozmio_stage1_targets.md`

Tier：2

## Current Truth

- 已有 `world/current.md` 和 `world/days/YYYY-MM-DD.md` 方向。
- Stage 1 修正版要求增加 `world/sessions/<session-id>.jsonl` 和 `world/sessions/<session-id>.md`。
- 现有 Recall chat 需要一个自然语言/Markdown context bundle，不允许恢复旧 `prompt_context` 字段包。
- 通用工具路线已经存在：`read / grep / glob`。

## Acceptance Evidence

主路径：
- 用户正常使用 20 分钟。
- 文件 `world/sessions/<session-id>.md` fresh。
- Chat 问“我刚才在做什么”，模型用 `glob/grep/read` 查 world/session 文件并给最终自然语言回答。

证据：
- `powershell -NoProfile -ExecutionPolicy Bypass -File verification/scan_stage1_no_field_protocols.ps1` exit 0。
- `cargo check -p cozmio --lib` exit 0。
- `cargo check -p cozmio --bin cozmio` exit 0。
- `cozmio.log` 出现 world session writer fresh write log。
- `verification/stage1/report.json` 中 case `world_session_recall` PASS。

## RP-1：World Session Writer

**Current Truth**
- world projector 已处理 current/day 文件。
- session-level 文件缺少稳定 Stage 1 contract。

**Implementation Shape**
- 新建 `world_projector/session.rs`。
- 写入：

```text
world/sessions/<session-id>.jsonl
world/sessions/<session-id>.md
```

- JSONL 行包含机械事实：时间、source、window title、process、url/file path、frame_id、segment_id、ocr excerpt、event_id。
- Markdown 只把 JSONL 中事实转成人类可读 timeline。
- session id 由 app start 或 explicit chat/session boundary 生成。

**Key Path Tracing**

```text
fact_stream + screen_memory reader
  -> world_projector/session.rs
  -> sessions/<id>.jsonl
  -> sessions/<id>.md
  -> read/grep/glob visible
```

**Risk -> Detection**

| 风险 | 检测 |
|---|---|
| session md 混入语义词 | semantic scan + Gate-0 |
| 文件只生成不更新 | mtime check fail |
| session id 每秒变化 | report detects too many session files |

**Acceptance Evidence**
- `world/sessions/*.md` fresh。
- `grep` 命中窗口标题或 OCR 原文。

## RP-2：Context Bundle Builder

**Current Truth**
- 旧 `prompt_context` 使用字段化 packet，不适合恢复。
- Recall chat 需要可读上下文。

**Implementation Shape**
- 新建 `recall_agent/context_bundle.rs`。
- 输入：
  - user message
  - short chat history
  - current world file path
  - recent session file paths
  - compact summary path list
  - available tools list
- 输出 Markdown string。
- 不输出 `current_screen`、`task_context`、`long_term_memory` 字段名。

**Key Path Tracing**

```text
recall_send_message
  -> RecallSession history
  -> context_bundle::build
  -> provider request messages
  -> model may use read/grep/glob
```

**Risk -> Detection**

| 风险 | 检测 |
|---|---|
| bundle 恢复旧字段名 | snapshot test fail |
| bundle 过大 | token budget test fail |
| 不包含 world 路径 | stage1 bench fail |

**Acceptance Evidence**
- snapshot 测试包含 world/session file paths。
- snapshot 不含 forbidden field names。

## RP-3：Recall Tool Prompt 更新

**Current Truth**
- Tool 已经是通用 read/grep/glob。
- 模型需要知道 world/session 文件在哪里，但不能被要求输出业务字段。

**Implementation Shape**
- system/context 中添加自然语言说明：

```text
最近世界事实在 ~/.cozmio/world/current.md、days/、sessions/ 中。
需要查证时使用 read/grep/glob。
```

- 不新增 `session_search` 工具；this business tool is not allowed.

**Key Path Tracing**

```text
context bundle lists world paths
  -> model calls glob/grep/read
  -> tool result back to model
  -> final answer
```

**Risk -> Detection**

| 风险 | 检测 |
|---|---|
| 模型不查 world | bench tool_call_presence fail |
| 工具结果太大 | compaction plan handles later |

**Acceptance Evidence**
- bench case sees at least one `grep` or `read` on world/session path。

## M1/M2/M3

- M1：master commit includes session writer/context bundle.
- M2：default chat path calls context bundle builder.
- M3：fresh `world/sessions/*.md` and log line exist after runtime.

## A-F 自审

- A. 输入完整：Stage 1 corrected spec + targets。
- B. Current Truth 真实：current/day world exists; session file missing。
- C. 数据流闭环：fact -> file -> tool -> model answer。
- D. 风险映射完整。
- E. 口子词清零。
- F. 验证可机械执行。
