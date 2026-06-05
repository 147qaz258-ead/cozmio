# Stage 1 Plan 20: Recall Path Root Runtime Context Contract

日期：2026-06-06

状态：ready-for-pickup

输入 spec：`docs/superpowers/specs/2026-06-05-recall-path-root-tool-contract-design.md`

类型：Agent 系统型 / Recall 上下文入口 / 工具路径契约 / 模块自治 context provider

## 0. Plan Position

本计划把 `2026-06-05-recall-path-root-tool-contract-design.md` 落成可执行 RP。

目标不是优化 prompt 文案。目标是把路径、root、入口用途、工具错误和工具输出的事实边界收回到运行时模块和工具执行端。

第一体验：

```text
用户问“你记得我和 Codex 聊过什么吗？”
Recall 能从动态入口用途选择 world/memory 检索，用 read/grep/glob 读取真实证据，并且不会把空文件、文件大小、路径错误反推成“系统中没有”。
```

### 模块完整性原则

本计划不采用“因为当前文件内容不稳定，所以先隐藏、降级或弱暴露”的推进方式。

正确推进方式：

```text
先锁定模块目标形态 -> 让模块自己声明入口/职责/写入源 -> 默认暴露正式入口 -> 用真实模型行为暴露问题 -> 回修对应模块
```

错误推进方式：

```text
文件为空或内容差 -> 从动态上下文隐藏 -> 让验证先通过 -> 后续再补
```

如果 `memory/user.md`、`memory/world.md`、`memory/workflow.md` 是记忆模块的正式子入口，本计划必须把它们作为记忆模块目标形态的一部分暴露，并用职责说明和行为验收锁住。不得把它们降成“可选弱入口”来规避问题。文件内容不好时，优先追写入源和职责契约，不新建替代文件，也不靠 prompt 兼容。

## 1. Current Truth

已读文件：

- `docs/superpowers/specs/2026-06-05-recall-path-root-tool-contract-design.md`
- `claude-progress.txt`
- `feature_list.json`
- `verification/last_result.json`
- `cozmio/src-tauri/src/recall_agent/context_bundle.rs`
- `cozmio/src-tauri/src/recall_agent/prompts/system.md`
- `cozmio/src-tauri/src/recall_agent/tool_client.rs`
- `cozmio/src-tauri/src/agent_query_api/tools/mod.rs`
- `cozmio/src-tauri/src/agent_query_api/tools/shared/path_validation.rs`
- `cozmio/src-tauri/src/agent_query_api/tools/read/mod.rs`
- `cozmio/src-tauri/src/agent_query_api/tools/grep/mod.rs`
- `cozmio/src-tauri/src/agent_query_api/tools/glob/mod.rs`
- `cozmio/src-tauri/src/agent_query_api/tools/registry.rs`

当前代码事实：

- `context_bundle.rs` 约 780 行，已经超过项目单文件 400 行规范。它同时负责 root 读取、entrypoint 枚举、metadata 渲染、路径展示、event_count 读取、latest session/handoff 查找和测试。
- `path_validation.rs` 约 446 行，也超过 400 行。它同时负责 alias expansion、canonicalize、permission root check、write parent creation、glob prefix 和测试。
- `read/mod.rs` 当前 tool result header 输出 canonical absolute path、hash、total_lines、size、served。`size` 和 absolute path 会进入模型-facing tool result。
- `grep/mod.rs` 当前无 path 时默认搜 `data_dir/world`，header 输出 canonical absolute root。
- `glob/mod.rs` 当前输出 mtime + canonical absolute path。
- `ToolError` 已有 `requested_path`、`resolved_path`、`allowed_roots`、`accepted_path_forms`，但没有 `root_alias`、`display_path`、`status`、`suggested_paths`、`coverage` 这组 spec 需要的结构。
- `system.md` 仍静态列举 `world/`、`memory/`、`workspace/`、`traces/`，并写了稳定物理根说明。spec 要求具体入口来自动态 context provider。
- `context_bundle.rs` 当前仍注入 `exists`、`missing`、`bytes`、`mtime`、`event_count`，其中 `bytes`、`mtime`、存在状态会诱发模型把机械元信息当内容事实。
- 现有 `ToolContext` 已从 `capabilities/roots.json` 加载 `CapabilityManifest`，有 `readable_roots()`、`writable_roots()`、`alias_paths()`、`root_has_capability()`。
- 现有工具注册表已经把工具 description 放回各工具 `prompt.rs`，`registry.rs` 只薄聚合。
- 工作树当前有未跟踪 spec：`docs/superpowers/specs/2026-06-05-recall-path-root-tool-contract-design.md`。
- 原计划若在 `recall_agent/runtime_context/providers.rs` 中硬编码所有 world/memory/workspace entry，会违反模块自治：聚合层会再次变成中央入口事实所有者。
- `memory/user.md`、`memory/world.md`、`memory/workflow.md` 当前内容质量不能作为隐藏它们的理由。若它们属于目标记忆模块，就必须暴露正式职责并通过写入源/读取行为验证。

不可扩大规则：

- 不继续往 `context_bundle.rs` 增加新职责。
- 不继续往 `path_validation.rs` 增加新职责。
- 任何被触达文件超过 400 行时，本计划优先拆成小模块。
- 新模块单文件目标小于 300 行，硬上限 400 行。
- verification 脚本只扫描契约，不新增语义分类。

## 2. Acceptance Evidence

### 主路径：动态入口用途 + 工具检索

证据：

- 命令：`cargo test -p cozmio recall_agent::runtime_context --lib`
- 期望：exit code 0；测试证明动态 context provider 输出 `world/current.md`、`world/days/<date>.md`、`memory/MEMORY.md` 及短 `affordance`。
- 期望：测试同时证明 memory provider 输出正式子入口 `memory/user.md`、`memory/world.md`、`memory/workflow.md` 的职责 affordance，且这些 affordance 不声明当前内容状态。
- 命令：`cargo test -p cozmio recall_agent::context_bundle --lib`
- 期望：exit code 0；测试证明 bundle 包含 affordance，不包含 `bytes`、`mtime`、`exists`、`missing`、绝对 runtime path。
- 命令：`powershell -NoProfile -ExecutionPolicy Bypass -File verification/stage1/verify_recall_path_root_runtime_context.ps1`
- 期望：exit code 0；脚本检查静态 prompt 不列具体入口，动态 context 包含短用途提示，context bundle 不含文件元信息。

### 工具路径：display path 与 resolved path 分离

证据：

- 命令：`cargo test -p cozmio agent_query_api::tools::shared --lib`
- 期望：exit code 0；测试证明 alias-relative path 可解析到 resolved path，并能渲染回 display path。
- 命令：`cargo test -p cozmio agent_query_api::tools::read --lib`
- 期望：exit code 0；read 的模型-facing header 使用 `display_path`，不包含 canonical absolute path 或 `size=`.
- 命令：`cargo test -p cozmio agent_query_api::tools::grep --lib`
- 期望：exit code 0；grep 的 no-match 结果包含 `status="no_matches"`、`searched_path`、`root_alias` 或 `display_path`，不包含语义结论。
- 命令：`cargo test -p cozmio agent_query_api::tools::glob --lib`
- 期望：exit code 0；glob 输出 display path，不输出 mtime 给模型-facing body。

### 错误恢复：错误路径不产生系统结论

证据：

- 命令：`cargo test -p cozmio agent_query_api::tools::shared::path_validation --lib`
- 期望：exit code 0；`memory/DOES_NOT_EXIST.md` 返回 `error_kind=file_not_found`，包含 `requested_path`、`resolved_path`、`root_alias`、`available_roots`、`suggested_paths`。
- 命令：`powershell -NoProfile -ExecutionPolicy Bypass -File verification/stage1/verify_recall_path_root_runtime_context.ps1`
- 期望：脚本检查 Rust/prompt/doc 不出现把 `file_not_found`、`empty_file`、`0 bytes` 映射为“系统中没有”的实现。

### 模型可见字面量回放门

证据：

- 命令：`cargo test -p cozmio recall_agent::context_bundle --lib`
- 期望：从 bundle 抽取的 `world/current.md`、`world/days/<date>.md`、`memory/MEMORY.md` 可直接传给 `tool_read` 或 `tool_grep` fixture。
- 命令：`cargo test -p cozmio agent_query_api::tools::registry --lib`
- 期望：tool registry 与 provider specs / HTTP whitelist 无 drift。

### Stage 1 gate

证据：

- 命令：`powershell -NoProfile -ExecutionPolicy Bypass -File verification/scan_stage1_no_field_protocols.ps1`
- 期望：exit code 0。
- 命令：`cargo check -p cozmio --lib`
- 期望：exit code 0。
- 命令：`cargo check -p cozmio --bin cozmio`
- 期望：exit code 0。

### M1 / M2 / M3

- M1：改动 commit 后运行 `git log master --since=2026-06-06 -- cozmio/src-tauri/src/recall_agent cozmio/src-tauri/src/agent_query_api/tools verification/stage1 docs/superpowers/plans docs/superpowers/specs`，结果非空。
- M2：`recall_send_message` 主线仍注册；`agent_query_api` tools 路由仍注册；上下文 bundle 仍由 Recall session 注入 `<world-snapshot>`。
- M3：重启 `cozmio.exe` 后发送一条 Recall 问题，`cozmio.log` 或 runtime timeline 里出现 read/grep/glob tool events，且 context/debug view 不含 absolute runtime path、bytes、mtime。

## 3. RP Overview

执行顺序固定：

1. RP-0：拆出 runtime context 小模块，停止扩大 `context_bundle.rs`。
2. RP-1：实现模块级 `ContextProvider` / entrypoint / affordance。
3. RP-2：改 `context_bundle.rs` 只聚合 provider 输出，移除元信息注入。
4. RP-3：实现 shared display-path / tool-result formatter。
5. RP-4：扩展工具错误恢复 payload。
6. RP-5：清理 system prompt 与 tool prompt 的静态路径事实。
7. RP-6：增加验证脚本与 bench/fixture。
8. RP-7：flywheel 同步。

## 4. Ready For Pickup RPs

### RP-0：拆出运行时上下文模块

**Current Truth**

- `context_bundle.rs` 约 780 行，承担过多职责。
- `context_bundle.rs` 现有 `file_entry_line` 同时做 path display、metadata read、event_count read、line render。
- `path_validation.rs` 约 446 行，后续不再增加显示路径和 result formatting 逻辑。

**Implementation Shape**

新增目录：

```text
cozmio/src-tauri/src/recall_agent/runtime_context/
  mod.rs
  entry.rs
  providers.rs
  render.rs
```

`mod.rs` 只 re-export：

```rust
pub mod entry;
pub mod providers;
pub mod render;

pub use entry::{ContextAffordance, ContextEntry, ContextRoot};
pub use providers::build_recall_runtime_context;
pub use render::render_recall_runtime_context;
```

`entry.rs` 定义机械结构：

```rust
pub struct ContextRoot {
    pub provider: &'static str,
    pub root_alias: String,
    pub read: bool,
    pub write: bool,
    pub resolver: &'static str,
}

pub struct ContextEntry {
    pub provider: &'static str,
    pub root_alias: String,
    pub display_path: String,
    pub affordance: ContextAffordance,
    pub read: bool,
    pub write: bool,
}

pub struct ContextAffordance {
    pub text: String,
}
```

`affordance.text` 只能描述入口适合的查询类型。

禁止字段：

```text
exists
missing
mtime
bytes
size
contains
latest
importance
user_intent
task_stage
```

**Key Path Tracing**

```text
RecallSession::send
  -> build_context_bundle_for_session
  -> runtime_context::build_recall_runtime_context
  -> runtime_context::render_recall_runtime_context
  -> inject_context_bundle(system.md, rendered_context)
```

**Risk → Detection**

| 风险 | 怎么发现 |
|---|---|
| `context_bundle.rs` 继续膨胀 | verification 脚本检查文件行数，`context_bundle.rs` 必须下降到 400 行以内或本 RP 不算完成 |
| affordance 被写成内容事实 | 单测扫描 `ContextAffordance` 输出不含 `exists` / `bytes` / `mtime` / `contains` |
| 中央聚合层拼绝对路径 | 单测检查 rendered context 不含 `data_dir.display()` |

**Acceptance Evidence**

- [ ] `cargo test -p cozmio recall_agent::runtime_context --lib` exit 0
- [ ] `context_bundle.rs` 行数小于 400，或仅保留旧测试导致超过 400 时必须把测试移入 `runtime_context` 子模块同轮完成

### RP-1：模块级 ContextProvider 声明入口与 affordance

**Current Truth**

- `ToolContext` 已可从 `capabilities/roots.json` 读取 `CapabilityManifest`。
- `context_bundle.rs` 当前手写 world/memory/traces/root 文案。
- `world_projector`、`memory_runtime`、workspace discovery 不是 context bundle 的所有者。

**Implementation Shape**

新增模块自治 provider。各模块声明自己的入口，`recall_agent/runtime_context/providers.rs` 只收集，不拥有入口事实。

新增或修改：

```text
cozmio/src-tauri/src/world_projector/context_provider.rs
cozmio/src-tauri/src/memory_runtime/context_provider.rs
cozmio/src-tauri/src/recall_agent/runtime_context/providers.rs
```

若 workspace discovery 尚无独立模块，本计划只允许在 `runtime_context/providers.rs` 暂放 `workspace/` provider，并在同一 RP 的 Risk 中标记为待迁移。不得把 world/memory 的入口事实也放进中央聚合层。

每个 provider 实现统一形状：

```rust
pub fn recall_context_entries(data_dir: &Path) -> Vec<ContextEntry>
pub fn recall_context_roots(data_dir: &Path) -> Vec<ContextRoot>
```

聚合层实现：

```rust
pub fn build_recall_runtime_context(data_dir: &Path, session_id: &str) -> RecallRuntimeContext {
    let mut roots = Vec::new();
    let mut entries = Vec::new();
    roots.extend(world_projector::context_provider::recall_context_roots(data_dir));
    entries.extend(world_projector::context_provider::recall_context_entries(data_dir));
    roots.extend(memory_runtime::context_provider::recall_context_roots(data_dir));
    entries.extend(memory_runtime::context_provider::recall_context_entries(data_dir));
    // workspace provider may remain temporary here until project discovery owns it.
    RecallRuntimeContext { roots, entries }
}
```

Provider 目标如下：

```text
world_projector:
  world/current.md — 最近屏幕世界投影，可用于查刚才发生过什么
  world/days/<date>.md — 当日屏幕世界投影，可用于按日期查证
  world/sessions/ — secondary/debug 会话时间线目录，不默认作为第一检索入口

memory_runtime:
  memory/MEMORY.md — 记忆索引入口，可按索引继续读取正文
  memory/user.md — 用户长期画像、偏好、稳定原则和明确拒绝方向入口
  memory/world.md — 模型长期世界笔记入口
  memory/workflow.md — 反复工作流程和协作方式入口

workspace/project discovery:
  workspace/ — 当前授权工作区入口

trace/audit:
  traces/ — debug/audit only，不默认作为 Recall 回答证据入口
```

大小写决策：

- 如果当前运行时实际文件仍是 `user.md`，provider 输出 `memory/user.md`。
- 不在本计划内重命名 `user.md` 到 `USER.md`。
- 计划和验证以实际运行时文件为准，避免制造新迁移。

记忆子入口规则：

- 不允许因为文件当前为空、内容差或写入源未稳定而隐藏正式入口。
- affordance 只写职责，不写“已有内容 / 已更新 / 为空 / 可靠”。
- 如果模型读取后发现内容无用，验收应把问题归因到该文件的写入源或职责契约，而不是把入口从上下文移除。
- `memory/MEMORY.md` 应索引这些子入口；动态上下文也可以直接列出这些正式子入口，便于真实使用暴露问题。

**Key Path Tracing**

```text
CapabilityManifest roots
  -> provider map by alias
  -> ContextRoot + ContextEntry
  -> render visible dynamic context
```

**Risk → Detection**

| 风险 | 怎么发现 |
|---|---|
| provider 输出裸路径无用途 | 单测要求每个默认 entry 的 affordance 非空 |
| provider 输出文件内容事实 | 单测禁止 affordance 包含 existence/size/mtime/status words |
| workspace/root 没有 manifest 时全丢 | fallback 测试覆盖 legacy world/memory roots |
| 中央聚合层重新硬编码 world/memory 入口事实 | 静态扫描：world/memory entry literal 必须来自对应模块 `context_provider.rs` |
| 用隐藏/降级规避坏记忆文件 | fixture：`memory/user.md` 为空时仍在动态入口中出现，模型读取结果只证明该文件为空 |

**Acceptance Evidence**

- [ ] `cargo test -p cozmio recall_agent::runtime_context::providers --lib` exit 0
- [ ] fixture 中无 `capabilities/roots.json` 时仍输出 `world/` 和 `memory/` 基础入口
- [ ] 静态检查证明 `world/current.md` 由 `world_projector/context_provider.rs` 声明，`memory/user.md` / `memory/world.md` / `memory/workflow.md` 由 `memory_runtime/context_provider.rs` 声明

### RP-2：Context Bundle 只聚合动态上下文

**Current Truth**

- `context_bundle.rs:file_entry_line` 当前输出 `(exists, N bytes, mtime=...)` 或 `(missing)`。
- 现有测试断言 `bytes`、`exists`、`0 bytes`、`missing`。
- `system.md` `<world-snapshot>` 是运行时注入点。

**Implementation Shape**

改 `context_bundle.rs`：

```rust
pub fn build_context_bundle_for_session(data_dir: &Path, session_id: &str) -> String {
    let ctx = runtime_context::build_recall_runtime_context(data_dir, session_id);
    runtime_context::render_recall_runtime_context(&ctx)
}
```

删除或移动：

- `file_entry_line`
- `read_event_count_prefix`
- `tilde_path`
- `find_latest_session_md`
- `find_latest_handoff_md`
- `find_latest_summary_md`
- `find_recent_daily_summaries`
- branch metadata rendering中 `KB` / `refs` 的模型-facing 输出

保留：

- `inject_context_bundle`
- 只验证 `<world-snapshot>` replacement 的小测试

Rendered context 形态：

```text
## Runtime Entrypoints

- `world/current.md` — 最近屏幕世界投影，可用于查刚才发生过什么
- `world/days/2026-06-06.md` — 当日屏幕世界投影，可用于按日期查证
- `memory/MEMORY.md` — 记忆索引入口，可按索引继续读取正文
- `memory/user.md` — 用户长期画像、偏好、稳定原则和明确拒绝方向入口
- `memory/world.md` — 模型长期世界笔记入口
- `memory/workflow.md` — 反复工作流程和协作方式入口

Use read / grep / glob to inspect content before answering.
```

禁止输出：

```text
exists
missing
bytes
mtime
event_count
KB
refs
%LOCALAPPDATA%
C:\Users
~/.cozmio/
```

**Key Path Tracing**

```text
system.md <world-snapshot>
  -> build_context_bundle_for_session
  -> rendered runtime entries
  -> provider call sees action affordance, not content facts
```

**Risk → Detection**

| 风险 | 怎么发现 |
|---|---|
| 空文件元信息再次进入 prompt | `verify_recall_path_root_runtime_context.ps1` grep 失败 |
| 裸路径导致模型不知道查 world | unit test requires affordance text next to every entry |
| 移除 latest session 后丢 discoverability | `world/sessions/` directory entry remains with affordance |
| 记忆入口因当前内容差被隐藏 | unit test requires memory 子入口始终出现在 rendered context 中，且无内容状态断言 |

**Acceptance Evidence**

- [ ] `cargo test -p cozmio recall_agent::context_bundle --lib` exit 0
- [ ] `powershell -NoProfile -ExecutionPolicy Bypass -File verification/stage1/verify_recall_path_root_runtime_context.ps1` exit 0

### RP-3：工具输出使用 display path，不向模型暴露元信息

**Current Truth**

- `read` header：`<file path="ABS" hash="..." total_lines="..." size="..." served="..." />`
- `grep` header：`<grep pattern="..." mode="..." root="ABS" />`
- `glob` body：`RFC3339\tABS_PATH`
- 这些输出进入模型-facing tool result。

**Implementation Shape**

新增：

```text
cozmio/src-tauri/src/agent_query_api/tools/shared/display_path.rs
cozmio/src-tauri/src/agent_query_api/tools/shared/result_format.rs
```

`display_path.rs`：

```rust
pub fn display_path_for_tool(ctx: &ToolContext, resolved: &Path) -> String
```

规则：

- 如果 `resolved` 在某个 alias root 下，输出 `alias/rest`。
- 如果不在 alias root 下，输出原 absolute path 只用于 debug/audit，不进模型-facing body。

`result_format.rs` 输出：

```text
read:
<file path="world/current.md" hash="..." total_lines="..." served="1-20" />

grep:
<grep pattern="Codex" mode="content" searched_path="world/" status="ok" />
<grep pattern="Codex" mode="content" searched_path="world/" status="no_matches" />

glob:
<glob pattern="world/days/*.md" matches="2" />
world/days/2026-06-06.md
world/days/2026-06-05.md
```

Debug/resolved path 存放位置：

- 可以进入 trace / runtime event；
- 不进入 model-facing tool result body；
- HTTP JSON 可保留 structured debug field only if `debug=true` 参数存在。本计划不新增 `debug=true` 参数。

**Key Path Tracing**

```text
tool_read canonical path
  -> display_path_for_tool
  -> model-facing header
  -> content lines

tool_grep search_root
  -> display path
  -> status ok/no_matches

tool_glob matches
  -> display path list
```

**Risk → Detection**

| 风险 | 怎么发现 |
|---|---|
| canonical absolute path 泄露给模型 | unit tests assert output does not contain `ctx.data_dir.display()` |
| `size` 继续诱导模型 | unit tests assert read output does not contain `size=` |
| glob 失去排序 | existing sort test remains, but output line no longer contains mtime |

**Acceptance Evidence**

- [ ] `cargo test -p cozmio agent_query_api::tools::read --lib` exit 0
- [ ] `cargo test -p cozmio agent_query_api::tools::grep --lib` exit 0
- [ ] `cargo test -p cozmio agent_query_api::tools::glob --lib` exit 0

### RP-4：扩展工具错误恢复 payload

**Current Truth**

- `ToolError` 已含 `requested_path`、`resolved_path`、`allowed_roots`、`accepted_path_forms`。
- `ToolError::file_not_found_with_recovery` 只根据少数 alias 派生 accepted forms。
- `map_tool_error` 输出 `error`、`detail` 和已有 recovery fields。
- spec 需要 `root_alias`、`available_roots`、`suggested_paths`、`status`。

**Implementation Shape**

修改 `ToolError`：

```rust
pub struct ToolError {
    pub error_kind: String,
    pub message: String,
    pub status: String,
    pub requested_path: String,
    pub resolved_path: String,
    pub root_alias: String,
    pub available_roots: Vec<String>,
    pub suggested_paths: Vec<String>,
    pub accepted_path_forms: Vec<String>,
}
```

兼容：

- `allowed_roots` 在 JSON 中保留一版 release，值等于 `available_roots`。
- 新代码读取 `available_roots`。

`file_not_found_with_recovery` 改为接受 `&ToolContext`：

```rust
ToolError::file_not_found_with_recovery(ctx, requested, resolved)
```

`suggested_paths` 只来自机械规则：

- matched alias root；
- root-level known entry，例如 `world/current.md`、`memory/MEMORY.md`；
- same basename sibling suggestion。

禁止：

- 根据 query pattern 推断语义路径；
- 针对 Codex 特判；
- 生成 `search session memory` 这类不存在工具建议。

**Key Path Tracing**

```text
path_validation canonicalize fails
  -> ToolError::file_not_found_with_recovery(ctx, raw, expanded)
  -> map_tool_error JSON
  -> RecallToolClient ToolResponse.body
  -> reactor injects tool_result
```

**Risk → Detection**

| 风险 | 怎么发现 |
|---|---|
| 新字段破坏旧 HTTP callers | handler tests assert old `allowed_roots` still present |
| suggested_paths 变成语义建议 | unit tests use generic missing file and assert suggestions are root/filename based |
| root alias 无法识别 | tests cover `memory/DOES_NOT_EXIST.md` and `~/.cozmio/memory/foo.md` |

**Acceptance Evidence**

- [ ] `cargo test -p cozmio agent_query_api::tools::shared::path_validation --lib` exit 0
- [ ] `cargo test -p cozmio recall_agent::tool_client --lib` exit 0

### RP-5：清理 system prompt 和 tool prompt 静态路径事实

**Current Truth**

- `system.md` 静态列举 `world/`、`memory/`、`workspace/`、`traces/`。
- `read/prompt.rs` description 写 `~/.cozmio/{world,memory}/...`。
- `grep/prompt.rs` description 写 `~/.cozmio/{world,memory}/...`。
- `glob/prompt.rs` description 提 mtime-desc order。

**Implementation Shape**

`system.md` 保留稳定行为：

```text
具体入口以本轮动态上下文和工具 registry 为准。
用 read / grep / glob 查证入口内容。
工具错误只代表本次 requested/resolved path 的执行结果。
```

删除静态根列表：

```text
- `world/`
- `memory/`
- `workspace/`
- `traces/`
```

工具 descriptions 改为 capability-root wording：

```text
read: 读取运行时允许 root 下的文件。优先使用动态上下文里的 alias-relative path。
grep: 在运行时允许 root 下搜索文本。path 省略时使用默认 evidence root。
glob: 按模式列出运行时允许 root 下的路径。结果使用 display path。
```

禁止写：

```text
~/.cozmio/{world,memory}
%LOCALAPPDATA%
C:\Users
exists
mtime
bytes
```

**Key Path Tracing**

```text
provider model_specs()
  -> tool prompt description
  -> model sees capability affordance
  -> path literals come from dynamic context only
```

**Risk → Detection**

| 风险 | 怎么发现 |
|---|---|
| prompt 仍硬编码 runtime path | verification script scans system.md and prompt.rs |
| 工具 affordance 被删成裸 schema | registry visible_index test plus prompt tests assert descriptions mention alias-relative path |
| system prompt 变成回答句式训话 | scan rejects fixed sentence rules about “不能说系统中没有” |

**Acceptance Evidence**

- [ ] `cargo test -p cozmio agent_query_api::tools::registry --lib` exit 0
- [ ] `powershell -NoProfile -ExecutionPolicy Bypass -File verification/stage1/verify_recall_path_root_runtime_context.ps1` exit 0

### RP-6：验证脚本与 Recall Codex fixture

**Current Truth**

- `verification/stage1/eval_manifest.json` 已维护 active scripts。
- `recall-agent-bench` 是 Recall/Curator/backend 改动的指定验证 skill，但本计划先增加静态 + fixture gates。
- 现有 `verification/last_result.json` 记录上一轮 chat runtime visibility。

**Implementation Shape**

新增：

```text
verification/stage1/verify_recall_path_root_runtime_context.ps1
```

检查：

1. `context_bundle.rs` 不含 `bytes` / `mtime` / `(exists` / `(missing` 的模型-facing render。
2. `recall_agent/prompts/system.md` 不列 `world/current.md`、`memory/MEMORY.md`、`~/.cozmio`、`%LOCALAPPDATA%`、`C:\Users`。
3. `read/mod.rs` tool result 不含 `size=`.
4. `grep/mod.rs` result 包含 `status`.
5. `glob/mod.rs` result 不输出 mtime line format。
6. 新 `runtime_context` 模块存在并被 `mod.rs` 注册。
7. `world/current.md` / `world/days/<date>.md` 的 entry literal 只允许出现在 `world_projector/context_provider.rs`、测试 fixture 和文档中。
8. `memory/MEMORY.md` / `memory/user.md` / `memory/world.md` / `memory/workflow.md` 的 entry literal 只允许出现在 `memory_runtime/context_provider.rs`、测试 fixture 和文档中。
9. rendered context 必须包含 memory 子入口 affordance，且不包含“empty / missing / exists / bytes / mtime / reliable / unstable”等内容状态词。
10. `scan_stage1_no_field_protocols.ps1` 仍可通过。

更新：

```text
verification/stage1/eval_manifest.json
```

新增 active entry：

```json
{
  "id": "recall_path_root_runtime_context",
  "script": "verification/stage1/verify_recall_path_root_runtime_context.ps1",
  "layer": "static_guard",
  "active": true
}
```

Fixture：

- 增加一个 mock/provider 或 tool fixture：`memory/MEMORY.md` 为空或很小，`world/current.md` 含 `Codex` 文本。
- 期望 trace 出现 `grep` 或 `read` on `world/` before final answer。
- 不在本计划新增专用工具。
- 增加一个 memory fixture：`memory/user.md` 为空，`memory/world.md` / `memory/workflow.md` 有或无内容均可；期望动态上下文仍列出三者正式职责 affordance，最终回答只能说“该文件读取结果为空/无命中”，不能让入口从上下文消失。

**Key Path Tracing**

```text
static guard
  -> detects prompt/context/tool-result regression
fixture
  -> proves dynamic affordance points model to world evidence
```

**Risk → Detection**

| 风险 | 怎么发现 |
|---|---|
| 静态脚本只查文件存在 | script 检查具体 forbidden strings 和 required module references |
| fixture 变成语义打分 | fixture 只检查 tool path coverage 和 final answer citation presence |
| eval manifest 未同步 | script id must appear in `eval_manifest.json` |
| 为了通过 Codex fixture 隐藏坏记忆入口 | memory fixture 要求正式子入口仍可见，且空文件只影响读取结果 |

**Acceptance Evidence**

- [ ] `powershell -NoProfile -ExecutionPolicy Bypass -File verification/stage1/verify_recall_path_root_runtime_context.ps1` exit 0
- [ ] `powershell -NoProfile -ExecutionPolicy Bypass -File verification/scan_stage1_no_field_protocols.ps1` exit 0

### RP-7：Flywheel Sync

**Current Truth**

- `feature_list.json` 当前 `current_task_id` 仍是 Plan 15。
- `claude-progress.txt` 当前 focus 是 chat runtime visibility 和 several runtime-pending Stage 1 fixes。
- `verification/last_result.json` 当前记录 chat runtime visibility。
- 新 spec 仍未跟踪。

**Implementation Shape**

更新：

```text
feature_list.json
claude-progress.txt
verification/last_result.json
```

`feature_list.json` 增加：

```text
id: STAGE1-PLAN20-RECALL-PATH-ROOT-RUNTIME-CONTEXT-2026-06-06
status: pass_static_runtime_pending
verification_script: cargo check ... + Gate-0 + verify_recall_path_root_runtime_context.ps1
```

`claude-progress.txt` 顶部增加：

```text
Stage 1 Plan 20 Recall Path Root Runtime Context: static complete / runtime pending ...
```

`verification/last_result.json` 写本计划验证结果，包含：

- files_changed
- verification list
- M1/M2/M3
- next_steps

**Key Path Tracing**

```text
implementation verification
  -> last_result.json
  -> feature_list.json
  -> claude-progress.txt
```

**Risk → Detection**

| 风险 | 怎么发现 |
|---|---|
| 文档说完成但 last_result 仍是旧任务 | last_result eval_name must match Plan 20 |
| feature_list 未反映实际状态 | feature id must exist and status match verification |
| M3 被误报完成 | last_result.m1_m2_m3.m3 remains pending until app restart evidence exists |

**Acceptance Evidence**

- [ ] `verification/last_result.json` `eval_name` 为 `recall_path_root_runtime_context_2026_06_06`
- [ ] `feature_list.json` 包含 Plan 20 entry
- [ ] `claude-progress.txt` 顶部包含 Plan 20 handoff

## 5. File Split Contract

本计划实施时执行以下文件拆分：

| 当前文件 | 当前行数 | 动作 |
|---|---:|---|
| `recall_agent/context_bundle.rs` | 780 | 缩成 placeholder injection + top-level assembly；entry/root/provider/render/test 移到 `runtime_context/` |
| `agent_query_api/tools/shared/path_validation.rs` | 446 | 不再新增 display/result 逻辑；新增 `display_path.rs` 和 `result_format.rs` |
| `read/mod.rs` | 218 | 可修改，不新增复杂 formatter |
| `grep/mod.rs` | 294 | 可修改，不新增 shared display 逻辑 |
| `glob/mod.rs` | 160 | 可修改，不新增 shared display 逻辑 |

执行者不得用“为了少动文件”作为理由继续扩大 `context_bundle.rs` 或 `path_validation.rs`。

## 6. Out Of Scope

不做：

- 不新增 `search_codex_chat`、`search_session_memory` 等专用语义工具。
- 不重命名运行时 `memory/user.md`。
- 不修改 Bronze database schema。
- 不新增 vector search。
- 不让代码判断用户问的是不是 Codex 聊天。
- 不把 “找不到时怎么说” 写成固定 assistant 句式。
- 不把文件大小、mtime、exists/missing 再作为模型上下文。

## 7. Verification Commands

最终本地验证顺序：

```powershell
cargo check -p cozmio --lib
cargo check -p cozmio --bin cozmio
cargo test -p cozmio recall_agent::runtime_context --lib
cargo test -p cozmio recall_agent::context_bundle --lib
cargo test -p cozmio agent_query_api::tools::shared --lib
cargo test -p cozmio agent_query_api::tools::read --lib
cargo test -p cozmio agent_query_api::tools::grep --lib
cargo test -p cozmio agent_query_api::tools::glob --lib
cargo test -p cozmio agent_query_api::tools::registry --lib
powershell -NoProfile -ExecutionPolicy Bypass -File verification/scan_stage1_no_field_protocols.ps1
powershell -NoProfile -ExecutionPolicy Bypass -File verification/stage1/verify_recall_path_root_runtime_context.ps1
```

Runtime M3：

```text
1. Restart cozmio.exe.
2. Ask Recall: 你记得我和 Codex 聊过什么吗？
3. Confirm runtime timeline or trace shows read/grep/glob on world/ or memory/.
4. Confirm answer cites real evidence or limits coverage without claiming global absence.
5. Confirm context/debug view has no absolute runtime path, bytes, mtime, exists/missing.
```

## 8. A-F Self Review

**A. Spec 输入完整**

- [x] 已读 spec：`docs/superpowers/specs/2026-06-05-recall-path-root-tool-contract-design.md`
- [x] Success picture 已翻译成 Acceptance Evidence
- [x] Claude Code 对照结论被落实为 affordance，不落实为 content fact

**B. Current Truth 真实**

- [x] 计划引用了已读文件和当前行数
- [x] 计划记录了当前元信息注入点：`file_entry_line`、read/grep/glob headers
- [x] 计划记录了已有 `ToolContext` / `ToolError` 基础

**C. 数据流闭环**

- [x] 动态 context 从 provider 到 bundle 到 system prompt 注入路径完整
- [x] 工具路径从 alias input 到 resolved path 到 display result 路径完整
- [x] 错误 payload 从 path validation 到 HTTP body 到 RecallToolClient 路径完整

**D. 风险映射检测**

- [x] 每个 RP 有 Risk → Detection
- [x] 包含大文件继续膨胀风险
- [x] 包含 prompt-only 退化风险

**E. 口子词扫描**

- [x] 计划中的实现决策已经固定
- [x] 无执行者自由选择入口
- [x] 无“按情况补充工具”开放口子

**F. 验证可机械执行**

- [x] Acceptance Evidence 都是命令、退出码、文件或 trace 证据
- [x] M1/M2/M3 写明
- [x] Gate-0 写明
