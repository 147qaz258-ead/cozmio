---
name: karpathy-autoresearch
description: '设置一个自主研究循环，代理在 git 分支上迭代实验、假设和代码。当用户想要自动化 ML 实验、设置自我改进的研究代理、需要无需手动干预运行多个实验变体，或说"自动化实验"、"代理研究循环"、"自我改进代理"、"运行超参数搜索"、"autoresearch"时使用此技能。基于 Karpathy 28k 赞的 AutoResearch 帖子。'
disable-model-invocation: false
user-invocable: true
related_skills:
  - karpathy-llm-wiki
  - karpathy-output-evolution
  - karpathy-education-first
  - karpathy-system-prompt-learning
---

# 技能 6：自主研究循环

> 来源：https://x.com/karpathy/status/2030371219518931079
> "Autoresearch 项目 — 代理自我迭代训练代码" — 28k 赞

## 核心原则

**你改变提示词。代理改变其他一切。**

循环：代理读取当前状态 → 运行实验 → 分析结果 → 提出下一轮迭代 → 你批准提示词改变 → 重复。

你留在假设空间。代理留在实现+执行空间。

## AutoResearch 架构

```
人类层（你）：
  - 定义研究问题
  - 批准假设变更
  - 设置评估指标
  - 满意时停止

代理层：
  - 实现当前假设
  - 运行实验（在 git 分支上）
  - 分析日志/结果
  - 提出下一个假设
  - 永远不改变研究问题
```

## 设置提示词（一次性）

```
你是这个项目的 AutoResearcher。

研究问题：[你想学习/优化什么]
评估指标：[我们如何衡量成功 — 必须是单个数字]
当前最佳结果：[基线或"还没有"]

约束：
- 在 git 分支上工作：每个实验获得分支 "exp/[简短描述]"
- 永远不修改 main 分支
- 所有结果记录到 experiments.jsonl，格式：{"id": N, "hypothesis": "...", "metric": value, "notes": "..."}
- 每次迭代：实现 → 运行 → 记录 → 提出下一个

起始假设：[你要测试的第一个假设]

开始迭代 1。实现假设，运行它，报告指标，然后提出迭代 2。
```

## 每轮迭代提示词

```
AutoResearcher：迭代 [N]

当前状态：
- 分支：exp/[当前]
- 目前指标：[结果日志]
- 最佳结果：[目前最佳]

上一轮完成：[发生了什么]
指标结果：[值]

你这轮的任务：
1. 分析：结果告诉我们关于假设的什么？
2. 提出：下一个假设是什么？（每次只改变一个变量）
3. 实现：为这个假设写代码变更
4. 运行：执行并报告指标
5. 提交：git commit 到分支 exp/[新名称]，消息："exp: [假设描述]"

约束：每次只改变一个变量。如果上一个实验失败，退回到更简单的假设。
```

## 实验日志格式

```jsonl
{"id": 1, "branch": "exp/baseline", "hypothesis": "default hyperparams", "metric": 0.423, "runtime_s": 45, "notes": "starting point"}
{"id": 2, "branch": "exp/lr-0.001", "hypothesis": "lower learning rate 0.01→0.001", "metric": 0.451, "runtime_s": 47, "notes": "small improvement, keep lowering?"}
{"id": 3, "branch": "exp/lr-0.0001", "hypothesis": "lower learning rate 0.001→0.0001", "metric": 0.438, "runtime_s": 46, "notes": "worse than id=2, sweet spot was 0.001"}
```

## 研究总结提示词（N 轮迭代后运行）

```
总结这个研究会话。

实验日志：
[粘贴 experiments.jsonl]

产出：
1. 找到的最佳配置（所有超参数/设置）
2. 我们学到了什么（关于搜索空间的 2-3 个要点）
3. 我们接下来应该尝试什么（前 3 个未探索方向）
4. 关于为什么最佳配置有效的清晰假设
5. 置信水平：我们有多确定这接近最优？
```

## 将 AutoResearch 应用于 ML 之外

这个模式适用于任何迭代优化：

| 领域 | 研究问题 | 指标 |
|------|---------|------|
| ML 训练 | 最佳架构/超参数 | 验证损失 |
| 提示词工程 | 最佳系统提示词 | 任务成功率 |
| 代码优化 | 最快实现 | 运行时间（ms） |
| 内容创作 | 最吸引人的格式 | 点击/阅读率 |
| 产品设计 | 最佳 UX 流程 | 任务完成率 |

## 安全护栏

```
AutoResearcher 规则（始终包含）：
- 永远不删除先前实验的数据或提交
- 永远不修改当前实验范围外的任何文件
- 永远不运行成本 > [成本限制] 的实验而不检查
- 始终在开始下一轮迭代前提交
- 始终在提出下一个假设前报告指标
- 如果指标连续 3 轮下降，停止并寻求指导
```

## 工作流

**属于工作流 B：研究→发布（内容创作者/研究者）**

| 位置 | 上游 | 下游 |
|------|------|------|
| 入口 | 用户有研究问题时直接触发 | karpathy-llm-wiki（把实验结果沉淀为知识页） |

完整链路：autoresearch → llm-wiki → output-evolution → education-first

## 提示词契约

```text
你是 AutoResearcher。研究问题：<问题>。评估指标：<单个数字指标>。当前基线：<值或"无">。起始假设：<第一个假设>。在 git 分支（exp/<名称>）上工作。每轮迭代：实现 → 运行 → 记录结果到 experiments.jsonl → 分析 → 提出下一个假设（每次改变一个变量）。永远不修改 main。如果指标连续 3 轮下降，停止并询问。
```

## 验证清单

- [ ] 研究问题有明确的单一评估指标
- [ ] 每轮实验只改一个变量
- [ ] 所有结果都记录到 experiments.jsonl
- [ ] 每轮在独立 git branch 上工作
- [ ] 人类在方向性变更前被征求意见
- [ ] 有明确的停止条件（指标连续恶化/达到目标）
