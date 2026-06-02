# Stage 1 Plan 00：目标修正与 Gate 护栏

日期：2026-05-31

输入 spec：
- `docs/superpowers/specs/2026-05-31-stage1-context-compression-and-world-agent-design.md`
- `docs/superpowers/specs/2026-05-31-legacy-module-activation-design.md`
- `cozmio_stage1_targets.md`

Tier：2

## Current Truth

- `cozmio_stage1_targets.md` 已改成修正版：Stage 1 不再要求固定复盘卡、页面锚点、状态 enum、Skill 字段。
- `verification/scan_stage1_no_field_protocols.ps1` 已存在，阻止 `recap_card`、`page_anchor`、`flow_candidate`、`skill_draft`、`session_search`、`skill_search` 进入主线实现；these names are not allowed in implementation.
- `feature_list.json` 当前 Stage 1 状态是 `gate0_scan_pass`。
- `verification/last_result.json` 记录 Gate-0 在 Windows PowerShell 和 PowerShell 7 中通过。

## Acceptance Evidence

- 命令：`powershell -NoProfile -ExecutionPolicy Bypass -File verification/scan_stage1_no_field_protocols.ps1`
- 期望：exit 0。
- 文件证据：`cozmio_stage1_targets.md` 不再把固定字段作为实现目标。
- M1：master 上包含 Gate-0 脚本和修正版目标文档 commit。
- M2：后续 Stage 1 PR 的验证命令必须包含 Gate-0。
- M3：每次 Stage 1 实现后 `verification/last_result.json` 记录 Gate-0 结果。

## RP-0：把 Gate-0 设为 Stage 1 必跑项

**Current Truth**
- Gate-0 脚本已创建但未写入每个后续计划的必跑验证集合。

**Implementation Shape**
- 所有 Stage 1 后续计划的 Acceptance Evidence 都包含 Gate-0。
- `verification/last_result.json` 的 Stage 1 result schema 记录 `gate0_scan`。
- `feature_list.json` 中 Stage 1 任务的 verification_script 包含 Gate-0。

**Key Path Tracing**

```text
developer changes Stage 1 code
  -> run scan_stage1_no_field_protocols.ps1
  -> fail if field protocol appears
  -> record result in verification/last_result.json
```

**Risk -> Detection**

| 风险 | 检测 |
|---|---|
| 实现者新增固定字段协议 | Gate-0 fail |
| 实现者把新字段协议换名混入 | code review + semantic boundary scan |
| 文档和代码验证脱节 | feature_list verification_script 缺 Gate-0 |

**Acceptance Evidence**
- Gate-0 exit 0。
- 后续 Stage 1 plans 均引用 Gate-0。

## RP-1：把旧目标文档变成路线图，不再变成 schema

**Current Truth**
- 旧目标文档的初衷有价值：重复经验、长期画像、主动能力。
- 旧写法的问题是固定字段和状态词。

**Implementation Shape**
- 保留修正版 `cozmio_stage1_targets.md`。
- 后续实现只能引用它的阶段目标和成功标准。
- 不允许把它里面的自然语言例子变成代码字段。

**Key Path Tracing**

```text
cozmio_stage1_targets.md
  -> design docs
  -> implementation plans
  -> Gate-0 prevents schema drift
```

**Risk -> Detection**

| 风险 | 检测 |
|---|---|
| 目标文档再次写入固定输出格式 | docs review |
| AI Coding 从旧缓存继续用旧词 | Gate-0 + AGENTS.md link |

**Acceptance Evidence**
- 修正版目标文档存在。
- `AGENTS.md` 指向 corrected Stage 1 docs。

## A-F 自审

- A. 输入完整：已读 Stage 1 corrected spec、legacy activation design、目标文档。
- B. Current Truth 真实：Gate-0 已存在并通过。
- C. 数据流闭环：文档目标进入计划前先过 Gate。
- D. 风险映射完整：字段协议漂移有扫描检测。
- E. 口子词清零：无开放判断留给执行者。
- F. 验证可机械执行：PowerShell 脚本 exit code。
