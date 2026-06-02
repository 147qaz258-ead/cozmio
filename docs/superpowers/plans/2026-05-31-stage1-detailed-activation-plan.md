# Cozmio Stage 1 详细实施计划：先压缩上下文，再激活旧模块机械能力

日期：2026-05-31

输入：
- `docs/superpowers/specs/2026-05-31-stage1-context-compression-and-world-agent-design.md`
- `docs/superpowers/specs/2026-05-31-legacy-module-activation-design.md`

## 总目标

Stage 1 的落地目标不是复活旧主动系统，而是让 Cozmio 具备 Claude-Code-style Agent 底座：

```text
通用工具 + 可读世界文件 + compact summary + message stream UI + subagent/task 隔离 + Markdown 能力文件
```

所有语义表达都由模型在最终回答或 Markdown 文件里自然生成。代码只处理事实、文件、预算、权限、错误、transcript。

## Gate-0：纠错护栏

**目标**

防止之前的字段化设计再次进入代码。

**改动**

- 新增 `verification/scan_stage1_no_field_protocols.ps1`。
- 扫描 `cozmio/src-tauri/src`、`docs/superpowers/plans`、`docs/superpowers/specs`。
- 允许在“禁止列表/历史错误”上下文中出现旧名。
- 禁止实现文件中出现：
  - `recap_card`
  - `page_anchor`
  - `flow_candidate`
  - `skill_draft`
  - `session_search`
  - `skill_search`

**验收**

```powershell
powershell -ExecutionPolicy Bypass -File verification/scan_stage1_no_field_protocols.ps1
```

exit 0。

## RP-1：World Session Markdown

**目标**

让最近一段电脑过程以普通 Markdown / JSONL 出现在世界文件中，供 `read / grep / glob` 使用。

**改动**

- 在 world projector 增加 session rolling writer。
- 产物：

```text
world/sessions/<session-id>.jsonl
world/sessions/<session-id>.md
```

- JSONL 每行写机械事实。
- Markdown 只组织事实，不写语义结论。

**不做**

- 不建 session_search 工具。
- 不写状态词。
- 不写页面类型判断。

**验收**

- 运行 20 分钟后 `world/sessions/*.md` 有 fresh mtime。
- `grep` 能搜到窗口标题、OCR 原文、文件名。
- semantic scan 通过。

## RP-2：Context Bundle Builder

**目标**

替换旧 `prompt_context` 的字段化 packet，改成 Agent 可读的 Markdown bundle。

**改动**

- 新建 `context_bundle_builder`。
- 输入：
  - user message
  - short chat history
  - compact summary path
  - world/current.md
  - relevant world/session file paths
  - available tools
- 输出普通 Markdown string。

**不做**

- 不输出 `current_screen`、`task_context`、`long_term_memory` 这种字段名。
- 不追加固定“记忆建议”尾巴。

**验收**

- snapshot 测试确认 bundle 可读。
- scan 确认没有 FORBIDDEN_FIELDS。
- chat prompt 中能看到 world 文件路径和自然语言上下文。

## RP-3：Context Compactor

**目标**

从旧 `memory_compaction.rs` 拆出真正有用的压缩能力。

**改动**

- 新建 `context_compactor`。
- 复用：
  - packet 构建。
  - source refs。
  - token / char / line budget。
  - prompt/artifact 文件落盘。
- 删除：
  - run-guide promotion。
  - topic note。
  - proposal 语义。
- 输出：

```text
memory/compact/<session-id>/<compact-id>.packet.json
memory/compact/<session-id>/<compact-id>.prompt.md
memory/compact/<session-id>/<compact-id>.summary.md
```

**验收**

- 构造超预算 fixture 后生成 summary.md。
- 下一轮 chat context 引用 summary.md。
- transcript 写 compact boundary。

## RP-4：Daily Context Summary

**目标**

从旧 `daily_dream.rs` 拆出每日上下文压缩，不保留梦境/提议产品语义。

**改动**

- 新建 `daily_context_summary`。
- 输出 pending review Markdown。
- 只从 world/session/compact facts 取 source refs。

**验收**

- 手动命令生成：

```text
memory/daily/YYYY-MM-DD.packet.json
memory/daily/YYYY-MM-DD.prompt.md
memory/daily/YYYY-MM-DD.summary.md
```

- summary 不自动进入长期有效记忆。

## RP-5：Message Stream UI

**目标**

UI 不解析业务字段，只渲染 Agent stream。

**改动**

- Chat UI 支持：
  - assistant text
  - tool use/result
  - compact boundary
  - subagent/task status
  - file link
  - error chrome
- 模型写 Markdown 时直接渲染 Markdown。
- 模型写文件时显示可打开文件链接。

**验收**

- JS syntax check pass。
- UI scan 不出现旧字段协议。
- 手动 chat 能看到工具、错误、文件链接。

## RP-6：Subagent / Task Runtime

**目标**

提供可选上下文隔离能力，让主 Agent 自己决定是否委派。

**改动**

- 新建 `agent` 或 `task` 工具。
- 子 Agent 独立 transcript：

```text
agents/subagents/<parent-session-id>/agent-<agent-id>.jsonl
```

- 主 Agent 收到：
  - final text summary，或
  - output file path。
- 大量工具结果不进入主 history。

**验收**

- fixture 触发一个子 Agent。
- 子 Agent transcript 存在。
- 主会话 history 中只有子 Agent final result，不含全部工具过程。
- UI 显示 running/completed。

## RP-7：Markdown Skill

**目标**

Skill 是普通 Markdown 能力文件，不是 schema。

**改动**

- 支持用户确认后写：

```text
skills/<name>.md
```

- UI 只编辑整个 Markdown 文本。
- Recall 用 `glob/grep/read` 命中。

**验收**

- 用户保存一个 Markdown skill。
- 下一轮问相关问题时，模型通过通用工具读到它。
- 回答自然引用该文件路径或标题。

## RP-8：Legacy Mechanical Extraction

**目标**

按旧模块激活设计拆工程骨架。

**改动顺序**

1. 从 `main_loop.rs` 拆 `runtime/model_health.rs`。
2. 从 `main_loop.rs` 拆 `runtime/output_inbox.rs`。
3. 从 `executor_adapter.rs` 拆 `external_task_trace.rs`。
4. 从 `autonomy.rs` 拆 `permission_budget.rs`。
5. 从 `ledger.rs` 拆 `trace_journal.rs`。

**不做**

- 不恢复 shadow。
- 不恢复 decision queue。
- 不恢复 task proposal。
- 不恢复 popup。

**验收**

- 每个新模块有单测。
- archive 模块不被 default mainline 调用。
- cargo check pass。

## RP-9：Stage 1 Runtime Bench

**目标**

验证不是“文档正确”，而是主链路真的工作。

**bench cases**

1. 连续追问：第二问能用第一问历史。
2. 世界检索：模型用 `grep/read/glob` 找 world/session 文件。
3. 压缩续聊：compact 后仍能回答前文。
4. 子 Agent 隔离：子 Agent 工具洪水不污染主 history。
5. Markdown Skill：保存后被通用工具命中。
6. 错误可见：模型端点或工具失败不空白。

**验收**

```powershell
cargo run --release --bin cozmio-eval -- stage1
```

输出 `verification/stage1/report.json`。

## M1 / M2 / M3

M1：

```powershell
git log master --since=2026-05-31 -- cozmio/src-tauri/src docs/superpowers verification feature_list.json claude-progress.txt
```

M2：

- default mainline spawn world/session projector。
- default chat uses context bundle builder。
- default chat can use compact summary.
- subagent/task tool enabled only as tool capability, not fixed workflow。

M3：

- fresh `world/sessions/*.md`
- fresh `memory/compact/**/*.summary.md`
- fresh `agents/**/*.jsonl`
- fresh `skills/*.md` after user confirmation
- `cozmio.log` 有 model route、tool call、compact、subagent evidence

## 当前第一执行项

第一步不是激活旧模块。

第一步是 Gate-0。先让代码库以后无法再长出字段化 Stage 1 设计。然后做 RP-1/RP-2，把世界文件和 context bundle 打通。压缩和旧模块拆分排在后面。
