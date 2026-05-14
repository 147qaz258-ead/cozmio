---
name: project-agent-eval
description: "【第三阶段：验证层】当修改了 Agent 的记忆策略、上下文选择、系统提示词、Skill、触发器、工具、输出格式、模型路由或降级行为之后，需要验证改动是否真的让 Agent 行为变好时使用。必须提供 Baseline（改动前）和 Variant（改动后）对比，以及可观察的 Trace 证据，才能下结论。不接受仅靠编译通过或主观感受做结论。"
---

# Project Agent Eval Skill

## 定位

**本 Skill 是 Agent 开发流水线的第三阶段：验证层。**

前置条件：已经完成了架构设计（`agent-system-design-driver`）和/或 Prompt 审查（`agent-design-review`），并实施了具体改动。

**核心原则：没有 Baseline 和 Trace，不能声称改善。**

## What This Skill Is

- 测试本项目（cozmio）的 Agent 改动是否真正有效
- 对比 Baseline（改动前）和 Variant（改动后）在具体场景的行为
- 产出：eval case + baseline + variant + trace + score + decision
- 基于可观察证据生成评估报告

## What This Skill Is NOT

- 不是用来写评估理论或方法论文档的
- 不是测试 Skill 文档是否完整的
- 不接受没有 Trace 证据的文档式答案
- 编译通过 / 类型检查通过不等于 Agent 行为改善

## Core Requirement

**Without baseline and trace, you cannot claim improvement.**

Every evaluation must include:
1. **Baseline**: Current behavior before the change
2. **Variant**: Behavior with the change
3. **Trace**: Observable evidence (logs, outputs, screenshots)
4. **Score**: 6-dimension rubric evaluation
5. **Decision**: keep / revise / discard / continue_observing

## When to Invoke

Invoke this skill when:
- You modified memory, context selection, prompts, skills, triggers, tools, output format, model routing, or fallback behavior
- You want to verify the change actually improved agent behavior
- You need to decide whether to keep, revise, or discard a change

## Eval Flow

1. **Inspect project paths** - Find agent entrypoint, capture, context assembly, memory, model client, execution, output, logs
2. **Decide run_type** - real_run / dry_run / synthetic / missing_integration
3. **Define baseline/variant** - Clear variable being tested
4. **Capture trace** - Required evidence from actual runs
5. **Score and decide** - 6 dimensions + decision type
6. **Document in eval_runs.jsonl and latest.md**

## Output

This skill produces:
- Evaluation case definition
- Baseline vs variant comparison
- Trace evidence references
- 6-dimension scores
- Finding and decision
- Next action for bridging if missing_integration
