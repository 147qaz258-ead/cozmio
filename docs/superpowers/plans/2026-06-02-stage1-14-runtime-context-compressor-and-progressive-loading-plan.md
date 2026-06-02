# Stage 1 Plan 14: Runtime Context Compressor And Progressive Loading

日期：2026-06-02

状态：READY_FOR_IMPLEMENTATION

输入：
- `docs/superpowers/specs/2026-05-31-agent-loop-methodology.md`
- `docs/superpowers/specs/2026-05-31-stage1-context-compression-and-world-agent-design.md`
- `docs/superpowers/plans/2026-06-02-stage1-12-bounded-world-compression-loop-plan.md`
- `docs/superpowers/plans/2026-06-02-stage1-13-unified-agent-memory-evaluation-plan.md`
- `verification/agent_memory_eval/20260601T201513Z/report.json`
- Hermes Agent context compression/caching docs: `https://hermes-agent.nousresearch.com/docs/developer-guide/context-compression-and-caching/`
- Hermes Agent configuration docs: `https://hermes-agent.nousresearch.com/docs/user-guide/configuration`

## 0. 这次计划解决什么

Plan 10-12 解决的是长期记忆的目录、Gold 压缩、branch/tree/spine 和后台 flywheel。

Plan 13 解决的是统一评估入口。

Plan 14 解决的是另一件事：**运行中的 Recall Agent 上下文不能线性膨胀，也不能靠裁掉旧消息来假装压缩完成。**

这次只处理当前用户问题的一轮 ReAct / 多轮短期会话上下文：

```text
system prompt
  + context bundle
  + short chat history
  + assistant tool_call
  + tool result
  + final assistant answer
```

它和 Plan 12 的长期 Gold 压缩不同：

- Plan 12：后台把原始世界压成长期记忆。
- Plan 14：前台/运行中把当前 agent loop 的上下文控制在预算内，并保留可追溯 handoff。

## 1. 当前仓库真实状态

### 1.1 Recall session 已经有预算门，但动作不完整

文件：`cozmio/src-tauri/src/recall_agent/session.rs`

当前事实：

- `MAX_HISTORY_TURNS = 20`
- `MAX_HISTORY_MESSAGES = MAX_HISTORY_TURNS * 6`
- `RecallSession::send()` 每轮构造：

```text
system message
  -> self.history
  -> new user message
  -> run_react()
```

- 进入 provider 前调用：

```rust
crate::context_budget_gate::measure_from_messages(...)
crate::context_budget_gate::evaluate_and_select_sources(...)
```

- 超预算时只写 `TraceEvent::CompactBoundary`，然后按消息数量裁剪 `self.history`。
- 当前没有把被裁掉的历史压成 model-readable handoff。
- 当前没有把旧工具结果替换成可追溯占位。
- 当前没有把 context budget 写入统一评估报告。

### 1.2 Reactor 已经把工具结果回灌，但只做 8KB 裁剪

文件：`cozmio/src-tauri/src/recall_agent/reactor.rs`

当前事实：

- `MAX_STEPS = 32`
- provider 每步结束后显式 match：
  - `Complete`
  - `ToolCallsRequested`
  - `LengthLimitReached`
  - `EmptyCompletion`
- 工具结果写入 trace 的完整 `TraceEvent::ToolResult`。
- UI raw chunk 使用 `clip_8kb()`。
- 回灌给下一轮模型的 `tool` message 使用 `clip_8kb(&tool_content)`。
- 最终回答由模型产生，并写回 `messages`。

缺口：

- 8KB 裁剪只发生在单个工具结果上，无法处理多工具、多轮后整体 prompt 膨胀。
- 裁剪后的工具结果没有稳定 trace ref / full-result ref 给模型回查。
- 旧工具结果留在 `history` 中时，没有按冷/热分层替换。

### 1.3 已存在 context_compactor，但没有接成运行时 handoff

文件：

- `cozmio/src-tauri/src/context_budget.rs`
- `cozmio/src-tauri/src/context_budget_gate.rs`
- `cozmio/src-tauri/src/context_compactor/types.rs`
- `cozmio/src-tauri/src/context_compactor/compact.rs`

当前事实：

- 已有机械预算类型：
  - chat history chars
  - tool result chars
  - world excerpt chars
  - compact summary chars
  - total chars
- 已有 `CompactionSourceRef` / `ContextCompactionPacket` / `ContextCompactionRun`。
- `build_compaction_prompt()` 要求模型输出纯文本 Markdown，不要 JSON/schema/后端字段。
- `run_compaction()` 只写 packet / prompt / summary，不负责调用模型。

缺口：

- 没有在 Recall runtime 超预算时真正调用 compactor。
- 没有把 compactor summary 注入下一轮 system/context。
- 没有把被替换的 source refs 保存在 session trace 中。

### 1.4 Context bundle 仍是固定梯子，不是全局预算分配器

文件：`cozmio/src-tauri/src/recall_agent/context_bundle.rs`

当前事实：

- 默认注入 `memory/spine.md`。
- 注入 branch index summary。
- `memory/project.md` 小文件全文注入，大文件只注入路径和大小。
- `world/current.md` 注入最多 2000 chars。
- session md 注入最多 3000 chars。
- compact/session summary 注入固定 char cap。

缺口：

- context bundle 按各段独立字符上限裁剪，没有总 prompt budget。
- 文件头注释仍残留 profile/skills 默认注入说法，和当前设计不一致。
- progressive loading 只在 project memory 上局部存在，未成为统一策略。

## 2. 本计划的设计锁

### 2.1 代码只做预算和替换，不做语义

允许代码判断：

- 字符数、token 估算、API 返回 token 数。
- message role、tool name、step、trace path、source ref。
- created_at / mtime / byte size。
- 哪些消息较旧。
- 哪些工具结果超过预算。

禁止代码判断：

- 哪条内容重要。
- 用户意图是什么。
- 任务是否卡住。
- 哪个 skill 被使用的语义选择。
- 哪段总结是否表达得好。

### 2.2 运行中压缩使用双轨

轨道 A：无模型的机械压缩。

- 旧工具结果替换为机械占位。
- 占位只含事实：tool name、step、bytes、trace ref、full result path、pruned_at。
- 不生成“这次工具结果说明了什么”。

轨道 B：有模型的 handoff summary。

- 超过 handoff 阈值时，调用模型把旧 chat/tool trajectory 压成普通 Markdown。
- 该 Markdown 是模型生成的语义摘要。
- 摘要必须附 source refs。
- 如果模型不可用，只写 mechanical handoff note，不能由代码编写自然语言结论。

### 2.3 分级加载只分“入口重量”，不分业务语义

L1：轻量入口。

- 文件名、路径、mtime、chars、estimated_tokens、source refs。
- skill / branch / chunk / project memory 的一句模型写入描述可以展示，但代码不解析它。

L2：中量索引。

- branch index summary。
- chunk list。
- handoff list。
- recent trace refs。

L3：全文读取。

- 模型通过 `read_memory` / `read` / `grep_memory` 显式读取。
- 默认上下文不塞完整旧世界、完整旧工具结果、完整 skill 文件。

### 2.4 最终回答仍必须由模型产生

Plan 14 不能引入任何 reactor 代答路径。

允许 UI 显示：

- budget warning chrome。
- tool output pruned chrome。
- handoff generated chrome。

禁止 UI / reactor 把这些 chrome 伪装成 assistant final answer。

## 3. Success Picture

### 主路径

用户连续问三轮问题，其中第一轮触发多个工具，工具结果累计超过预算。

结果：

- UI 仍展示工具运行过程。
- trace 保留完整工具结果。
- 下一轮模型上下文不再携带全部旧工具结果。
- 模型上下文里能看到机械占位和 handoff。
- 如果模型需要原文，可以按 trace/path/source ref 再读。
- 最后一轮仍由模型给出自然语言回答。

### 长会话路径

用户持续聊天超过预算阈值。

结果：

- old history 被压成 handoff Markdown。
- `self.history` 保留最新消息 + handoff 引用。
- 下一轮模型能从 handoff 恢复“刚才做到了哪里”。
- 被压缩内容能从 source refs 找回。

### Gold 消费路径

Plan 12 已经产生 Gold chunk/branch/spine。

结果：

- context bundle 默认优先给 spine + branch index + handoff。
- raw world 只作为低阶 fallback 或显式工具读取目标。
- `verification/stage1/context_view.md` 存在，并能看到 `memory/spine.md` 入口。

## 4. Acceptance Evidence

### 主路径证据

- 命令：

```powershell
cargo check -p cozmio --lib
cargo check -p cozmio --bin cozmio
powershell -NoProfile -ExecutionPolicy Bypass -File verification/scan_stage1_no_field_protocols.ps1
powershell -NoProfile -ExecutionPolicy Bypass -File verification/stage1/verify_runtime_context_compressor.ps1
```

- 期望：
  - exit code 0。
  - `verification/stage1/context_budget_report.json` 存在。
  - report 中至少包含一条 `tool_result_pruned` 事实记录。
  - report 中至少包含一条 `handoff_loaded` 或 `handoff_available` 事实记录。
  - trace JSONL 中出现 `CompactBoundary`，并且同 run 后续出现 final assistant answer。

### 长会话证据

- fixture 构造一段超过预算的 history + tool result。
- 期望：
  - `context_compactor/outputs/<session-id>/*.md` 或等价 runtime handoff path 存在。
  - handoff markdown 中含 source refs。
  - 被替换的 history 中不再出现完整大工具结果。
  - full result path / trace ref 可读。

### Gold 消费证据

- 用户启动 cozmio.exe 并完成一次 Recall chat 后：

```powershell
powershell -NoProfile -ExecutionPolicy Bypass -File verification/stage1/run_unified_agent_memory_eval.ps1
```

- 期望：
  - `gold_consumption` 不再因为 `verification/stage1/context_view.md` 缺失失败。
  - 如果 Plan 12 运行时尚未产生 branch/chunk，维度允许 WARN，但不能 FAIL 为“入口不存在”。

### 不属于这次

- 不实现重复流程自动固化为 skill。
- 不实现主动梦境 / 反事实推理。
- 不实现多节点记忆同步。
- 不改变 OCR 采集性能。

## 5. RP 列表

### RP-1：Context Budget Snapshot 与可评分报告

**Current Truth**

- `context_budget.rs` 能计算 chat/tool/world/compact/total chars。
- `session.rs` 只把 system prompt 之外的 messages 传给 `measure_from_messages()`。
- `verification/stage1/context_view.md` 是 Recall chat 后才生成的静态上下文视图。

**Implementation Shape**

新增或扩展：

```text
cozmio/src-tauri/src/context_budget_runtime.rs
verification/stage1/verify_runtime_context_compressor.ps1
```

`context_budget_runtime.rs` 提供：

```rust
pub struct ContextBudgetSnapshot {
    pub session_id: String,
    pub turn_id: String,
    pub created_at_ms: i64,
    pub system_chars: usize,
    pub chat_history_chars: usize,
    pub tool_result_chars: usize,
    pub world_excerpt_chars: usize,
    pub compact_summary_chars: usize,
    pub total_chars: usize,
    pub estimated_tokens: usize,
    pub sections: Vec<ContextBudgetSection>,
}

pub struct ContextBudgetSection {
    pub name: String,
    pub role: Option<String>,
    pub source_ref: Option<String>,
    pub chars: usize,
    pub estimated_tokens: usize,
    pub path: Option<String>,
}
```

字段只允许机械事实。禁止加入 semantic category。

**Key Path Tracing**

```text
RecallSession::send
  -> build_system_prompt_for_send_with_session
  -> build messages
  -> context_budget_runtime::snapshot_messages
  -> write verification/stage1/context_budget_report.json
  -> run_react
```

**Risk -> Detection**

| 风险 | 怎么发现 |
|---|---|
| system prompt 没计入 total | fixture 中 system 超大但 report total 没变 |
| report 写的是测试假数据 | mtime 必须晚于 Recall turn trace mtime |
| 出现语义字段 | Gate-0 / scan forbidden fields 命中 |

**Acceptance Evidence**

- `verify_runtime_context_compressor.ps1` 检查 report schema、mtime、sections、token estimate。
- `run_unified_agent_memory_eval.ps1` 增加 `context_budget` 维度读取该 report。

### RP-2：Tool Result Pruner，保留 trace ref，不保留旧大正文

**Current Truth**

- `reactor.rs` 当前把完整 `TraceEvent::ToolResult` 写入 trace。
- 同时把 `clip_8kb(tool_content)` 作为 `role="tool"` message 回灌给模型。
- 多轮以后，history 中会累积多个 8KB tool message。

**Implementation Shape**

新增纯函数：

```rust
pub fn prune_cold_tool_messages(
    messages: &mut Vec<ChatMessage>,
    budget: &ToolPruneBudget,
    refs: &[ToolResultRef],
) -> Vec<ToolPruneRecord>
```

替换内容格式：

```text
[tool_result_pruned tool=<name> step=<n> original_chars=<n> trace_ref=<path-or-id> full_result_path=<path>]
```

要求：

- 最近一轮工具结果保留正文。
- 旧工具结果按 created_at / message index 机械选择。
- 替换后仍是 `role="tool"`，保证 provider 消息结构不变。
- 完整工具结果必须能从 trace 或 full_result_path 找回。

**Key Path Tracing**

```text
reactor tool result
  -> trace full ToolResult
  -> role=tool message appended
  -> before next provider.chat_with_chunks
  -> prune_cold_tool_messages
  -> provider sees recent result + old mechanical refs
```

**Risk -> Detection**

| 风险 | 怎么发现 |
|---|---|
| 剪掉了最新工具结果，模型无法继续 | fixture 检查 latest tool message 未被 pruned |
| 占位不含 full ref | verifier 检查 `trace_ref` / `full_result_path` |
| 占位变成代码写的语义总结 | verifier 检查占位只含 key=value |

**Acceptance Evidence**

- 单测：2 个大工具结果 + 1 个最新工具结果，旧的被替换，最新的保留。
- `context_budget_report.json` 中 `tool_result_chars_after < tool_result_chars_before`。

### RP-3：Runtime Handoff Summary，旧轨迹压成模型文本

**Current Truth**

- `context_compactor::build_compaction_prompt()` 已能生成普通 Markdown 压缩 prompt。
- `run_compaction()` 只写 artifact，不调用模型。
- `session.rs` 超预算时没有调用 compactor。

**Implementation Shape**

新增 runtime handoff executor：

```text
cozmio/src-tauri/src/context_compactor/runtime_handoff.rs
```

输出路径：

```text
memory/handoffs/<session-id>/<compact-id>.md
memory/handoffs/<session-id>/<compact-id>.packet.json
memory/handoffs/<session-id>/<compact-id>.prompt.md
```

触发：

- total context 超过 `max_total_chars`。
- tool result pruner 后仍超过 `max_total_chars`。
- history message count 超过 `MAX_HISTORY_MESSAGES`。

调用模型：

- 使用现有 model provider / model_call_coordinator 的低优先级或同步保护路径。
- prompt 使用 `context_compactor::build_compaction_prompt()`。
- 输出必须是 Markdown 纯文本。
- 校验：
  - 非空。
  - 不超过 handoff target token。
  - 包含至少一个 source ref。
  - 不含 legacy raw-world 默认入口指令。

模型不可用 fallback：

```text
[handoff_unavailable session_id=<id> source_count=<n> packet_path=<path> reason=<provider_error_kind>]
```

fallback 只写机械事实，不写自然语言总结。

**Key Path Tracing**

```text
RecallSession::send
  -> budget snapshot over limit
  -> build ContextCompactionPacket from cold messages/tool refs
  -> call model for handoff
  -> write memory/handoffs/<session-id>/<compact-id>.md
  -> replace cold messages with handoff ref
  -> rebuild system/context
  -> run_react
```

**Risk -> Detection**

| 风险 | 怎么发现 |
|---|---|
| handoff 生成但没有注入下一轮 | context_view.md 不含 latest handoff path |
| handoff 无 source refs | verifier FAIL |
| model 不可用时代码编故事 | fallback 文件只允许 bracket key=value |

**Acceptance Evidence**

- fixture provider 返回固定 Markdown handoff。
- 下一轮 context bundle 包含 latest handoff excerpt/path。
- trace 同时有 `CompactBoundary` 和 final assistant answer。

### RP-4：Progressive Loading 统一入口，不默认塞全文

**Current Truth**

- `context_bundle.rs` 对 `memory/project.md` 已做小文件全文 / 大文件路径+meta。
- `memory/spine.md` 仍按 8000 chars 注入。
- branch index summary 会注入。
- 文件头注释仍提到 profile/skills 默认注入，与当前主线不一致。

**Implementation Shape**

统一 context bundle 分层：

```text
L1 always loaded:
  - memory/spine.md excerpt, hard cap
  - tree_index branch summary
  - latest handoff path + excerpt
  - project memory meta

L2 loaded when under budget:
  - small project memory excerpt
  - latest session summary excerpt
  - compact summary excerpt

L3 loaded by tool:
  - full branch
  - full chunk
  - full project memory
  - full handoff
  - raw world files
```

要求：

- `context_bundle.rs` 输出每个 section 的 chars / source path 给 RP-1 snapshot。
- 删除或修正 profile/skills 默认注入的 stale comments。
- 不恢复旧 `memory/profile.md` / `memory/skills/*.md` 全文默认注入。

**Key Path Tracing**

```text
build_context_bundle_for_session
  -> collect candidate sections
  -> budget allocator keeps L1
  -> adds L2 while under total budget
  -> emits section ledger
  -> inject_context_bundle
```

**Risk -> Detection**

| 风险 | 怎么发现 |
|---|---|
| raw world 又默认进入大上下文 | `verify_recall_gold_memory_entrance.ps1` 检查 Gold before raw |
| profile/skill 旧入口复活 | Gate-0 + context_view.md grep |
| 总预算仍失控 | `context_budget_report.json` total 超阈值 |

**Acceptance Evidence**

- `context_view.md` 可见 spine / branch / handoff 入口。
- raw world 只作为 path/fallback 出现，不作为大段默认正文出现。
- `context_budget_report.json` sections 能解释每段来源和大小。

### RP-5：把 Context Compressor 纳入统一评估

**Current Truth**

- Plan 13 runner 已有：
  - `static_guard`
  - `gold_consumption`
  - `tool_call_correctness`
  - `evidence_grounding`
  - `memory_retention`
- 最近统一评估 FAIL：
  - `gold_consumption`：`context_view.md` 不存在。
  - bench/memory suite 多项 SKIP。

**Implementation Shape**

扩展：

```text
verification/stage1/run_unified_agent_memory_eval.ps1
verification/stage1/eval_manifest.json
verification/stage1/verify_runtime_context_compressor.ps1
```

新增维度：

```text
context_budget
context_compression
handoff_consumption
```

评分规则：

- `context_budget`：
  - report exists。
  - total_chars <= configured max 或 status=WARN 且有 CompactBoundary。
- `context_compression`：
  - 大工具 fixture 触发 prune。
  - prune 后有 full trace ref。
- `handoff_consumption`：
  - handoff 文件存在。
  - context_view 或 next prompt includes handoff path/excerpt。

**Key Path Tracing**

```text
Recall runtime
  -> context_budget_report.json
  -> verify_runtime_context_compressor.ps1
  -> run_unified_agent_memory_eval.ps1
  -> verification/agent_memory_eval/<run-id>/report.json
```

**Risk -> Detection**

| 风险 | 怎么发现 |
|---|---|
| 评估只看静态文件，不看运行时 | script 检查 mtime freshness |
| FAIL 被错误降成 PASS | report reason 必须写明 missing file / stale / over budget |
| 维度重复混乱 | `verification/README.md` 更新 active surface |

**Acceptance Evidence**

- 不带 `-Fast -SkipBench` 运行统一评估时，新增维度进入 report。
- 第一次没有 runtime chat 时允许 FAIL/WARN，但 reason 必须指向缺失的运行时证据。

### RP-6：Trace 记录压缩边界和 pruned refs

**Current Truth**

- `TraceEvent::CompactBoundary` 已存在。
- `model_run_trace.rs` 已记录 model/tool/final answer 过程。
- Plan 8 已加入 stop control 和 repeated tool stats。

**Implementation Shape**

扩展 TraceEvent 或 ModelRunEvent，只加机械事件：

```text
ContextBudgetSnapshot
ToolResultPruned
HandoffWritten
HandoffLoaded
```

事件字段限制：

- session_id
- step
- chars_before / chars_after
- source_ref
- path
- created_at_ms
- trace_ref
- status
- error_kind

禁止字段：

- `AGENTS.md` 中列出的 FORBIDDEN_FIELDS。
- 任何把模型语义判断固定成代码路由字段的新增字段。

**Key Path Tracing**

```text
budget snapshot
  -> trace event ContextBudgetSnapshot
tool pruner
  -> trace event ToolResultPruned
handoff writer
  -> trace event HandoffWritten
context bundle load
  -> trace/report event HandoffLoaded
```

**Risk -> Detection**

| 风险 | 怎么发现 |
|---|---|
| trace 事件变成语义协议 | Gate-0 命中 |
| UI 把 trace 事件当回答 | Chat.js final answer source 仍只读 model final chunk |
| 压缩不可追溯 | verifier 从 pruned ref 打开原 trace/path |

**Acceptance Evidence**

- Trace 中 pruned/handoff 事件和原 ToolResult 能串起来。
- UI 最终回答仍来自 `final_answer` chunk / assistant message。

### RP-7：修正 stale 文档和旧入口

**Current Truth**

- `context_bundle.rs` 文件头仍描述 profile/skill 默认入口。
- `claude-progress.txt` 里仍有旧 Plan 04 profile/skills 运行时待验内容。
- `feature_list.json` 可能同时记录旧 profile/skills 入口和新 memory_runtime 入口。

**Implementation Shape**

修正：

- `context_bundle.rs` 注释。
- `feature_list.json` 状态说明。
- `claude-progress.txt` 下一步交接。
- 必要时同步 `AGENTS.md`，但只同步原则和当前优先级，不添加新 forbidden 词。

**Key Path Tracing**

```text
doc/comment cleanup
  -> future implementer reads same entrance
  -> no old profile/skill default injection resurrected
```

**Risk -> Detection**

| 风险 | 怎么发现 |
|---|---|
| 执行者按旧注释恢复旧入口 | context_view grep profile/skills default injection |
| 文档写成新的字段协议 | Gate-0 + manual plan scan |

**Acceptance Evidence**

- `context_bundle.rs` 注释与实现一致。
- `feature_list.json` 标记 Plan 14 status。
- `claude-progress.txt` 写明下一 session 要先跑 runtime chat 再统一评估。

## 6. 验证命令

静态：

```powershell
cargo check -p cozmio --lib
cargo check -p cozmio --bin cozmio
powershell -NoProfile -ExecutionPolicy Bypass -File verification/scan_stage1_no_field_protocols.ps1
```

Plan 14 专项：

```powershell
powershell -NoProfile -ExecutionPolicy Bypass -File verification/stage1/verify_runtime_context_compressor.ps1
```

统一评估：

```powershell
powershell -NoProfile -ExecutionPolicy Bypass -File verification/stage1/run_unified_agent_memory_eval.ps1
```

运行时 M3：

```text
1. 启动 cozmio.exe
2. 用聊天页触发至少一轮工具调用
3. 继续追问，制造短期上下文连续性
4. 检查：
   - verification/stage1/context_view.md
   - verification/stage1/context_budget_report.json
   - memory/handoffs/<session-id>/
   - model_runs / recall trace JSONL
   - verification/agent_memory_eval/latest.json
```

## 7. 和后续 Skill Flywheel 的关系

重复流程自动沉淀为 skill 不在 Plan 14 实现。

Plan 14 是 skill flywheel 的前置条件：

- 没有运行时压缩，skill 发现会被旧工具结果和 raw world 淹没。
- 没有 handoff，skill 发现无法知道一段试错轨迹的完成边界。
- 没有 trace refs，skill 无法回到原始证据。
- 没有 progressive loading，skill 文件会再次变成默认塞全文。

Plan 15 才处理：

```text
trace/handoff/gold branch
  -> 模型识别重复流程
  -> 生成普通 Markdown skill
  -> L1 skill index 默认加载
  -> L3 skill body 按需读取
  -> 下一次命中后记录 consumed evidence
  -> 成功/失败反馈更新 skill 文本
```

## 8. A-F 自我审查

**A. Spec 输入完整**

- 已读 `agent-loop-methodology`。
- 已读 `stage1-context-compression-and-world-agent-design`。
- 已依据 Plan 13 统一评估结果制定下一步。

**B. Current Truth 真实**

- 当前状态来自 `session.rs`、`reactor.rs`、`context_budget.rs`、`context_budget_gate.rs`、`context_compactor/types.rs`、`context_compactor/compact.rs`、`context_bundle.rs`。
- 没有假设现有 compactor 已经接入运行时 handoff。

**C. 数据流闭环**

- 用户消息进入 Recall session。
- 预算 snapshot 记录。
- 工具结果 trace 保留。
- 旧工具结果 pruned。
- 旧轨迹 handoff。
- handoff 回到 context bundle。
- 模型继续 ReAct。
- 最终回答由模型输出。
- 统一评估读取运行时证据。

**D. 语义边界**

- 代码只处理预算、路径、source refs、mtime、chars、tokens。
- 模型负责 handoff summary 的语义压缩。
- 没有引入业务字段或卡片协议。

**E. 验收可裁决**

- 每个 RP 都有命令、文件、mtime、trace 或 report 证据。
- 运行时缺失会 FAIL/WARN，不会伪装 PASS。

**F. 口子词扫描**

- 本计划禁止执行者自行决定“重要内容”。
- 所有选择顺序按预算、时间、来源、大小机械裁决。
- 需要模型语义时，通过 compaction prompt 产生 Markdown，并附 source refs。
