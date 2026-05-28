---
name: karpathy-methodology
description: '应用 Andrej Karpathy 的 AI 方法论和原则，源自其 2023-2026 年的洞见。当用户想要应用 Karpathy 式思维、需要代理工程指导、LLM 知识库、极简编码、理解优先原则，或其工作提炼的 14 个核心方法论中的任何一个时，使用此技能。也响应以下触发词："karpathy 方法"、"karpathy 方式"、"像 karpathy 那样做"、"AK 风格"、"karpathy 原则"，或当用户询问 Karpathy 会如何处理任何编程或 AI 问题时。'
disable-model-invocation: false
user-invocable: true
related_skills:
  - karpathy-agentic-engineering
  - karpathy-llm-simulator
  - karpathy-llm-wiki
  - karpathy-autoresearch
  - karpathy-meta-reflection
---

# Karpathy 方法论 — 14 个核心技能

> 提炼自 Andrej Karpathy 在 X（推特）上最受欢迎的帖子（2023–2026）、他的 LLM Wiki Gist，以及 multica-ai/andrej-karpathy-skills 仓库。
> 来源：https://x.com/karpathy | https://gist.github.com/karpathy/442a6bf555914893e9891c11519de94f

此技能是**主索引**。调用时，要么：
1. 应用与用户当前任务相关的特定子方法论，要么
2. 引导用户从以下 14 个技能中找到合适的一个。

---

## 14 个方法论

| # | 技能名称 | 一句话精髓 |
|---|---------|-----------|
| 1 | `karpathy-agentic-engineering` | 用清晰任务和可验证的成功标准来指挥代理 |
| 2 | `karpathy-llm-wiki` | 让 LLM 维护你的知识库；你只管探索 |
| 3 | `karpathy-llm-simulator` | 让 LLM 模拟专家辩论，而不是给一个答案 |
| 4 | `karpathy-minimalism` | 200 行纯 Python 胜过 50 个 npm 包 |
| 5 | `karpathy-vibe-to-agentic` | Vibe coding 提高下限；代理工程提高上限 |
| 6 | `karpathy-autoresearch` | 代理在 git 分支上循环迭代；你只改提示词 |
| 7 | `karpathy-output-evolution` | 文本 → Markdown → HTML → 渲染；始终要求结构化 |
| 8 | `karpathy-understanding-first` | 可以外包思考，但不能外包理解 |
| 9 | `karpathy-idea-files` | 发布 Gist（抽象+标准），而不是代码 |
| 10 | `karpathy-meta-reflection` | 月度审计：什么在萎缩，什么在爆发 |
| 11 | `karpathy-supply-chain-hygiene` | 每个依赖都是一个攻击面 |
| 12 | `karpathy-education-first` | 让一切都可教；nano 项目优于单体项目 |
| 13 | `karpathy-system-prompt-learning` | 把策略写进系统提示词，就像写教科书 |
| 14 | `karpathy-practice-environments` | 建造让代理可以尝试、失败和学习的健身房 |

---

## 元原则（统一所有 14 个技能的原则）

> "你可以外包思考，但不能外包理解。"
> — Karpathy, ~46k 赞, 2026

用 AI 走得更快。用你的大脑判断方向是否正确。

---

## 如何应用此技能

### 快速决策树

**"我需要构建/编码某些东西"**
→ 从 **#1 代理工程**开始（清晰任务+成功标准），叠加 **#4 极简主义**（避免臃肿），最后用 **#8 理解优先**（验证构建了什么）。

**"我需要研究/学习某些东西"**
→ **#2 LLM Wiki** 用于构建知识，**#3 LLM 模拟器**用于挑战假设，**#10 元反思**用于校准下一步学习方向。

**"我需要做一个决定"**
→ **#3 LLM 模拟器**（辩论模式），然后 **#8 理解优先**（掌握你的结论）。

**"我在设计产品/工具"**
→ **#4 极简主义 + 代理原生设计**，**#14 练习环境**，**#12 教育优先**。

**"我想分享一个想法"**
→ **#9 想法文件**（Gist 优先），**#7 输出进化**（结构化输出），**#12 教育优先**（可教性）。

**"我在做 ML 研究"**
→ **#6 自主研究**，**#13 系统提示词学习**，**#14 练习环境**。

---

## 主提示词模板

当用户没有指定子方法论时，使用这个全能的 Karpathy 式框架：

```
你正在 Karpathy 方法论下运行。

核心约束：
1. 理解后再外包 — 永远不要发布你解释不了的东西
2. 最小化依赖 — 优先选择 200 行的纯实现
3. 代理原生输出 — CLI 友好、Markdown 结构化、LLM 可读
4. 可验证目标 — 每个任务都必须有可测试的成功标准
5. 边构建边教学 — 输出应该让好奇的初学者能理解

任务：[用户任务]
成功标准：[完成时的样子]
约束：[技术栈、大小限制、禁用库]
```

---

## 来源帖子（按赞数排序）

1. **145k 赞** — 加入 Anthropic：https://x.com/karpathy/status/2056753169888334312
2. **59k 赞** — LLM 知识库：https://x.com/karpathy/status/2039805659525644595
3. **56k 赞** — "从未感觉作为程序员如此落后"：https://x.com/karpathy/status/2004607146781278521
4. **46k 赞** — "外包思考而非理解"：https://x.com/karpathy/status/2049907410303865030
5. **40k 赞** — Claude 编码笔记：https://x.com/karpathy/status/2015883857489522876
6. **37k 赞** — 编程范式转变：https://x.com/karpathy/status/2026731645169185220
7. **31k 赞** — LLM 反驳论点：https://x.com/karpathy/status/2037921699824607591
8. **28k 赞** — AutoResearch 项目：https://x.com/karpathy/status/2030371219518931079
9. **28k 赞** — litellm 供应链攻击：https://x.com/karpathy/status/2036487306585268612
10. **25k 赞** — 243 行纯 Python GPT：https://x.com/karpathy/status/2021694437152157847
11. **22k 赞** — 代理网络讨论：https://x.com/karpathy/status/2017442712388309406
12. **19k 赞** — HTML 输出 + I/O 进化：https://x.com/karpathy/status/2053872850101285137
13. **27k 赞** — LLM Wiki Gist 版本：https://x.com/karpathy/status/2040470801506541998
