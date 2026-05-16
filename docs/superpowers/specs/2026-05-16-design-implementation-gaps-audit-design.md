# Design Implementation Gaps Audit — Spec

日期：2026-05-16
类型：traditional_software（审计/文档型）
状态：spec-draft，待用户审阅

---

## 1. 背景

`docs/debug/2026-05-12-design-implementation-gaps.md` 列出了 17 条"设计意图 vs 实际状态"的偏差。
当时是问题登记，**不是修复登记**。

到 2026-05-16，飞轮文档（`claude-progress.txt` / `feature_list.json` / `verification/last_verification.json`）出现了三种与偏差文档的潜在错位：

- **类型 A：已修但未记录**——代码已经修，但飞轮文档没有反映；下一 session 接手者会以为还没修。
- **类型 B：未修但飞轮疑似声称已修**——飞轮文档用一句话盖过去（如 "RP-6: confirmed canonical"），但代码事实是问题还在。
- **类型 C：归因可疑**——把现象归到"模型不行"，但其他文档（如 `pi_vision_recovery.md`）反证根因可能是硬件/参数/超时。

这三种错位都让"下一步该做什么"失去依据。

## 2. 目标

对 17 条偏差做一次**纯代码层审计**，输出一份对账表，让任何接手者能在不重新探查代码的情况下回答：

1. 这条问题现在到底解决了没？
2. 飞轮文档和代码事实有没有不一致？
3. 这条的下一步动作标签是什么？

## 3. 非目标（明确不做）

- **不**修代码
- **不**改 `feature_list.json` / `claude-progress.txt` / `verification/last_verification.json`
- **不**跑 `cargo test` / `cargo build` / 桌面端 / Ollama
- **不**为审计结论展开"具体怎么修"的方案——那是下一阶段
- **不**重新论证 17 条偏差本身是否成立——以偏差文档为准

## 4. 输入

唯一权威输入：`docs/debug/2026-05-12-design-implementation-gaps.md` 的 17 条问题（含 1 条产品需求"聊天页面"，按问题处理）。

参考材料（用于交叉验证、不作主输入）：
- `claude-progress.txt`
- `feature_list.json`
- `verification/last_verification.json`
- `docs/debug/2026-05-13-functional-redesign-execution-plan.md`
- `docs/debug/pi_vision_recovery.md`
- `docs/superpowers/specs/` 下的相关设计文档（按需读）
- 偏差文档每条引用的源代码文件

## 5. 方法

对每条偏差，按下列固定步骤执行：

1. **抽取关键符号**——从偏差描述里抽出函数名、文件路径、配置字段等可 grep 的标识符。
2. **代码现状 grep**——用 `Grep` 工具确认这些符号当前在代码中的状态。
3. **读相关代码段**——用 `Read` 工具读 grep 出的位置上下文。
4. **比对偏差描述**——判断当前代码与偏差描述说的一致还是不一致。
5. **交叉飞轮文档**——在 `claude-progress.txt` / `feature_list.json` 中 grep 相关 ID/关键词，看是否有已修复声明。
6. **判定 + 取证**——按下一节的判定枚举打标签，并记录最少 1 个 `file:line` + 关键片段作为证据。

## 6. 判定枚举（强制）

每条偏差必须被归到下列五档之一，不允许"模糊"：

| 标签 | 定义 |
|---|---|
| `FIXED-LOGGED` | 代码事实已修，飞轮文档（progress 或 feature_list）有对应记录 |
| `FIXED-UNLOGGED` | 代码事实已修，但飞轮文档未反映或仍标 pending/partial |
| `PARTIAL` | 代码部分修了（如 3 个点修了 2 个），剩余项要明确列出 |
| `UNFIXED` | 代码事实显示问题仍在；如果飞轮文档声称已修，要标记 "drift" |
| `RUNTIME-ONLY` | 仅靠静态代码无法判定（如 "运行时 DB 中 0 条 embedding"）；要明确说明需要哪种运行时探针才能验证 |

**禁止使用**：`unknown` / `inconclusive` / `pending review`。如果一条同时跨多档（如部分修但仍有 runtime 部分），用主档加备注。

## 7. 产出

**单一产出文件**：`docs/debug/2026-05-16-design-implementation-gaps-audit.md`

### 文件骨架

```markdown
# Design Implementation Gaps Audit

日期：2026-05-16
基线文档：docs/debug/2026-05-12-design-implementation-gaps.md
方法：纯代码层审计（grep + read，不跑测试，不动代码，不改飞轮文档）

## 审计总览

[一段不超过 8 行的总览：17 条中各档分布数量、最重要的 drift]

## 逐条审计

### 问题 1：human_context.md 路径错位

- **判定**：<五档之一>
- **代码证据**：
  - `prompt_context.rs:NNN` — <1-2 行实际代码 + 现状描述>
  - `memory_consolidation.rs:NNN` — <...>
  - `memory_compaction.rs:NNN` — <...>
- **飞轮文档记录情况**：<已记录 / 未记录 / 声称已修但代码反证 / 未提及>
- **下一步建议**：<补记录 | 立即修 | 立项设计 | 暂不动 | 写运行时探针> （单选标签 + 一句话理由）

### 问题 2 ... 问题 17

[同样模板]

## 汇总优先级表

按四档排序，不重复列证据，只列标题 + 判定 + 下一步标签：

### A. 严重未修（UNFIXED + 高影响）
| # | 标题 | 下一步标签 |
| ... |

### B. 已修待补记录（FIXED-UNLOGGED）
...

### C. 部分修（PARTIAL）
...

### D. 需运行时验证（RUNTIME-ONLY）
...

## 飞轮文档漂移（drift）清单

只列 "代码事实" 与 "飞轮文档" 不一致的条目，包括：
- 飞轮声称已修但代码未修
- 代码已修但飞轮未记录
- 飞轮归因可疑（如 "模型不行" 被 pi_vision_recovery 反驳）

## 审计未覆盖的部分

明确说明：本审计不验证运行时行为；不对偏差结论本身重新论证。
RUNTIME-ONLY 标签的条目需要单独的运行时探针 session 才能闭合。
```

### 强制约束

- 每条偏差至少 1 个 `file:line`，引用必须是当前代码（不是偏差文档里的旧引用）。
- 飞轮文档记录情况必须给出具体 grep 关键词或行号；不能只说"似乎记录了"。
- 下一步建议**只能**是这五个标签之一：`补记录` / `立即修` / `立项设计` / `暂不动` / `写运行时探针`。

## 8. 范围边界

- 17 条全做，不可裁剪。
- 偏差文档结尾的 "新功能需求：聊天页面" 也算一条（编号沿用偏差文档的位置，作为第 18 条但标注 "feature_request" 类型）——它的判定枚举退化为：`存在` / `不存在` / `部分实现`。
- 不审计偏差文档**之外**的问题（如 `BOX-DISPLAY` 系列、`AUTO-UPDATE`）。

## 9. 验证（本规格本身的完成判定）

审计任务完成的判定标准（不是审计**结论**通过的标准）：

1. 产出文件存在于 `docs/debug/2026-05-16-design-implementation-gaps-audit.md`
2. 17 + 1 条全部出现，每条有判定标签和至少 1 个 `file:line` 证据
3. 没有任何条目使用禁止词（`unknown` / `inconclusive` / `pending review`）
4. 末尾有汇总优先级表 + 飞轮漂移清单
5. 用三个反向问题自检通过：
   - 任选一条，仅看产出能否回答 "解决了没"
   - 飞轮 / 代码漂移能否一眼看出
   - 每条都有明确的下一步标签（不能是模糊描述）

## 10. 不在本规格内的决定

以下问题留给后续 session：

- 审计完成后，**先补记录还是先立项修复**——由审计结论决定。
- "归因可疑"（如 LIVE-PRODUCT-PROOF 把 qwen3-vl 空输出归到模型）的**重判方案**（重跑哪些 prompt、用什么 rubric）——这是模型输出验证型设计，单独立项。
- "FIXED-UNLOGGED" 的飞轮回填**批次合并策略**——审计完成后再决定是逐条补还是合并补。

## 11. 风险

- **风险 1**：当前代码与偏差文档引用的行号已经漂移（5-12 至 5-16 之间发生了多次重构）。缓解：以符号 grep 为主，不依赖原行号。
- **风险 2**：某些条目的"修复"可能藏在重命名后的新模块（如 `memory_protocol.rs`、`memory_layers.rs`），不是原偏差文档提的位置。缓解：grep 时同时搜旧符号和领域关键词。
- **风险 3**：审计员（我）的判定可能过度依赖飞轮文档的措辞而不是代码事实。缓解：判定枚举强制要求"代码证据先于飞轮文档"，飞轮文档只用于打 drift 标签。

## 12. 衔接下一阶段

按 `brainstorming` 技能：本任务是 traditional_software 类型，spec 通过后应调用 `writing-plans` 技能生成实施计划。

实施计划只需覆盖 17+1 条的执行顺序与产出文件落盘步骤，不引入新代码改动。
