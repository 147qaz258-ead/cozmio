# Retire Legacy 4 Tools — Mini Plan

Date: 2026-05-28
Type: Implementation Plan(decision-complete)
Owner: 主 agent
Plan ID: RETIRE-LEGACY-4-TOOLS-2026-05-28

## 上游依据

- `docs/superpowers/plans/2026-05-27-system-prompt-claude-code-style-rewrite-plan.md` RP-2 — 新增 read/grep/glob 三工具,旧 4 工具(grep_screen / read_screen / grep_memory / read_memory)标记"过渡态",留 Plan-C2 删除。
- `cozmio/src-tauri/src/recall_agent/provider.rs:1383` `recall_tool_specs()` 当前返回 7 个工具(4 旧 + 3 新)。
- `cozmio/src-tauri/src/recall_agent/tool_client.rs:10` `ALLOWED_TOOLS` 当前 7 个。
- `docs/superpowers/specs/2026-05-26-recall-agent-loop-tool-fault-anchor.md` — 工具 ≤ 7 是项目铁律。当前 7 个 = 上限,模型选择压力翻倍。
- Phase 1 §3 模型不说话 — 可能跟工具数量翻倍有关(模型在 7 个工具里选择 vs 3 个)。

## 目标

删除 4 个旧工具(grep_screen / read_screen / grep_memory / read_memory),只保留 read / grep / glob 三工具。工具数量从 7 降到 3,模型选择压力减半,可能间接改善 §3 模型不说话问题。

## 验收口径

- `recall_tool_specs()` 返回 3 个工具
- `ALLOWED_TOOLS` 只含 3 个工具名
- `cargo build -p cozmio --bin cozmio` 0 errors
- `cargo test -p cozmio --lib recall_agent` 编译通过(runtime 受预存 Windows bug 阻塞,不影响验收)
- 旧 4 工具的 handler 实现保留(在 `agent_query_api/handlers.rs` 里),只是不再注册到 tool_specs + ALLOWED_TOOLS,以防万一需要回滚
- M3 待用户实跑:chat 1 次,trace 里只出现 read/grep/glob 调用,不再出现 grep_screen/read_screen/grep_memory/read_memory

## 不属于本计划

- 删除旧 4 工具的 handler 实现代码 — 保留作为 rollback 路径,留下次清理
- 修改 system.md 删除旧工具描述 — system.md 已经在 Plan-C1 RP-1 重写为 Claude Code 风格,只提 `~/.cozmio/{world,memory}/` 路径,没有旧工具名,不需要改
- Phase 2 §3 模型不说话根因修复 — 本 plan 只减轻工具选择压力,不保证修好 §3
- 旧工具的单测删除 — 保留,留下次清理

## RP-1 — 删除 4 个旧工具注册

### 文件 1:`cozmio/src-tauri/src/recall_agent/provider.rs`

#### 1.1 `recall_tool_specs()` 函数(line 1383-1401)

旧:

```rust
pub fn recall_tool_specs() -> Vec<serde_json::Value> {
    vec![
        // Legacy 4 tools — kept registered during the transition (spec v2
        // §4 + plan RP-2 §过渡态). Plan-C2 deletes these once the model
        // is confirmed to drive the放权 surface.
        legacy_grep_screen_spec(),
        legacy_read_screen_spec(),
        legacy_grep_memory_spec(),
        legacy_read_memory_spec(),
        // New 3放权 tools — sourced from each tool's own prompt.rs so
        // schema + description stay co-located with the implementation
        // (Claude Code 风格 一目录一工具 layout, RP-0).
        crate::agent_query_api::tools::read::prompt::SPEC.clone(),
        crate::agent_query_api::tools::grep::prompt::SPEC.clone(),
        crate::agent_query_api::tools::glob::prompt::SPEC.clone(),
    ]
}
```

新:

```rust
pub fn recall_tool_specs() -> Vec<serde_json::Value> {
    // Claude-Code-style放权 tools (read/grep/glob). Legacy 4 tools
    // (grep_screen/read_screen/grep_memory/read_memory) retired
    // 2026-05-28 to reduce tool count from 7 → 3 (project limit ≤ 7,
    // model choice pressure halved). Handler implementations kept in
    // agent_query_api/handlers.rs as rollback path.
    vec![
        crate::agent_query_api::tools::read::prompt::SPEC.clone(),
        crate::agent_query_api::tools::grep::prompt::SPEC.clone(),
        crate::agent_query_api::tools::glob::prompt::SPEC.clone(),
    ]
}
```

#### 1.2 删除 4 个 `legacy_*_spec()` 函数(line ~1403-1480)

整块删除:

```rust
// ---- legacy 4 tool specs (Plan-C2 deletes these) ----
//
// Descriptions are short (≤100 chars) and add a "(过渡态:推荐 read/grep)"
// hint to nudge the model toward the new surface without removing the
// old one. Schemas are unchanged so callers don't break.

fn legacy_grep_screen_spec() -> serde_json::Value { ... }
fn legacy_read_screen_spec() -> serde_json::Value { ... }
fn legacy_grep_memory_spec() -> serde_json::Value { ... }
fn legacy_read_memory_spec() -> serde_json::Value { ... }
```

(4 个函数共 ~80 行,全删。)

#### 1.3 修改测试 `recall_tool_specs_returns_7_tools_in_transition`(line ~1486)

旧:

```rust
#[test]
fn recall_tool_specs_returns_7_tools_in_transition() {
    let specs = recall_tool_specs();
    assert_eq!(
        specs.len(),
        7,
        "tool surface = 7 during the 4-legacy + 3-放权 transition (plan RP-2)"
    );
    let names: Vec<&str> = specs
        .iter()
        .map(|s| s["function"]["name"].as_str().unwrap())
        .collect();
    assert_eq!(
        names,
        vec![
            "grep_screen",
            "read_screen",
            "grep_memory",
            "read_memory",
            "read",
            "grep",
            "glob"
        ]
    );
}
```

新:

```rust
#[test]
fn recall_tool_specs_returns_3_放权_tools() {
    let specs = recall_tool_specs();
    assert_eq!(
        specs.len(),
        3,
        "tool surface = 3 after legacy 4 tools retired (2026-05-28)"
    );
    let names: Vec<&str> = specs
        .iter()
        .map(|s| s["function"]["name"].as_str().unwrap())
        .collect();
    assert_eq!(names, vec!["read", "grep", "glob"]);
}
```

### 文件 2:`cozmio/src-tauri/src/recall_agent/tool_client.rs`

#### 2.1 `ALLOWED_TOOLS` 常量(line 10-24)

旧:

```rust
pub const ALLOWED_TOOLS: &[&str] = &[
    // Screen memory (collapsed from 5 tools 2026-05-25)
    "grep_screen",
    "read_screen",
    // Long-term memory (Curator read-only API shared with Recall)
    "grep_memory",
    "read_memory",
    // Claude-Code-style放权 tools (added 2026-05-27, plan
    // projection-bootstrap-now-md-plan.md RP-2). The legacy 4 above stay
    // during the transition; Plan-C2 deletes them once the model is
    // confirmed to drive the放权 surface.
    "read",
    "grep",
    "glob",
];
```

新:

```rust
pub const ALLOWED_TOOLS: &[&str] = &[
    // Claude-Code-style放权 tools (read/grep/glob). Legacy 4 tools
    // (grep_screen/read_screen/grep_memory/read_memory) retired
    // 2026-05-28 to reduce tool count from 7 → 3 (project limit ≤ 7).
    "read",
    "grep",
    "glob",
];
```

### 验证

```cmd
cd cozmio
cargo build -p cozmio --bin cozmio
cargo test -p cozmio --lib recall_agent --no-run
```

预期:
- 0 errors
- provider.rs 测试 `recall_tool_specs_returns_3_放权_tools` 编译通过
- tool_client.rs 现有测试(3 个 mock 测试都用 `read_screen` 作为示例工具名,但它们测的是 HTTP 层行为,不依赖 ALLOWED_TOOLS 白名单,所以不会破坏)

## 飞轮 commit

单一 commit:

```
refactor(recall): retire legacy 4 tools, keep read/grep/glob only

工具数量从 7 降到 3(项目铁律 ≤ 7,当前 7 = 上限)。模型选择压力减半,
可能间接改善 Phase 1 §3 模型不说话问题。

改动:
- provider.rs::recall_tool_specs() 删除 4 个 legacy_*_spec() 调用
- 删除 4 个 legacy_*_spec() 函数定义(~80 行)
- 测试改名 recall_tool_specs_returns_3_放权_tools,断言 len=3
- tool_client.rs::ALLOWED_TOOLS 删除 4 个旧工具名

Handler 实现保留在 agent_query_api/handlers.rs 作为 rollback 路径。

Retire-Legacy-4-Tools / 2026-05-28-retire-legacy-4-tools-plan.md
```

## 风险 / 假设

- **假设 1**:system.md 已经不提旧 4 工具名,只提 `~/.cozmio/{world,memory}/` 路径。已读 Plan-C1 RP-1 确认。
- **假设 2**:tool_client.rs 的 3 个单测(`read_screen_non_2xx_surfaces_status_and_server_error` / `read_screen_2xx_parses_real_response_shape` / `read_screen_2xx_with_non_json_body_reports_parse_failed_with_excerpt`)用 `read_screen` 作为示例工具名,但它们测的是 HTTP 层行为(status code / JSON parse / error excerpt),不依赖 ALLOWED_TOOLS 白名单,所以删除 `read_screen` 不会破坏这些测试。**验证方法**:跑 `cargo test -p cozmio --lib recall_agent::tool_client --no-run`,如果编译通过就证明假设成立。
- **风险 1**:如果用户实测后发现模型完全不会用新 3 工具,需要回滚。回滚路径:恢复 provider.rs 的 4 个 legacy_*_spec() 调用 + tool_client.rs 的 4 个旧工具名。Handler 实现已保留,回滚成本 < 5 分钟。
- **风险 2**:Phase 1 §3 模型不说话可能跟工具数量无关,删除旧工具后 §3 仍然存在。这不影响本 plan 的价值:**工具数量从 7 降到 3 本身就是项目铁律要求的**,跟 §3 是否修好无关。

## 文件清单

新建:
- `docs/superpowers/plans/2026-05-28-retire-legacy-4-tools-plan.md`(本文件)

修改:
- `cozmio/src-tauri/src/recall_agent/provider.rs`
- `cozmio/src-tauri/src/recall_agent/tool_client.rs`
- `verification/last_result.json`(飞轮)
- `feature_list.json`(飞轮)
- `claude-progress.txt`(飞轮)

## 维护历史

| 日期 | 改动 | 作者 |
|---|---|---|
| 2026-05-28 | 初版 mini-plan,1 RP decision-complete | 主 agent |
