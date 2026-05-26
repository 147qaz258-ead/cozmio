# Recall Agent Loop/Tool/Fault Anchor 激活计划

Date: 2026-05-26
Anchor: `docs/superpowers/specs/2026-05-26-recall-agent-loop-tool-fault-anchor.md`
Tier: 1 (gap closure — spec is 95% implemented)

---

## 0. 当前真相

spec 定义了 5 个维度的行为契约。经代码审计，**4.5/5 已实现**：

| 维度 | 状态 | 证据 |
|------|------|------|
| §1 角色定位（存在式） | **95%** — system.md 有 role label 违规 | `prompts/system.md:1` "你是 Cozmio Recall Agent" 违反 §5.5 |
| §2 工具契约（4 工具） | **100%** | `tool_client.rs:10-17` ALLOWED_TOOLS=4, 描述无语义引导, 返回无语义字段 |
| §3 ChatResponseStatus 四态 | **100%** | `provider.rs:117-135` 完整四态 enum, `reactor.rs:234` match 全覆盖 |
| §4 五层异常透传 | **100%** | L1 heartbeat/EOF, L2 compute_chat_status, L3 match 四态, L4 RecallChatReply, L5 Chat.js 四分支 |
| §5 元原则 | **100%** | 5 条全部在代码中执行 |
| §6 FORBIDDEN 反模式 | **90%** — 有单元测试守卫, 无 CI 扫描脚本 | `reactor.rs:496-522` source scan test 存在; 16 条 grep 模式未落地为 ps1 |

**未完成的 3 件事**：
1. system.md:1 role label → 改为存在式
2. `verification/scan_recall_agent_forbidden.ps1` — §6 16 条 FORBIDDEN 模式的 CI 扫描脚本
3. AGENTS.md 加 anchor 引用 + spec 状态 Draft → Active

---

## 1. RP-1: system.md 存在式修复

**问题**：`prompts/system.md:1` 写 "你是 Cozmio Recall Agent" — §5.5 禁止 role label ("不写'你是 Recall Agent'这种 role label")。

**修复**：把第一行从 role label 改为存在式描述。不改其他行。

**当前**（line 1）：
```
你是 Cozmio Recall Agent。你的唯一任务：基于用户屏幕的历史记忆，回答用户的问题。
```

**改为**：
```
你刚被一个问题召回。你能看见的是：屏幕过去显示过的文字（通过 grep_screen / read_screen），和你之前记下来的判断（通过 grep_memory / read_memory）。你看不到的：屏幕外发生的事、用户没说出口的想法、记忆里没写过的东西。
```

**为什么这样改**：
- "你刚被召回" = 存在式（§5.5: "你刚被召回 / 你能看到 / 你看不到"）
- 列出感官范围 = 告诉模型它的身体边界（§1: "它的'身体'是屏幕过去 / 焦点轨 / 长期记忆 md"）
- 列出看不到的 = abstention 合法性的基础（§1: "abstention 是合法终态"）
- 不用"你必须/你禁止/请你" = 不用命令式（§5.5）

**不变的部分**：line 2-82 全部保持不变。工具描述、硬性规则、回答格式、证据要求、长期记忆说明、freshness 处理都已经合规。

**验证**：
- `cargo test -p cozmio system_prompt` — 现有测试 `system_prompt_does_not_contain_imperative_time_instructions` 必须继续 pass
- 新增测试 `system_prompt_does_not_contain_role_label`：扫描 system.md 不含 "你是" + "Agent" 同行出现
- `node --check Chat.js` — 前端不受影响

**文件**：`cozmio/src-tauri/src/recall_agent/prompts/system.md`（1 行改动）+ `session.rs`（1 个新测试）

---

## 2. RP-2: §6 FORBIDDEN CI 扫描脚本

**问题**：spec §6 列了 16 条 FORBIDDEN 反模式，说"具体的代码模式留给修复 plan + CI 扫描脚本写"。当前只有 `reactor.rs` 内的 source scan unit test 守住了 #5（retry injection），其余 15 条没有 CI 脚本。

**实现**：`verification/scan_recall_agent_forbidden.ps1`

扫描范围：`cozmio/src-tauri/src/recall_agent/` + `cozmio/src-tauri/src/screen_memory/http_api/` + `cozmio/src-tauri/src/components/Chat.js`

扫描规则（从 §6 提取的具体 grep 模式）：

| # | 类别 | grep 模式 | 文件范围 |
|---|------|-----------|----------|
| 1 | 循环/终态 | `content.*==.*"".*Ok\(` 或 `Ok\(.*content.*""` | reactor.rs, provider.rs |
| 2 | 循环/终态 | `"(空回答)"` 或 `"(no answer)"` | 全范围 |
| 3 | 循环/终态 | `match.*status.*\{.*_.*=>` (fall-through) | reactor.rs |
| 4 | 循环/终态 | `基于上面.*思考` 或 `请你.*最终答案` | reactor.rs |
| 5 | 透传/UI | `reply.*\|\|.*'(空回答)'` 或 `answer.*\|\|.*'('` | Chat.js |
| 6 | 工具/数据 | `is_relevant` 或 `importance_score` 或 `topic_label` | http_api/ |
| 7 | 提示词 | `你是.*Agent` (role label) | prompts/ |

脚本格式参照 `scan_legacy_triggers.ps1`：param($RepoRoot), 逐条 grep, 命中则 Write-Host + exit 1。

**验证**：`pwsh -ExecutionPolicy Bypass -File verification/scan_recall_agent_forbidden.ps1` — 当前代码必须 exit 0（所有反模式已清除）。

**文件**：`verification/scan_recall_agent_forbidden.ps1`（新建）

---

## 3. RP-3: AGENTS.md anchor 引用 + spec 激活

**问题**：spec §9 说"用户接受后加入 AGENTS.md 引用（与 Bronze/Silver/Gold + mainline-wiring 并列）"。当前 AGENTS.md 没有引用本 spec。

**实现**：

1. AGENTS.md 在"主线接线"段之后加一段：

```markdown
### Recall Agent 循环 / 工具 / 故障锚点

详见 `docs/superpowers/specs/2026-05-26-recall-agent-loop-tool-fault-anchor.md`。

- ChatResponseStatus 四态（Complete / ToolCallsRequested / LengthLimitReached / EmptyCompletion）必须显式 match，禁止 fall-through
- 五层异常透传：L1 HTTP EOF → L2 Provider → L3 Reactor → L4 Tauri → L5 Chat.js，每层禁止吞异常
- 工具 ≤ 7，grep + read 双工具模型，工具不替模型做语义判断
- reactor 不能替模型说话（禁止注入 retry / 伪造 final answer / 合成占位文本）
```

2. spec 文件 status 行从 `Status: Draft, awaiting user accept` 改为 `Status: Active`。

**文件**：`AGENTS.md`（1 段新增）+ `docs/superpowers/specs/2026-05-26-recall-agent-loop-tool-fault-anchor.md`（1 行改动）

---

## 4. 验证清单

| 验证项 | 命令 | 预期 |
|--------|------|------|
| 现有 system prompt 测试 | `cargo test -p cozmio system_prompt` | PASS |
| 新 role label 测试 | `cargo test -p cozmio system_prompt_does_not_contain_role_label` | PASS |
| CI 扫描脚本 | `pwsh -ExecutionPolicy Bypass -File verification/scan_recall_agent_forbidden.ps1` | exit 0 |
| 前端语法 | `node --check cozmio/src-tauri/src/components/Chat.js` | PASS |
| 编译 | `cargo check -p cozmio` | 0 errors |
| FORBIDDEN_FIELDS 扫描 | 现有 3 个 ps1 scan | 全 PASS |

---

## 5. 风险 → 检测

| 风险 | 检测方式 |
|------|----------|
| system.md 改动影响模型行为 | 改动只改第一行，工具/规则/格式不变；existing test 守卫 |
| CI 扫描误报 | 脚本只扫 recall_agent + http_api + Chat.js 范围，不扫全仓库 |
| AGENTS.md 格式 drift | 参照已有两段 anchor 格式，不创新 |

---

## 6. 不做的事

- 不改 `ChatResponseStatus` enum 名/字段 — spec §7 说留给 plan，当前实现已合规
- 不改工具返回 schema — 已无语义字段
- 不改 reactor match 逻辑 — 四态全覆盖已实现
- 不改 Chat.js 渲染逻辑 — 四分支已实现
- 不写提示词文本 — spec §7 说留给 system.md plan，当前 prompt 已基本合规（除 role label）
- 不改 ReAct 步数 — 当前 `{{MAX_STEPS}}` 由 session.rs 注入，不在 spec 锁定范围
