---
name: karpathy-minimalism
description: '将 Karpathy 式的极简主义和反依赖原则应用于代码和系统设计。当用户想要减少依赖、避免供应链风险、用纯 Python 或最小代码重写某些东西、审计项目的臃肿、设计代理原生 CLI 工具，或说"太多依赖"、"最小化依赖"、"纯 python"、"yoink 这个"、"vibe code 这个"、"无框架"、"代理原生设计"时使用此技能。基于 28k 赞的 litellm 攻击帖子和 25k 赞的 243 行 GPT 帖子。'
disable-model-invocation: false
user-invocable: true
related_skills:
  - karpathy-agentic-engineering
  - karpathy-supply-chain-hygiene
  - karpathy-vibe-to-agentic
  - karpathy-education-first
---

# 技能 4：极简主义 + 代理原生设计

> 来源：https://x.com/karpathy/status/2036487306585268612 | https://x.com/karpathy/status/2021694437152157847
> litellm 供应链攻击（~28k 赞）| 243 行纯 Python GPT（~25k 赞）

## 核心原则

**每个依赖都是负债。每个你不理解的抽象都是风险。**

Karpathy 的规则：如果你能用 200 行纯 Python 实现核心——就做。不要为了获得 3 个函数而安装一个会拉入 47 个传递依赖的包。

并且：设计一切让 LLM 代理可以无摩擦使用——CLI 优先、markdown 结构化、零魔法。

## 极简主义决策树

在 `pip install` 或 `npm install` 任何东西之前：

```
Q1：我能用 < 300 行实现核心功能吗？
    → 是：写它。粘贴到下面作为参考。
    → 否：继续到 Q2

Q2：这个包有 < 5 个传递依赖吗？
    → 是：可以使用，但固定版本
    → 否：继续到 Q3

Q3：这是知名的、经过审计的包（requests、numpy 等）吗？
    → 是：使用它，但仍然固定版本
    → 否：停止。要么找更简单的替代方案，要么自己实现。
```

## 依赖审计提示词

在向项目添加任何东西之前运行：

```
审计这个依赖的供应链风险：

包：[包名] v[版本]

1. 列出所有传递依赖（不只是直接依赖）
2. 检查最近的安全公告
3. 识别任何由单人维护且 GitHub 星数 < 100 的依赖
4. 检查包在导入时是否进行网络调用
5. 检查安装脚本是否运行任意代码（setup.py、postinstall 钩子）

风险评分：低 / 中 / 高
建议：使用 / 避免 / 自己实现
```

## "Yoink" 模式（Karpathy 的术语）

不要安装包，复制你需要的特定函数：

```
给定这个包：[包 URL 或粘贴代码]

只提取我需要的函数用于：[具体用例]

要求：
- 纯 Python（仅 stdlib，除 builtins + [允许的 stdlib] 外无导入）
- 低于 [N] 行
- 添加注释："# yoinked from [来源] on [日期]"
- 包含解释其功能的文档字符串

我需要：[具体函数名或描述]
```

## 代理原生设计原则

让一切对 LLM 代理可读：

| ❌ 代理敌对 | ✅ 代理原生 |
|------------|------------|
| 仅 GUI 工具 | 带清晰标志的 CLI |
| 带魔法键的 JSON 配置 | 带注释的 YAML 或 Markdown 配置 |
| 单体函数 | 小的、命名的、单一用途的函数 |
| 错误："出了点问题" | 错误："步骤 3 失败：期望 X，得到 Y。尝试：[建议]" |
| 到处是相对路径 | 显式绝对路径 |
| 有状态副作用 | 带显式 IO 的纯函数 |

## 最小实现模板

当 "yoinking" 或从头实现时：

```python
#!/usr/bin/env python3
"""
[函数名] — 最小实现
yoinked/inspired from: [来源]
date: [日期]
dependencies: none (stdlib only)

Usage:
    python3 [filename].py [args]
    
Or import:
    from [filename] import [function]
"""

# ---- core implementation ---- (~100 lines max for core logic)

def [function](input):
    """
    [一句话描述]
    
    Args:
        input: [类型和描述]
    Returns:
        [类型和描述]
    """
    # implementation
    pass


# ---- CLI entry point ----
if __name__ == "__main__":
    import sys
    if len(sys.argv) < 2:
        print("Usage: python3 [filename].py [input]")
        sys.exit(1)
    result = [function](sys.argv[1])
    print(result)
```

## 243 行 GPT 的教训

Karpathy 用 243 行纯 Python 实现了完整的 GPT 训练+推理，以证明一个观点：理解核心比使用抽象版本更重要。

**将此应用于你经常使用的任何工具：**

```
从头实现 [工具/概念] 的最小版本。

要求：
- 纯 Python，仅 stdlib
- 低于 300 行
- 必须演示核心算法（不只是包装 API）
- 包含解释每步为什么有效的内联注释

这是为了学习，不是生产。
从最简单的可运行版本开始。
```

## 安全卫生清单

```markdown
添加任何依赖之前：
- [ ] 检查了 PyPI/npm 的最近安全公告
- [ ] 验证维护者活跃（最后提交 < 6 个月）
- [ ] 审查了安装脚本（setup.py、package.json scripts）
- [ ] 固定精确版本：package==1.2.3（不是 ~=1.2）
- [ ] 检查了传递依赖数量（pip show --files 或 npm ls --all）
- [ ] 考虑过：我们能用 < 200 行实现这个吗？

对于现有项目：
- [ ] 运行：pip-audit 或 npm audit
- [ ] 检查不在 requirements.txt 中的包（pip freeze vs requirements diff）
- [ ] 验证没有包在导入时进行网络调用
```

## 工作流

**属于工作流 A：从想法到上线（第3步）**

| 位置 | 上游 | 下游 |
|------|------|------|
| 第3步（瘦身） | karpathy-agentic-engineering（实现后） | karpathy-supply-chain-hygiene（安全审查） |

完整链路：idea-files → agentic-engineering → minimalism → supply-chain-hygiene → vibe-to-agentic

## 提示词契约

```text
审计这个项目/代码的依赖极简主义：<粘贴代码或描述>。对于每个依赖：1) 是否需要？它提供什么具体功能？2) 能用 < 200 行 stdlib 代码替换吗？3) 它拉入多少传递依赖？4) 风险评分（低/中/高）。然后产出最小化版本计划：保留什么、yoink 什么、重写什么。输出依赖预算：最多 N 个包，每个都有理由。
```

## 验证清单

- [ ] 每个依赖都有存在理由（不是「方便」）
- [ ] 能用 < 200 行实现的已标记为「可 yoink」
- [ ] transitive dependency 总数在预算内
- [ ] 核心逻辑不依赖任何可能被删的包
- [ ] Agent 可以在只有 stdlib 的环境里跑核心功能
- [ ] CLI 入口简单明了（不需要额外工具就能用）
