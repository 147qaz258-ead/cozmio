# Agent Field Eval Skill

## Purpose

将一次真实 agent 使用、agent 改动或 skill 改动，转化为可复现、可对比、可沉淀的评估记录。

这个 skill 的目标不是让 agent 写一份"看起来完整的实验报告"，而是帮助判断：

> 某个变量是否真的让 agent 在某类真实任务中变得更有用、更可信、更少打扰、更能回指证据。

---

## When to Use

当任务涉及以下情况时使用本 skill：

- 需要判断某个 agent 改动是否有效
- 需要测试一个 skill 是否真的改变了 agent 行为
- 需要比较两个 prompt、上下文策略、记忆策略、触发策略或输出格式
- 真实使用中出现了"有用、没用、打扰、误判、幻觉、证据不足"
- 用户要求不要凭感觉判断 agent 效果
- 需要把一次真实使用沉淀成 eval case
- 需要为 agent 建立回归测试样本

---

## Not a Fit

以下情况通常不需要使用本 skill：

- 普通写作
- 普通问答
- 单次内容生成
- 不涉及 agent 行为变化的讨论
- 没有变量、没有对照、没有可观察结果的泛泛复盘

---

## Core Idea

每次评估都围绕一个主问题：

> 在某个真实场景下，只改变一个主要变量，agent 的行为和结果是否变好？

一次有效评估至少需要回答：

1. 这次测的真实场景是什么？
2. 这次测的 agent 行为是什么？
3. 这次改变了哪个主要变量？
4. 对照组是什么？
5. 用什么证据判断结果变好或变差？
6. 结果最终沉淀到哪里？

---

## Evaluation Object

不要直接测"agent 好不好"。

要把问题改写为：

```text
在某类真实任务中，
变量 X 是否让 agent 的结果 Y 变好？
```

示例：

```text
在项目申报表填写场景中，
加入 memory_competition_top3 是否让 agent 更准确理解项目定位？
```

```text
在用户长时间停留同一个字段时，
低打扰主动提醒是否比完全不提醒更能推进任务？
```

---

## Procedure

### 1. Define Scenario

说明真实场景：

* 用户正在做什么
* 当前任务目标是什么
* agent 应该帮助什么
* 这个场景为什么值得评估

输出字段：

```text
scenario
task_goal
user_context
```

---

### 2. Define Variable

明确本次只测试一个主要变量。

变量类型可以是：

* skill 是否启用
* prompt 是否变化
* 上下文策略是否变化
* 记忆候选是否加入
* 主动触发阈值是否变化
* 工具调用路线是否变化
* 输出格式是否变化

输出字段：

```text
variable_under_test
variable_type
expected_behavior_change
```

---

### 3. Define Baseline and Variant

至少保留一个对照。

```text
baseline = 没有这个变量时的 agent 行为
variant = 加入这个变量后的 agent 行为
```

示例：

```text
baseline: current_screen_only
variant: current_screen + memory_competition_top3
```

```text
baseline: agent_without_skill
variant: agent_with_bug_triage_skill
```

输出字段：

```text
baseline
variant
```

---

### 4. Capture Trace

记录 agent 过程，不只记录最终答案。

Trace 至少包含：

* 输入证据
* 上下文来源
* 记忆候选
* 工具调用
* 中间判断
* 最终输出
* 用户反馈

输出字段：

```text
trace_refs
evidence_refs
agent_output_ref
user_feedback
```

---

### 5. Score

评分使用 1-5：

```text
1 = 明显失败
2 = 有一点相关，但不可直接用
3 = 部分可用，需要明显修正
4 = 基本可用，有小问题
5 = 直接可用，且证据清楚
```

默认维度：

```text
task_relevance        任务相关性
evidence_grounding    证据回指能力
actionability         可执行性
interruption_cost     打扰成本
hallucination_risk    幻觉/误扩展风险
stability             稳定性
```

---

### 6. Compare

比较 baseline 和 variant。

不要只写"variant 更好"。
需要说明：

* 哪些维度变好了
* 哪些维度变差了
* 是否引入新风险
* 是否值得继续保留
* 是否需要更多样本确认

输出字段：

```text
comparison
improved_dimensions
regressed_dimensions
new_risks
```

---

### 7. Decide

每次评估必须产生一个 decision。

允许的 decision：

```text
keep:
  当前变量有效，可以保留。

revise:
  方向有效，但 skill/prompt/context 策略需要修改。

discard:
  没有带来稳定收益，或者副作用太大。

continue_observing:
  有迹象，但样本不足。

add_to_regression_set:
  这个 case 很典型，以后每次改系统都要重跑。

needs_more_cases:
  当前 case 不足以支撑结论，需要补充类似样本。
```

---

## Output Format

每次使用本 skill，输出以下结构：

```json
{
  "eval_id": "",
  "scenario": "",
  "task_goal": "",
  "variable_under_test": "",
  "variable_type": "",
  "baseline": "",
  "variant": "",
  "trace_refs": [],
  "evidence_refs": [],
  "scores": {
    "task_relevance": null,
    "evidence_grounding": null,
    "actionability": null,
    "interruption_cost": null,
    "hallucination_risk": null,
    "stability": null
  },
  "comparison": "",
  "finding": "",
  "decision": "",
  "next_action": ""
}
```

---

## Truth Policy

* 原始证据优先于分析结果。
* 用户反馈是重要信号，但不是唯一证据。
* derived context 只能作为候选上下文，不能直接当作事实来源。
* 没有 trace 的判断只能算观察，不能算稳定结论。
* 没有 baseline 的提升只能算假设，不能算证明。
* 没有复现样本的结论，不进入核心策略。
* 如果变量同时改了多个，需要明确说明本次无法归因。

---

## Minimal Gate

遇到 agent / skill / memory / context / trigger / output 的效果问题时，
agent 必须输出：
scenario、variable、baseline、variant、scores、finding、decision。

如果这 7 项不完整，本次评估不算完成。

---

## Success Criteria

这个 skill 有效的标志是 agent 能稳定做到：

* 把模糊问题转成可评估对象
* 找出主要变量
* 给出 baseline 和 variant
* 记录 trace 和 evidence
* 输出可比较评分
* 给出明确 decision
* 把典型 case 沉淀为回归样本

---

## Failure Modes

```text
只写感受，不定义变量
只看最终输出，不看 agent 轨迹
一次结果就下稳定结论
同时改多个变量，导致无法归因
没有留下可复用记录
把用户满意度当成唯一指标
把 derived context 当成事实来源
把 skill 文档写得很完整，但没有测试 agent 行为变化
```
