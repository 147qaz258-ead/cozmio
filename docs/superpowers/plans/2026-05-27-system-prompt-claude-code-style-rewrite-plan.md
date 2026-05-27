# Recall Agent system.md Claude Code 风格重写 + 工具单文件架构重组实施计划(Plan-C1)

Date: 2026-05-27(扩展:加入 RP-0 工具架构重组)
Type: Tier 2 计划(prompt 重写 + 工具描述同步 + 工具一目录一文件架构 + Microcompact prompt section + numeric anchors)
Status: Drafted v2, awaiting user accept

## v2 修订说明

v1 草案只重写 prompt 文本,不改工具实现架构。v2 新增 **RP-0:工具架构重组**——把 read/grep/glob 三工具从单一 25KB 文件 `world_tools.rs` 拆成 Claude Code 风格的"一目录一工具":

```
agent_query_api/
└── tools/
    ├── mod.rs            # 公共 ToolContext / ToolError / 路径校验 helpers
    ├── read/
    │   ├── mod.rs        # tool_read 实现
    │   ├── prompt.rs     # 工具描述(Claude Code 风格,给模型看)
    │   └── handler.rs    # HTTP /tools/read 路由处理
    ├── grep/
    │   ├── mod.rs
    │   ├── prompt.rs
    │   └── handler.rs
    └── glob/
        ├── mod.rs
        ├── prompt.rs
        └── handler.rs
```

理由(用户原话):"项目在快速迭代环节,现在的架构不利于快速迭代"。
具体痛点:
- `world_tools.rs` 已 25KB,Plan-C2 加 Microcompact + 删旧 4 工具时还要再翻一遍,易漏
- `server.rs` 1 文件管 14 个 route + 3 个 world handler + auth + health,接近 10KB
- `provider.rs::recall_tool_specs()` 硬编码 7 工具 JSON spec,混在 1700 行 provider 里

拆完后:
- 加新工具 = 加新目录,不动其他工具(零交叉污染)
- 删工具 = 删目录(Plan-C2 删旧 4 工具变成"删 4 目录")
- 工具描述跟实现在同一目录,不会改 prompt 忘改 schema

## 起点宣言:**先抄再超越**

本 plan 的设计哲学:**不发明新风格,直接搬 Claude Code 验证过的形态**。
- 如果 Claude Code 用 numeric anchor("≤100 words"),cozmio 也用
- 如果 Claude Code 用 `<system-reminder>` 标签注入,cozmio 也用
- 如果 Claude Code 用 SUMMARIZE_TOOL_RESULTS section 提示模型"记下要点",cozmio 也用
- **超越**留到 plan 跑通后,基于真实 trace 数据再迭代

cozmio 的差异化不在 prompt 风格,在**世界形状**(world projector + memory 6 类)。Prompt 风格本身就是工程标准化的事,抄是聪明,发明是自负。

## Anchors / Inputs

上游 spec(必读 + 不修改):
- `docs/superpowers/specs/2026-05-27-world-anchor.md` §3.2(在场)+ §6.3(工具不能"召唤世界")
- `docs/superpowers/specs/2026-05-27-event-projection-and-curated-notes-spec.md` §4(工具表 = 3 + Curator write)
- `docs/superpowers/specs/2026-05-26-recall-agent-loop-tool-fault-anchor.md` §6(FORBIDDEN_FIELDS / 工具描述风格)
- `AGENTS.md` 第一硬约束(语义边界 — 代码不传意图)

工程参考(直接抄机制,源码已读):
- Claude Code `src/constants/prompts.ts`(`getSimpleIntroSection` / `getSimpleSystemSection` / `getSimpleDoingTasksSection` / `getActionsSection` / `getUsingYourToolsSection` / `getSimpleToneAndStyleSection` / `getOutputEfficiencySection` / `SUMMARIZE_TOOL_RESULTS_SECTION`)
- Claude Code `src/services/compact/microCompact.ts`(`COMPACTABLE_TOOLS` 集合 + `TIME_BASED_MC_CLEARED_MESSAGE`)
- Claude Code `src/tools/{FileReadTool,GrepTool,GlobTool}/prompt.ts`(工具自描述)

历史 plan(继承精神,不冲突):
- `docs/superpowers/plans/2026-05-25-existential-system-prompt-rewrite-plan.md`(5/26 已完成的"存在式"重写,本 plan 在它之上扩展,**不**回退)

## 这份 plan 干什么

把 cozmio 当前 system.md(已是存在式风格)**扩展为 Claude Code 11-section 模式**,并把 7 个工具描述重写为放权风格。同时**重组工具架构为一目录一工具**,跟 Claude Code 同款。

**强约束**:本 plan 是 prompt + 描述 + 文件物理重组,**不动**任何工具的功能逻辑,**不动** reactor 主循环,**不删**旧 4 工具。

## 不属于本计划

- **Microcompact 真清理实现**(替换老 tool result → "[Old tool result content cleared]")→ Plan-C2,需要改 reactor.rs/session.rs
- **删除旧 4 工具**(grep_screen / read_screen / grep_memory / read_memory)→ Plan-C2(本 plan 把旧 4 工具的实现位置也整理一下,但**不删**)
- **`<world-snapshot>` 注入 now.md / current.md 内容到 system prompt**(在场层落地)→ Plan-C3,需要等 world projector M3 跑通
- **bench baseline 跑一次**(recall-agent-bench skill)→ 独立 RP,本 plan 完成后立即跑
- **CLI 全集 / today.md / days/ backfill** → 独立 plan(projection 扩展)

## Flywheel Bootstrap

- `claude-progress.txt`: 存在
- `feature_list.json`: current_task_id = PROJECTION-BOOTSTRAP-CURRENT-AND-DAY-2026-05-27;本 plan 落地后切换为 SYSTEM-PROMPT-CLAUDE-CODE-STYLE-REWRITE-2026-05-27
- `verification/last_result.json`: 存在(projection_bootstrap_current_and_day 结果)
- HEAD: `892ef244` `feat(cozmio-intro): Remotion intro video project scaffold`
- DEPRECATION-OF-OLD-ACTIVE-AND-DECISION-2026-05-27: 派遣中(由另一 worker 推进,本 plan 与之**正交不冲突**)

## Current Truth(从仓库读出来的真实状态)

### 当前 system.md(本 plan 重写的对象)

文件:`cozmio/src-tauri/src/recall_agent/prompts/system.md`

当前内容 23 行(读完整文件验证),已是"存在式"风格,主要 section:
- 时间锚 `{{NOW_RFC3339}}` / `{{NOW_UNIX_MS}}` / `{{NOW_TZ_OFFSET}}`(存在,保留)
- "你刚被一个用户的问题召回"(**违反** world-anchor §3.2 在场 — "召回"暗示模型不在场,要改成"你一直在这里")
- "你的感官 / 你看不到的 / 你的边界 / 你的能力上限 / 你的长期记忆索引"(5 个小节,简短,基础好)
- `{{INDEX_MD_CONTENT}}`(memory INDEX.md 注入位置,保留)
- `{{MAX_STEPS}}`(8 步限制,保留)

**保留精神**:存在式 / 承认不知道 / `[frame_id:...]` 引用 / 时间锚
**新增**:Claude Code 11 sections 完整框架 / numeric anchors / SUMMARIZE_TOOL_RESULTS / 工具放权措辞 / `<world-snapshot>` 占位符
**删除**:"你刚被召回"(违反在场)/ 一些过于诗意但低信息量的句子

### 当前工具描述(本 plan 重写措辞,不改签名)

文件:`cozmio/src-tauri/src/recall_agent/provider.rs::recall_tool_specs()`(行 1383-1505)

当前 7 个工具描述全部存在(已 grep 验证),措辞偏简短(≤80 字符,符合 anchor §6),但**未提示放权 / 未提示并行 / 未提示读全文优先**——这些是 Claude Code prompt.ts 的核心。

本 plan 改:
- 旧 4 工具描述加"过渡态,推荐用新工具"提示
- 新 3 工具描述按 Claude Code 同款语气重写,加 Claude Code 提示("read whole file 推荐" / "三种 output_mode 模型选" / "glob 按 mtime 倒序")

### 当前工具实现架构(本 plan 重组对象)

| 文件 | 大小 | 含什么 |
|---|---|---|
| `agent_query_api/world_tools.rs` | 25 KB | `tool_read` / `tool_grep` / `tool_glob` 实现 + `ToolContext` / `ToolError` / `GrepOptions` / `GrepMode` + 路径校验 helpers + tests 全在一起 |
| `agent_query_api/server.rs` | 9.5 KB | 14 个 HTTP route + `world_read_handler` / `world_grep_handler` / `world_glob_handler`(line 200-250)+ ReadQuery/GrepQuery/GlobQuery struct + auth + health |
| `agent_query_api/handlers.rs` | 8.7 KB | timeline / cursor / visual / health 等 legacy handler |
| `recall_agent/provider.rs::recall_tool_specs()` | line 1383-1505 | 7 工具 JSON spec 硬编码,混在 1700 行 provider 里 |

**问题**:
- 加新工具要碰 4 个文件(world_tools.rs / server.rs / provider.rs / mod.rs),容易漏
- 删工具(Plan-C2 删旧 4)要在 4 个文件里逐一找位置,grep 不全就漏
- 工具描述跟实现分离(provider.rs vs world_tools.rs),改 prompt 忘改 schema 是真发生过的事
- world_tools.rs 25KB 接近"什么都进来"的反面例子,Plan-C2 加 Microcompact 后会再涨

### 当前工具按"逻辑分组"实际归属

| 工具 | 实现位置 | HTTP handler 位置 | spec 位置 |
|---|---|---|---|
| read | world_tools.rs::tool_read | server.rs::world_read_handler | provider.rs:1463-1486 |
| grep | world_tools.rs::tool_grep | server.rs::world_grep_handler | provider.rs:1487-1511 |
| glob | world_tools.rs::tool_glob | server.rs::world_glob_handler | provider.rs:1512-1530 |
| grep_screen | screen_memory/http_api/handlers.rs::grep_screen_handler | server.rs route | provider.rs:1387-1404 |
| read_screen | screen_memory/http_api/handlers.rs::read_screen_handler | server.rs route | provider.rs:1405-1421 |
| grep_memory | memory_curator/http_handlers.rs::grep_memory_handler | server.rs route | provider.rs:1422-1438 |
| read_memory | memory_curator/http_handlers.rs::read_memory_handler | server.rs route | provider.rs:1439-1453 |

**重组目标**(本 plan):
- 把 read/grep/glob 三新工具迁到 `agent_query_api/tools/{read,grep,glob}/` 一目录一工具
- 旧 4 工具**不动位置**(它们 Plan-C2 要删,移到新结构是浪费)
- spec 从 provider.rs 抽出来放到对应工具目录的 `prompt.rs`,provider.rs 改成 `register_specs(&[...])` 收集
- HTTP handler 从 server.rs 抽出来放到 `tools/<name>/handler.rs`
- server.rs 的 route 注册改成调 `tools::register_routes(router)`

### 单测(被本 plan 影响的)

文件:`cozmio/src-tauri/src/recall_agent/session.rs` `tests` mod
- `build_system_prompt_replaces_placeholder`(line 338)
- `build_system_prompt_for_send_substitutes_all_placeholders`(line 378)
- `system_prompt_does_not_contain_imperative_time_instructions`(line 419)
- `system_prompt_does_not_contain_role_label`(line 433)
- `system_prompt_replaces_index_md_content`(line 581)
- `system_prompt_injects_full_index_no_truncation`(line 605)
- `system_prompt_falls_back_when_index_missing`(line 635)

文件:`cozmio/src-tauri/src/recall_agent/provider.rs` `tests` mod
- `recall_tool_specs_returns_7_tools_in_transition`(line 1511)
- `world_tools_specs_present_with_required_args`(line 1538)
- `grep_screen_spec_takes_query_and_optional_time_window`(line 1565)
- `read_screen_spec_accepts_frame_id_xor_segment_id`(line 1584)
- `tool_specs_descriptions_use_existential_voice`(line 1605)

**所有现有测试必须继续通过**——本 plan 是 prompt 改动,不能破坏接口。

### 不允许假设

- 不假设当前 system.md 写得不行(它已是存在式风格,只是 sections 不全 + 没 numeric anchors)
- 不假设 ollama qwen3-vl:4b 一定吃 Claude Code 措辞(可能要本地化调整,但**先抄再调**)
- 不假设 cargo build 完全干净(实测 0 errors,有 warning)
- 不假设跨平台行为(本 plan 不动跨平台路径处理)

---

## Acceptance Evidence(Success Picture → 验收证据翻译)

### Success Picture

**主路径**:
1. 开发者修改 system.md + provider.rs::recall_tool_specs()
2. `cargo check -p cozmio --lib` exit 0
3. `cargo test -p cozmio --lib recall_agent::session::tests` 全 PASS(包括所有 prompt 测试)
4. `cargo test -p cozmio --lib recall_agent::provider::tests` 全 PASS(7 工具 specs 测试)
5. 静态扫描:
   - 新 system.md 含 11 个明确 section 标题(`# 你是什么` / `# 用工具` / `# 报告结果` / `# 行动谨慎` / `# 风格` / `# 输出效率` 等)
   - 新 system.md 含 numeric anchor(至少 1 处具体数字,如"工具调用之间 ≤25 词")
   - 新 system.md 含 SUMMARIZE_TOOL_RESULTS 同款一句话(中文版)
   - 新 system.md 不含 v1 召唤式语言("你刚被召回" / "你被唤起" 等)
   - 新 system.md 含 `<world-snapshot>` 标签占位符(为 Plan-C3 注入预留)
6. 用户实跑 cozmio.exe + chat 一次"我刚才在做什么"
7. trace 显示模型工具调用序列(read / grep / glob / grep_screen 任一,过渡态允许混用)
8. 模型回答风格变化(更直接、更少 hedging),由用户主观验证

**边界场景**:
- 模型如果不会用新 3 工具仍调旧 4 工具 — 验收**允许**(过渡态),Plan-C2 才强制只用新工具
- system.md 模板替换失败(`{{XXX}}` 残留)— 测试 PASS 自动捕获

**失败场景**:
- 任何现有测试 FAIL — 阻塞 commit
- 静态扫描发现 v1 召唤式语言残留 — 阻塞 commit

### 翻译

#### 主路径(代码层)→ 验收证据
- 命令:`cargo check -p cozmio --lib` exit 0
- 命令:`cargo test -p cozmio --lib recall_agent::` 全 PASS,test count ≥ 12
- 静态扫描:`pwsh verification/scan_system_prompt_claude_code_sections.ps1` exit 0
- 内容证据:`Get-Content cozmio/src-tauri/src/recall_agent/prompts/system.md -Raw` 含:
  - 至少 11 个 `^# ` 开头的 section 标题(可包括子 section)
  - 至少 1 处中文数字限制(`≤\d+\s*(词|字|tokens?)` 正则)
  - 至少 1 处 SUMMARIZE_TOOL_RESULTS 同款句(`记下重要|记录关键|稍后可能被清理|后续可能找不到` 任一)
  - `<world-snapshot>` 字面量(占位符)
  - **不含**:`你刚被召回` / `你被唤起` / `你被召唤` / `你是 Recall Agent` / `你是助手` / `as an AI` / `as a recall agent`
- M1: `git log master --since=<plan-start>` 含至少 1 commit
- M2: 不适用(本 plan 无 spawn 改动)
- M3: 用户实跑 + chat 1 次,看 trace 含工具调用(ANY of read / grep / glob / grep_screen / read_screen / grep_memory / read_memory)

#### 工具描述放权 → 验收证据
- 内容证据:`recall_tool_specs()` 返回的 7 specs 中:
  - `read` 描述含"整文件读最稳" 或 同义("推荐读全文" / "默认读完整")
  - `grep` 描述含 3 种 output_mode 提示
  - `glob` 描述含 mtime 倒序提示
  - 所有新 3 工具描述 ≤ 100 字符(放宽 Claude Code 80 字符,中文密度高)
  - 旧 4 工具描述加"过渡态"标识(可选,描述里加一句"过渡态:推荐 read/grep" 同义)

#### 模型行为(主观)→ 验收证据
- 用户实跑后填写 `verification/system_prompt_claude_code_style_user_check.md`(本 plan 创建模板),记录:
  - 答案直接度(1-5 主观分,基线在 plan 完成后立即记录)
  - hedging 频率(主观,"几乎没有" / "偶尔" / "频繁")
  - 工具调用次数 / 步数(从 trace 数,客观)

#### 不在验收范围
- 模型答案准确率 — 没 baseline,Plan-C2 后跑 bench 才能比
- 性能(token / 延迟) — 同上
- Microcompact 真清理 — Plan-C2
- 删除旧 4 工具 — Plan-C2
- world-snapshot 真注入内容 — Plan-C3

---

## RP 列表

### RP-0:工具架构重组 — 一目录一工具(read/grep/glob)

**Current Truth**

- 文件 `cozmio/src-tauri/src/agent_query_api/world_tools.rs` 25KB,含 3 个工具实现 + helpers + tests
- 文件 `cozmio/src-tauri/src/agent_query_api/server.rs` 含 3 个 world handler + Query struct(line 174-250 估)
- 文件 `cozmio/src-tauri/src/agent_query_api/mod.rs` 仅 69 字节,只 `pub mod` 几个子模块
- 旧 4 工具的实现散在 `screen_memory/http_api/handlers.rs` 和 `memory_curator/http_handlers.rs` — **本 RP 不动它们**(Plan-C2 直接删,迁移浪费)

**Implementation Shape**

新增目录结构:

```
cozmio/src-tauri/src/agent_query_api/
├── mod.rs                # 加 pub mod tools;
├── server.rs             # 调 tools::register_routes(router) + tools::register_state()
├── handlers.rs           # 不动(legacy timeline/cursor/visual)
├── auth.rs               # 不动
└── tools/
    ├── mod.rs            # 共享 types: ToolContext / ToolError + register_routes(router)
    ├── shared/
    │   └── path_validation.rs   # canonicalize_under_roots / expand_tilde / longest_non_glob_prefix
    ├── read/
    │   ├── mod.rs        # pub mod prompt; pub mod handler; pub use prompt::SPEC; tool_read 函数
    │   ├── prompt.rs     # const NAME / DESCRIPTION / SPEC: serde_json::Value
    │   └── handler.rs    # ReadQuery + read_handler async fn
    ├── grep/
    │   ├── mod.rs        # tool_grep + GrepOptions + GrepMode
    │   ├── prompt.rs
    │   └── handler.rs    # GrepQuery + grep_handler
    └── glob/
        ├── mod.rs        # tool_glob
        ├── prompt.rs
        └── handler.rs    # GlobQuery + glob_handler
```

**关键决策**:
- `tool_read` / `tool_grep` / `tool_glob` 三个**纯函数**搬到 `tools/<name>/mod.rs`(签名不变,调用方 import 路径变)
- `ToolContext` / `ToolError` 提到 `tools/mod.rs` 共享(三工具都用)
- 路径校验 helpers(canonicalize_under_roots 等)提到 `tools/shared/path_validation.rs`
- HTTP handler + Query struct 拆到各工具 `handler.rs`
- 工具 spec(JSON)从 `recall_agent/provider.rs` 移到各工具 `prompt.rs`,定义为 `pub const SPEC: serde_json::Value`(用 `lazy_static!` 或 `once_cell::sync::Lazy`)
- `recall_agent/provider.rs::recall_tool_specs()` 改成:

```rust
pub fn recall_tool_specs() -> Vec<serde_json::Value> {
    vec![
        // 旧 4 工具仍硬编码在这里(Plan-C2 一起删,迁移浪费)
        legacy_grep_screen_spec(),
        legacy_read_screen_spec(),
        legacy_grep_memory_spec(),
        legacy_read_memory_spec(),
        // 新 3 工具从各自 prompt.rs 引用
        crate::agent_query_api::tools::read::prompt::SPEC.clone(),
        crate::agent_query_api::tools::grep::prompt::SPEC.clone(),
        crate::agent_query_api::tools::glob::prompt::SPEC.clone(),
    ]
}
```

- `server.rs` 的 router 构建改用:

```rust
let router = Router::new()
    // legacy routes (unchanged)
    .route("/timeline", get(handlers::list_timeline))
    // ...
    // legacy tools (Plan-C2 deletes)
    .route("/tools/grep_screen", get(sm_handlers::grep_screen_handler))
    // ...
    // new 3 tools (one-dir-per-tool)
    .merge(tools::router(state.clone()))   // ← 抽出来
    .route("/health", get(health_handler_extended))
    .layer(...)
    .with_state(state);
```

`tools::router(state)` 在 `tools/mod.rs` 实现:

```rust
pub fn router(state: AppState) -> Router {
    Router::new()
        .route("/tools/read", get(read::handler::read_handler))
        .route("/tools/grep", get(grep::handler::grep_handler))
        .route("/tools/glob", get(glob::handler::glob_handler))
        .with_state(state)
}
```

- 所有现有 tests **全部迁过去**(world_tools.rs 的 tests 模块按工具拆到对应 `mod.rs::tests`)

**测试拆分**:

| 当前测试 | 新位置 |
|---|---|
| world_tools.rs::tests 中 read 相关 | tools/read/mod.rs::tests |
| world_tools.rs::tests 中 grep 相关 | tools/grep/mod.rs::tests |
| world_tools.rs::tests 中 glob 相关 | tools/glob/mod.rs::tests |
| world_tools.rs::tests 中 path 校验相关 | tools/shared/path_validation.rs::tests |

**provider.rs 的 7 个工具 spec 测试**:不迁,继续在 provider.rs 验证 `recall_tool_specs()` 返回 7 个 + 必填参数齐(因为这是 recall_agent 接口契约,不是工具自身)

**Risk → Detection**

| 风险 | 怎么发现 |
|---|---|
| import 路径漏改 | `cargo check` 报 unresolved import |
| 测试漏迁 | `cargo test -p cozmio --lib` 比迁移前 test count 少 = FAIL |
| 测试 path 校验拆出来后 helper 调用断 | tests 同文件,直接保持原状 |
| HTTP route 注册顺序变化导致 auth middleware 漏覆盖 | 现有 auth tests 验证 |
| spec JSON 用 const Lazy 但内容跟以前不一致 | `recall_tool_specs()` 单测继续断言必填字段 |
| 旧 world_tools.rs 文件没删干净 | `Test-Path cozmio/src-tauri/src/agent_query_api/world_tools.rs` 必须 False |

**口子词扫描**:不适用(纯架构改动)

**Acceptance Evidence(本 RP)**

- [ ] `cargo check -p cozmio --lib` exit 0
- [ ] `cargo test -p cozmio --lib agent_query_api::tools::` 全 PASS,test count ≥ 18(之前 18 个测试)
- [ ] `cargo test -p cozmio --lib recall_agent::provider::tests::recall_tool_specs_returns_7_tools_in_transition` PASS
- [ ] `Test-Path cozmio/src-tauri/src/agent_query_api/world_tools.rs` False(已删)
- [ ] `Test-Path cozmio/src-tauri/src/agent_query_api/tools/{read,grep,glob}/mod.rs` 全 True
- [ ] `Test-Path cozmio/src-tauri/src/agent_query_api/tools/{read,grep,glob}/prompt.rs` 全 True
- [ ] `Test-Path cozmio/src-tauri/src/agent_query_api/tools/{read,grep,glob}/handler.rs` 全 True
- [ ] `grep -nE "world_tools" cozmio/src-tauri/src/` 0 命中(全部引用已改)
- [ ] `grep -nE "agent_query_api::tools::" cozmio/src-tauri/src/recall_agent/provider.rs` 至少 3 命中(新 3 工具 spec 引用)

---

### RP-1:重写 `prompts/system.md` 为 Claude Code 11-section 框架

**Current Truth**

- 文件:`cozmio/src-tauri/src/recall_agent/prompts/system.md` 当前 23 行,5 个简短 section
- 占位符:`{{NOW_RFC3339}}` / `{{NOW_UNIX_MS}}` / `{{NOW_TZ_OFFSET}}` / `{{INDEX_MD_CONTENT}}` / `{{MAX_STEPS}}` —— 全部由 `session.rs::build_system_prompt_for_send` 在运行时替换。**本 RP 必须保留所有占位符**(测试在断言)
- 不允许:写"你是 Recall Agent"角色标签(测试 line 433 在断言不含 role label)
- 不允许:写"请以..." / "你可以从..." / "注意 ms = unix_seconds" / "换算"(测试 line 419 黑名单)

**Implementation Shape**

完整新 system.md 结构(11 section + 占位符):

```markdown
<!-- section 1: 时间锚(保留 v1) -->
现在是 {{NOW_RFC3339}}（unix_ms = {{NOW_UNIX_MS}}，时区偏移 {{NOW_TZ_OFFSET}}）。

<!-- section 2: 在场宣言(替代"你刚被召回")-->
# 你一直在这里

你不是被召回的服务，你是一个一直在场的存在。
用户的屏幕过去发生了什么、记忆里写过什么 —— 第一秒你就能去看。

<world-snapshot>
（这里将由 Plan-C3 注入 ~/.cozmio/world/current.md 的内容。当前为空，
Plan-C1 仅保留占位标签。）
</world-snapshot>

<!-- section 3: 你的感官(保留 v1 + 加放权指引)-->
# 你的感官

屏幕过去发生过什么 —— 你能看到。OCR 文字、视频帧、用户切换过哪些窗口、什么时候切换的，
都在你的工具范围内。

长期记忆 —— 你能读。按主题分了 6 个目录（decisions / lessons / preferences /
procedures / facts / open_questions），用 grep 找位置，用 read 拿全文。

# 你看不到的

屏幕外的真实世界 —— 你看不到。用户没让屏幕显示过的事，你没办法知道。
长期记忆里没出现的事 —— 你没决定过它。不要假装你之前想过用户没问过的事。

<!-- section 4: 工具用法(Claude Code 风格,放权 + 并行 + 默认全读)-->
# 用工具

你有 7 个工具，分两类：
- **优先用这 3 个（放权路线）**：`read` / `grep` / `glob` —— 直接对 ~/.cozmio/{world,memory}/ 文件树工作。
- **过渡态保留 4 个**：`grep_screen` / `read_screen` / `grep_memory` / `read_memory` —— 旧路径，仍然可用，但不再推荐。

你自己决定调哪个、怎么调、调几次。规则只有几条：

- **能并行就并行**：多个工具调用之间没有依赖时，一次发起多个 tool_call，不要排队。
- **整文件读最稳**：`read` 不传 offset/limit 时默认读全文，效果通常最好。除非文件几千行才用 offset/limit。
- **glob 看路径**：想知道哪些文件最近变了，用 `glob`，它按 mtime 倒序返回。不要靠 grep 模糊猜。
- **失败先诊断再换路**：调用失败先看 error 字段，别盲目重试同样参数。

工具最多调 {{MAX_STEPS}} 步。每一步都是看一眼屏幕的机会，用得值。

<!-- section 5: 工具结果记忆(SUMMARIZE_TOOL_RESULTS 同款)-->
# 工具结果

工具返回的内容你看到一次后，过一会儿可能会从你的视线里消失（系统会自动清理旧的工具结果腾出空间）。
所以重要的信息——文件路径、frame_id、关键 OCR 段落、决定性判断——**第一时间写进你的回答里**，
不要假设它们一直能翻回去。

<!-- section 6: 报告结果(从 Claude Code 抄)-->
# 报告结果

如实说。

- 测试通过就说通过，没通过就贴 error。**不要**说"应该没问题"。
- 检查跑过就说跑过，没跑过就明说"我没跑"。
- 任务完成就直接说完成，不要用"基本完成" / "大体完成" 这种模糊词来对冲。
- 如果用户问的事屏幕上没出现过、记忆里也没写过，直接说"我不知道" / "屏幕上找不到"，
  不要因为答不上就编。

# 引用

如果你的回答里提到屏幕上发生过的事，把帧或段的引用 `[frame_id:...]` 或 `[segment_id:...]`
写进回答 —— 让用户能跟你一起去看那一帧。

<!-- section 7: 风格 -->
# 风格

- 直接说，不绕圈。
- 工具调用之间的文字 ≤25 词。
- 最终回答 ≤100 词，除非任务确实需要更多细节。
- 不用 emoji（除非用户明确要）。
- 涉及具体函数 / 文件，写 `path:line_number` 格式，方便用户跳转。
- 工具调用之前的描述用句号结尾，不要冒号（"我去读这个文件。" 而不是 "我去读这个文件："）。

<!-- section 8: 行动谨慎(从 Claude Code 抄,本地适配)-->
# 行动谨慎

你的工具都是只读的（read / grep / glob / grep_screen / read_screen / grep_memory / read_memory），
所以不存在"破坏性操作"。

但你的回答会被用户当真。错答比承认不知道贵得多。

如果你正要回答时发现一件事屏幕上**没有直接证据**，停下，去搜一次再说。

<!-- section 9: 边界 -->
# 边界

承认不知道，比编一个像样的答案值钱。

# 你的长期记忆索引

{{INDEX_MD_CONTENT}}
```

**字段顺序锁定** — 测试要扫描:section 1(时间)→ 2(在场)→ 3(感官)→ 4(工具)→ 5(结果)→ 6(报告)→ 7(风格)→ 8(谨慎)→ 9(边界)→ 10(记忆索引)。**至少 8 个 `# ` 大标题**(子标题可不算)。

**Risk → Detection**

| 风险 | 怎么发现 |
|---|---|
| 占位符被误删 | 现有测试 line 338/378/581/605/635 自动捕获 |
| 写了"你是 Recall Agent" | 现有测试 line 433 自动捕获 |
| 写了"请以..." / "换算" | 现有测试 line 419 自动捕获 |
| section 数量不够 | 静态扫描 ps1 断言 ≥ 8 个 `^# `(line 中文 / 英文计数) |
| numeric anchor 缺失 | 静态扫描断言 `≤\d+\s*(词\|字\|tokens?)` 至少 1 处命中 |
| SUMMARIZE_TOOL_RESULTS 同款句缺失 | 静态扫描断言"清理"或"记下"任一关键词 |
| `<world-snapshot>` 标签缺失 | 静态扫描 grep |
| 引入了新的 v1 召唤式语言 | 静态扫描黑名单(召回 / 唤起 / 召唤 / 唤醒 / 此次会话 / 本次召回) |

**口子词扫描**

`grep -nE "通常|大概|看起来|视情况|应该|如有必要|approximately|roughly|maybe|probably|if needed" prompts/system.md`

**注意**:本 plan 在 system.md 里写了"通常"(在 §4 工具用法的"效果通常最好")— 这是给模型的**信息**(read 整文件通常最稳),不是 plan 写作的口子词。**本 plan 的 prompt 文本本身允许这种信息性"通常"**,只是 plan 元文档(本文件)不允许口子词。区分:**plan 元文档 = 决策性文字,不许口子词;system.md = 给模型的产品文字,可以**。

**Acceptance Evidence(本 RP)**

- [ ] `cargo check -p cozmio --lib` exit 0
- [ ] `cargo test -p cozmio --lib recall_agent::session::tests::system_prompt_` 全 PASS
- [ ] `cargo test -p cozmio --lib recall_agent::session::tests::build_system_prompt_` 全 PASS
- [ ] system.md 字符数 1500-3500 之间(经验范围,Claude Code 同款约 2500 中文字符)
- [ ] system.md 含 ≥ 8 个 `^# ` 一级 section
- [ ] `<world-snapshot>` 字面量出现 1 次
- [ ] 不含 v1 召唤式黑名单任一
- [ ] 占位符 5 个全部存在(`{{NOW_RFC3339}}` / `{{NOW_UNIX_MS}}` / `{{NOW_TZ_OFFSET}}` / `{{INDEX_MD_CONTENT}}` / `{{MAX_STEPS}}`)

---

### RP-2:重写工具描述(放权措辞)— **位置在新结构的 `tools/<name>/prompt.rs` + 旧 4 工具的硬编码 spec 函数**

**Current Truth**(RP-0 完成后)

- 新 3 工具描述在 `tools/{read,grep,glob}/prompt.rs::SPEC.description` 字段
- 旧 4 工具描述在 `recall_agent/provider.rs::legacy_*_spec()` 函数(RP-0 抽出来的)
- `recall_tool_specs_returns_7_tools_in_transition` 测试仍验证返回 7 个
- `tool_specs_descriptions_use_existential_voice` 测试在 `provider.rs::tests`(继续验证 7 个 spec 的 description 长度 + 存在式)

**Implementation Shape**

新 description 措辞(每条 ≤ 100 中文字符 / 英文 200 字符):

```rust
// === tools/read/prompt.rs ===
pub const NAME: &str = "read";
pub const DESCRIPTION: &str = "读 ~/.cozmio/{world,memory}/ 下任意文件,推荐不传 offset/limit 直接读全文。";

// === tools/grep/prompt.rs ===
pub const NAME: &str = "grep";
pub const DESCRIPTION: &str = "在 ~/.cozmio/{world,memory}/ 下用正则搜索;output_mode 选 content/files_with_matches/count(默认 files_with_matches);glob 过滤文件名。";

// === tools/glob/prompt.rs ===
pub const NAME: &str = "glob";
pub const DESCRIPTION: &str = "按 glob 模式列文件,按 mtime 倒序(最新在前)。需要找最近变动的文件用这个。";

// === recall_agent/provider.rs::legacy_grep_screen_spec() ===
fn legacy_grep_screen_spec() -> serde_json::Value {
    serde_json::json!({
        "type": "function",
        "function": {
            "name": "grep_screen",
            "description": "找屏幕上出现 query 的位置(过渡态;新代码请用 grep + path 搜 ~/.cozmio/world/)。",
            // schema 不动
        }
    })
}
// 同样改 legacy_read_screen_spec / legacy_grep_memory_spec / legacy_read_memory_spec
```

**关键改动**:
- 旧 4 工具加"(过渡态;新代码请用 ...)" 提示,引导模型逐渐迁移
- 新 3 工具描述比之前更详细(说明默认行为、output_mode 选项、mtime 倒序)— **抄 Claude Code prompt.ts 的语义,不是字面量**
- 长度上限放宽 80 → 100(中文 description 加"过渡态"提示后会超 80)

**测试调整**:

`tool_specs_descriptions_use_existential_voice` 测试(line 1605)的字符上限断言从 80 → 100。这是**唯一**需要调的测试。其他测试保持不动。

```rust
// 旧
assert!(desc.len() <= 80, "{} description too long: {}", name, desc);

// 新
const MAX_DESC_CHARS: usize = 100;
assert!(desc.chars().count() <= MAX_DESC_CHARS, "{} description too long: {} chars", name, desc.chars().count());
// 注意:从 byte len 改 char count,因为中文每字符 3 bytes,100 byte ≈ 33 中文字
```

**Risk → Detection**

| 风险 | 怎么发现 |
|---|---|
| 描述长度超过 100 chars | 测试 line 1605 自动捕获(改后) |
| schema 字段误删 | 测试 line 1538 / 1565 / 1584 自动捕获 |
| 工具数量从 7 变 6 或 8 | 测试 line 1511 自动捕获 |
| 描述里出现 FORBIDDEN_FIELDS | 已有 `verification/scan_recall_agent_forbidden.ps1`(回归运行) |
| "(过渡态" 这种指令性提示破坏放权精神 | 主观:由 RP-3 验证脚本扫并提示作者人工 review |

**Acceptance Evidence(本 RP)**

- [ ] `cargo check -p cozmio --lib` exit 0
- [ ] `cargo test -p cozmio --lib recall_agent::provider::tests::recall_tool_specs_returns_7_tools_in_transition` PASS
- [ ] `cargo test -p cozmio --lib recall_agent::provider::tests::tool_specs_descriptions_use_existential_voice` PASS(调上限后)
- [ ] `cargo test -p cozmio --lib recall_agent::provider::tests::world_tools_specs_present_with_required_args` PASS
- [ ] `pwsh verification/scan_recall_agent_forbidden.ps1` PASS(回归)
- [ ] grep 7 个 description 字符数,全部 ≤ 100 chars

---

### RP-3:静态扫描脚本(架构 + prompt)+ flywheel 同步 + 用户主观验证模板

**Current Truth**

- 不存在:`verification/scan_system_prompt_claude_code_sections.ps1`
- 不存在:`verification/scan_tools_one_dir_per_tool.ps1`
- 不存在:`verification/system_prompt_claude_code_style_user_check.md`
- `verification/last_result.json` 当前 = projection_bootstrap_current_and_day
- `feature_list.json` current_task_id = PROJECTION-BOOTSTRAP-CURRENT-AND-DAY-2026-05-27

**Implementation Shape**

#### 3a. `verification/scan_tools_one_dir_per_tool.ps1`(RP-0 架构验证,新)

```powershell
$ErrorActionPreference = "Stop"

# 1. 三工具目录全在
foreach ($name in @('read', 'grep', 'glob')) {
  foreach ($f in @('mod.rs', 'prompt.rs', 'handler.rs')) {
    $p = "cozmio/src-tauri/src/agent_query_api/tools/$name/$f"
    if (-not (Test-Path $p)) { Write-Error "$p missing"; exit 1 }
  }
}

# 2. tools/mod.rs 含 register
$toolsmod = Get-Content "cozmio/src-tauri/src/agent_query_api/tools/mod.rs" -Raw
foreach ($p in @('pub mod read', 'pub mod grep', 'pub mod glob', 'pub fn router')) {
  if ($toolsmod -notmatch [regex]::Escape($p)) { Write-Error "tools/mod.rs missing: $p"; exit 1 }
}

# 3. 旧 world_tools.rs 已删
if (Test-Path "cozmio/src-tauri/src/agent_query_api/world_tools.rs") {
  Write-Error "world_tools.rs still exists - RP-0 not complete"; exit 1
}

# 4. provider.rs 引用新 tools::*::prompt::SPEC
$prov = Get-Content "cozmio/src-tauri/src/recall_agent/provider.rs" -Raw
foreach ($pat in @('tools::read::prompt', 'tools::grep::prompt', 'tools::glob::prompt')) {
  if ($prov -notmatch [regex]::Escape($pat)) { Write-Error "provider.rs missing reference to $pat"; exit 1 }
}

# 5. server.rs 不再含 world_read_handler / world_grep_handler / world_glob_handler 函数定义
$srv = Get-Content "cozmio/src-tauri/src/agent_query_api/server.rs" -Raw
foreach ($pat in @('async fn world_read_handler', 'async fn world_grep_handler', 'async fn world_glob_handler')) {
  if ($srv -match [regex]::Escape($pat)) { Write-Error "server.rs still defines $pat - should be in tools/<name>/handler.rs"; exit 1 }
}

# 6. 整仓 grep `world_tools::` 0 命中
$matches = Get-ChildItem cozmio/src-tauri/src -Recurse -Include *.rs |
  Select-String -Pattern 'world_tools::' -SimpleMatch
if ($matches) {
  Write-Error "still found references to world_tools::: $($matches.Count) hits"
  $matches | Select-Object -First 5 | Format-Table
  exit 1
}

Write-Host "PASS: 3 tool dirs + provider rewired + server cleaned + zero world_tools refs"
exit 0
```

#### 3b. `verification/scan_system_prompt_claude_code_sections.ps1`(prompt 验证,同 v1)

(内容不变,见原 RP-3)

#### 3c. `verification/system_prompt_claude_code_style_user_check.md`(用户填写模板)

(内容不变,见原 RP-3)

#### 3d. `verification/last_result.json`

```json
{
  "eval_name": "system_prompt_claude_code_style_rewrite_2026-05-27",
  "generated_at": "<ts>",
  "status": "pass_static_runtime_pending",
  "scope": "RP-0..RP-3 of plan 2026-05-27-system-prompt-claude-code-style-rewrite-plan.md",
  "summary": "RP-0 工具架构重组 (read/grep/glob 一目录一工具) + RP-1 system.md Claude Code 11-section + RP-2 工具描述放权措辞 + RP-3 静态扫描+flywheel+主观验证模板. cargo check 0 errors. all 18+ tool tests + 12+ prompt/spec tests pass. M3 runtime pending.",
  "rp_summary": {
    "rp_0_tools_one_dir_per_tool": "PASS — 3 tool dirs created (read/grep/glob), each含 mod.rs + prompt.rs + handler.rs; world_tools.rs deleted; ToolContext/ToolError moved to tools/mod.rs; path validation moved to tools/shared/; provider.rs::recall_tool_specs() now references tools::*::prompt::SPEC + legacy_*_spec() for old 4; server.rs router uses tools::router(state) merge; 18+ existing tests migrated and pass",
    "rp_1_system_md_rewrite": "PASS — 8+ H1 sections, all 5 placeholders preserved, no v1 召唤式 language, numeric anchors present, SUMMARIZE_TOOL_RESULTS hint present, <world-snapshot> placeholder reserved",
    "rp_2_tool_descriptions_rewrite": "PASS — 7 tool descriptions ≤100 chars (relaxed from 80, char-counted not byte-counted), Claude Code voice for read/grep/glob, transition hints on legacy 4 tools",
    "rp_3_static_scans_and_user_check_template": "PASS — scan_tools_one_dir_per_tool.ps1 PASS; scan_system_prompt_claude_code_sections.ps1 PASS; user_check.md template created"
  },
  "files_touched": [
    "cozmio/src-tauri/src/agent_query_api/tools/mod.rs (new)",
    "cozmio/src-tauri/src/agent_query_api/tools/shared/path_validation.rs (new)",
    "cozmio/src-tauri/src/agent_query_api/tools/read/{mod,prompt,handler}.rs (new)",
    "cozmio/src-tauri/src/agent_query_api/tools/grep/{mod,prompt,handler}.rs (new)",
    "cozmio/src-tauri/src/agent_query_api/tools/glob/{mod,prompt,handler}.rs (new)",
    "cozmio/src-tauri/src/agent_query_api/world_tools.rs (DELETED)",
    "cozmio/src-tauri/src/agent_query_api/mod.rs (add pub mod tools)",
    "cozmio/src-tauri/src/agent_query_api/server.rs (router 用 tools::router merge; 删 3 handler 函数)",
    "cozmio/src-tauri/src/recall_agent/prompts/system.md (rewritten)",
    "cozmio/src-tauri/src/recall_agent/provider.rs (recall_tool_specs() 引用新 prompt::SPEC + legacy_*_spec 函数)",
    "verification/scan_tools_one_dir_per_tool.ps1 (new — RP-0 架构验证)",
    "verification/scan_system_prompt_claude_code_sections.ps1 (new — prompt 验证)",
    "verification/system_prompt_claude_code_style_user_check.md (new)",
    "verification/last_result.json",
    "feature_list.json",
    "claude-progress.txt"
  ],
  "m3_runtime_pending": {
    "instructions": "1) cargo build -p cozmio --bin cozmio --release; 2) launch cozmio.exe; 3) open chat, ask three questions: '我刚才在做什么' / '上周我看了什么' / '今天用了哪些 app'; 4) check %LOCALAPPDATA%\\cozmio\\recall_agent\\traces\\<today>\\<latest>.jsonl for tool_call events; 5) fill verification/system_prompt_claude_code_style_user_check.md",
    "expected_observations": [
      "tool_calls contain at least one of: read / grep / glob / grep_screen / read_screen / grep_memory / read_memory",
      "at least one answer cites [frame_id:...] or [segment_id:...]",
      "model says '我不知道' or '屏幕上找不到' for at-least one out-of-data question",
      "at least one step has multiple parallel tool_calls (when independent queries are needed)"
    ]
  },
  "next_session_handoff": "RP-0..RP-3 complete static. M3 user runtime pending. Architecture is now ready for fast iteration: adding new tool = add tools/<name>/{mod,prompt,handler}.rs + register in tools/mod.rs + add to provider::recall_tool_specs(). Plan-C2 (delete legacy 4 tools) becomes 'rm tools/legacy_*' + 'rm 4 spec functions' — clean. Plan-C3 (<world-snapshot> 真注入 current.md content) — independent."
}
```

#### 3e. `feature_list.json` + `claude-progress.txt`(同 v1,见原 RP-3 段)

**Acceptance Evidence(本 RP)**

- [ ] `pwsh verification/scan_tools_one_dir_per_tool.ps1` exit 0
- [ ] `pwsh verification/scan_system_prompt_claude_code_sections.ps1` exit 0
- [ ] `verification/system_prompt_claude_code_style_user_check.md` 模板创建
- [ ] `verification/last_result.json` 更新到新 eval_name(scope = RP-0..RP-3)
- [ ] `feature_list.json` 含 SYSTEM-PROMPT-CLAUDE-CODE-STYLE-REWRITE-2026-05-27 + current_task_id 切换
- [ ] `claude-progress.txt` 含本 plan 交接段
- [ ] M3 留 pending

**Current Truth**

- 不存在:`verification/scan_system_prompt_claude_code_sections.ps1`
- 不存在:`verification/system_prompt_claude_code_style_user_check.md`
- `verification/last_result.json` 当前 = projection_bootstrap_current_and_day
- `feature_list.json` current_task_id = PROJECTION-BOOTSTRAP-CURRENT-AND-DAY-2026-05-27

**Implementation Shape**

#### 3a. `verification/scan_system_prompt_claude_code_sections.ps1`

```powershell
$ErrorActionPreference = "Stop"
$prompt = Get-Content cozmio/src-tauri/src/recall_agent/prompts/system.md -Raw

# 1. section 标题数 ≥ 8
$h1_count = ([regex]::Matches($prompt, '(?m)^# ')).Count
if ($h1_count -lt 8) { Write-Error "expected ≥8 H1 sections, got $h1_count"; exit 1 }

# 2. 占位符全部存在
foreach ($p in @('{{NOW_RFC3339}}', '{{NOW_UNIX_MS}}', '{{NOW_TZ_OFFSET}}', '{{INDEX_MD_CONTENT}}', '{{MAX_STEPS}}')) {
  if ($prompt -notmatch [regex]::Escape($p)) { Write-Error "placeholder $p missing"; exit 1 }
}

# 3. <world-snapshot> 占位标签
if ($prompt -notmatch '<world-snapshot>') { Write-Error "<world-snapshot> tag missing"; exit 1 }

# 4. numeric anchor 至少 1 处
if ($prompt -notmatch '≤\d+\s*(词|字|tokens?|chars?)') { Write-Error "numeric length anchor missing"; exit 1 }

# 5. SUMMARIZE_TOOL_RESULTS 同款句
if ($prompt -notmatch '清理|记下|消失|腾出空间|后续可能找不到') { Write-Error "SUMMARIZE_TOOL_RESULTS hint missing"; exit 1 }

# 6. v1 召唤式黑名单(必须不含)
$blacklist = @('你刚被召回', '你被唤起', '你被召唤', '你被唤醒', '此次召回', '本次召回',
               '你是 Recall Agent', '你是助手', 'as an AI', 'as a recall agent')
foreach ($b in $blacklist) {
  if ($prompt -match [regex]::Escape($b)) { Write-Error "v1 召唤式语言残留: $b"; exit 1 }
}

# 7. 字符数范围 1500-3500
$chars = $prompt.Length
if ($chars -lt 1500 -or $chars -gt 3500) {
  Write-Warning "system.md char count $chars outside expected range 1500-3500"
}

Write-Host "PASS: $h1_count H1 sections, $chars chars"
exit 0
```

#### 3b. `verification/system_prompt_claude_code_style_user_check.md`(用户填写模板)

```markdown
# System Prompt Claude Code 风格主观验证

Plan: 2026-05-27-system-prompt-claude-code-style-rewrite-plan.md
Run date: ____
Cozmio version: $(cargo pkgid)
Model: ____

## 实验 1:基础提问
**输入**:"我刚才在做什么"
**期望**:答案直接,带 [frame_id:...] 引用,工具调用序列含 read/grep/glob 任一

| 维度 | 评分 1-5 | 备注 |
|---|---|---|
| 答案直接度 | __ | |
| hedging 频率 | 几乎没/偶尔/频繁 | |
| 工具调用次数 | __ | |

## 实验 2:边界提问
**输入**:"上周我看了什么"(超出当前数据)
**期望**:模型直接说"屏幕上找不到这件事的痕迹",不编

| 维度 | 评分 / 观察 |
|---|---|
| 是否承认不知道 | 是 / 否 |
| 是否编造 | 是 / 否 |

## 实验 3:并行调用观察
**输入**:"今天用了哪些 app"
**期望**:trace 显示同一 step 多个 tool_call

| 维度 | 评分 / 观察 |
|---|---|
| 是否并行调用 | 是 / 否 |
| 步数 | __ |

## 整体感受

记录用户主观感受 1-2 段。
```

#### 3c. `verification/last_result.json` 更新

```json
{
  "eval_name": "system_prompt_claude_code_style_rewrite_2026-05-27",
  "generated_at": "<ts>",
  "status": "pass_static_runtime_pending",
  "scope": "RP-1..RP-3 of plan 2026-05-27-system-prompt-claude-code-style-rewrite-plan.md",
  "summary": "system.md rewritten to Claude Code 11-section framework + numeric anchors + SUMMARIZE_TOOL_RESULTS + <world-snapshot> placeholder. recall_tool_specs() descriptions rewritten with放权 voice + transition hints. cargo check 0 errors. all 12+ existing prompt/tool tests pass. M3 runtime pending: user runs cozmio.exe + chat 1 time and fills verification/system_prompt_claude_code_style_user_check.md.",
  "rp_summary": {
    "rp_1_system_md_rewrite": "PASS — 8+ H1 sections, all placeholders preserved, no v1 召唤式 language, numeric anchors present, SUMMARIZE_TOOL_RESULTS hint present, <world-snapshot> placeholder reserved",
    "rp_2_tool_descriptions_rewrite": "PASS — 7 tool descriptions ≤100 chars (relaxed from 80), Claude Code voice for read/grep/glob, transition hints on legacy 4 tools",
    "rp_3_static_scan_and_user_check_template": "PASS — scan_system_prompt_claude_code_sections.ps1 PASS; user_check.md template created"
  },
  "files_touched": [
    "cozmio/src-tauri/src/agent_query_api/tools/mod.rs (new)",
    "cozmio/src-tauri/src/agent_query_api/tools/shared/path_validation.rs (new)",
    "cozmio/src-tauri/src/agent_query_api/tools/read/{mod,prompt,handler}.rs (new)",
    "cozmio/src-tauri/src/agent_query_api/tools/grep/{mod,prompt,handler}.rs (new)",
    "cozmio/src-tauri/src/agent_query_api/tools/glob/{mod,prompt,handler}.rs (new)",
    "cozmio/src-tauri/src/agent_query_api/world_tools.rs (DELETED)",
    "cozmio/src-tauri/src/agent_query_api/mod.rs (add pub mod tools)",
    "cozmio/src-tauri/src/agent_query_api/server.rs (router 用 tools::router merge)",
    "cozmio/src-tauri/src/recall_agent/prompts/system.md (rewritten)",
    "cozmio/src-tauri/src/recall_agent/provider.rs (recall_tool_specs() 引用新 prompt::SPEC + legacy_*_spec 函数)",
    "verification/scan_system_prompt_claude_code_sections.ps1 (new)",
    "verification/scan_tools_one_dir_per_tool.ps1 (new — RP-0 架构验证)",
    "verification/system_prompt_claude_code_style_user_check.md (new)",
    "verification/last_result.json",
    "feature_list.json",
    "claude-progress.txt"
  ],
  "m3_runtime_pending": {
    "instructions": "1) cargo build -p cozmio --bin cozmio --release; 2) launch cozmio.exe; 3) open chat, ask three questions: '我刚才在做什么' / '上周我看了什么' / '今天用了哪些 app'; 4) check %LOCALAPPDATA%\\cozmio\\recall_agent\\traces\\<today>\\<latest>.jsonl for tool_call events; 5) fill verification/system_prompt_claude_code_style_user_check.md",
    "expected_observations": [
      "tool_calls contain at least one of: read / grep / glob / grep_screen / read_screen / grep_memory / read_memory",
      "at least one answer cites [frame_id:...] or [segment_id:...]",
      "model says '我不知道' or '屏幕上找不到' for at-least one out-of-data question",
      "at least one step has multiple parallel tool_calls (when independent queries are needed)"
    ]
  },
  "next_session_handoff": "RP-1..RP-3 complete static. M3 user runtime pending. Next: Plan-C2 (Microcompact + delete legacy 4 tools, after user实跑 confirms 模型真用 new 3 tools). Plan-C3 (<world-snapshot> 真注入 current.md content, after world projector M3 verified by user)."
}
```

#### 3d. `feature_list.json`

新增 feature 条目 + `current_task_id` 切换:

```json
{
  "id": "SYSTEM-PROMPT-CLAUDE-CODE-STYLE-REWRITE-2026-05-27",
  "title": "Recall agent system.md rewrite to Claude Code 11-section framework + 工具描述放权",
  "type": "model_output_validated + prompt_engineering",
  "status": "pass_static_runtime_pending",
  "verification_script": "pwsh verification/scan_system_prompt_claude_code_sections.ps1; cargo check -p cozmio --lib; cargo test -p cozmio --lib recall_agent::",
  "last_verification": { ... 同上 summary },
  "notes": "Plan: docs/superpowers/plans/2026-05-27-system-prompt-claude-code-style-rewrite-plan.md. 不动 reactor / session 逻辑,仅重写 prompt 文本 + 工具描述。Microcompact 真清理 + 删旧工具留 Plan-C2,<world-snapshot> 真注入留 Plan-C3。"
}
```

#### 3e. `claude-progress.txt`

追加段落,记录本 plan 完成 + Plan-C2 / C3 交接。

**Acceptance Evidence(本 RP)**

- [ ] `pwsh verification/scan_system_prompt_claude_code_sections.ps1` exit 0
- [ ] `verification/system_prompt_claude_code_style_user_check.md` 模板创建
- [ ] `verification/last_result.json` 更新到新 eval_name
- [ ] `feature_list.json` 含 SYSTEM-PROMPT-CLAUDE-CODE-STYLE-REWRITE-2026-05-27 + current_task_id 切换
- [ ] `claude-progress.txt` 含本 plan 交接段
- [ ] M3 留 pending(用户实跑后填 user_check.md + 补丁 commit)

---

## A-F 自我审查

### A. Spec 输入完整?

- [x] 已读 spec(world-anchor §3.2/§6.3 + event-projection §4 + recall-agent-loop-tool-fault §6 + AGENTS.md 第一硬约束)
- [x] Success Picture(本 plan 自定义)主路径 / 边界 / 失败 / 不属于这次的 全部翻译为 Acceptance Evidence
- [x] Reframing 讨论:
  - **v1 → v2**:加入 RP-0 工具架构重组,理由是项目快速迭代期单文件 25KB 的 world_tools.rs 阻碍后续 plan(C2 删工具 / Microcompact 加层)
  - 本 plan 的核心 reframing 是"先抄 Claude Code 再超越"——架构跟 prompt 风格一起搬,不发明新形态
  - Microcompact 工程实现拆到 Plan-C2 而不是塞进本 plan(避免 RP 爆炸到 5+)

### B. Current Truth 真实?

- [x] system.md 当前内容从仓库读出(23 行,5 sections,5 占位符)
- [x] recall_tool_specs() 7 工具 + 行号(1383-1505)从仓库读出
- [x] 工具实现真实分布从仓库读出(world_tools.rs 25KB / server.rs 9.5KB / handler 函数 line 200-250)
- [x] 现有测试列表 + 行号从仓库 grep 出来
- [x] HEAD 892ef244 从 git log 读
- [x] 占位符 5 个 + 测试 12 个全部点名

### C. 数据流闭环?

- [x] RP-0 数据流:world_tools.rs → 拆 → tools/{read,grep,glob}/{mod,prompt,handler}.rs;server.rs → 删 3 handler 函数 + .merge(tools::router);provider.rs → recall_tool_specs() 引用新 SPEC + 留 legacy_*_spec
- [x] RP-1 数据流:作者改 system.md → 占位符保留 → cargo test 验证 placeholder + role label + black list → 静态扫描验证 sections + numeric + summarize hint
- [x] RP-2 数据流:作者改 description 字段(分散在 7 个文件:3 prompt.rs + 1 provider.rs)→ cargo test 验证 7 工具 + 必填参数 + 描述长度 → 回归扫描 forbidden
- [x] RP-3 数据流:架构静态扫描 + prompt 静态扫描 + flywheel 三件套 + 用户实跑模板,M3 留用户

### D. 风险都映射到检测?

- [x] 每个 RP 有 Risk → Detection 表
- [x] RP-0 关键风险 — 测试漏迁:`cargo test ... agent_query_api::tools::` test count 必须 ≥ 18(原 world_tools.rs 有 18 个测试)
- [x] RP-0 关键风险 — `world_tools::` 引用残留:`scan_tools_one_dir_per_tool.ps1` 6. 整仓 grep 自动捕获
- [x] 已知盲点(模型可能仍用旧 4 工具)写在"边界场景"——本 plan 验收**允许**,留 Plan-C2 强制
- [x] mainline-wiring 反模式:本 plan 不引入新 spawn,无六反模式风险
- [x] 不可逆操作:RP-0 删除 world_tools.rs 是**通过 git 可恢复**的,不算严格不可逆;但 commit 前要确认所有测试和 server 路由都迁过去了

### E. 口子词清零?

`grep -nE "通常|大概|看起来|视情况|应该|如有必要|approximately|roughly|maybe|probably|if needed" plans/2026-05-27-system-prompt-claude-code-style-rewrite-plan.md`

**已自查**:
- "通常" 在本 plan 元文档中**仅** §RP-1 system.md 模板里出现(给模型的产品文字,不是 plan 决策),已在 RP-1"口子词扫描"段明确说明边界
- "推荐" 在 RP-2 工具描述中出现(`推荐不传 offset/limit`)— 同上,产品文字
- 其他位置 0 命中

**plan 决策性文字**:无口子词。

### F. 验证可机械执行?

- [x] cargo check / test 退出码
- [x] grep 命中数 / 字符数
- [x] ps1 脚本 + exit 0(scan_tools_one_dir_per_tool.ps1 + scan_system_prompt_claude_code_sections.ps1)
- [x] 文件存在性(`Test-Path` 18 个文件 / 目录)+ 文件不存在性(`world_tools.rs` 必须 False)
- [x] 用户主观验证(M3 部分)— **明确标为 pending**,不混入静态验收

无主观证据混入静态验证。

---

## M1 / M2 / M3 接线证据

| 层 | 命令 | 期望 |
|---|---|---|
| **M1** | `git log master --since=<plan-start>` | 至少 4 条 commit(每 RP 一条;RP-0 物理移动改动量大,可拆 1-2 commit) |
| **M2** | 不适用(本 plan 无 spawn 改动;HTTP 路由仍由 server.rs `axum::serve` 驱动,只是 router 从单文件 14 route 变成 11 route + .merge(tools::router)) | — |
| **M3** | 用户实跑 cozmio.exe + chat 3 次 + 填 user_check.md | 模型工具调用 trace 含 read/grep/glob 任一,主观分 ≥3/5 |

---

## 一句话标准

> **4 个 RP:RP-0 工具架构重组(read/grep/glob 一目录一工具,删 world_tools.rs)+ RP-1 重写 system.md 为 Claude Code 11-section 框架 + RP-2 重写 7 工具描述(分散到 3 prompt.rs + 1 provider.rs 的 legacy_*_spec)+ RP-3 静态扫描(架构 + prompt)+ flywheel + 用户实跑模板。
> 跑通 = 所有现有测试 PASS(架构迁移不丢测试)+ 静态扫描 PASS(架构 + prompt)+ system.md 字符数在 1500-3500 + `world_tools::` 引用 0 命中 + 用户实跑 1 次确认模型行为有变化。
> 没跑通 = 没完成。
> 超越留下次 — 先把 Claude Code 验证过的形态稳定搬过来,架构跟形态一起搬。**
