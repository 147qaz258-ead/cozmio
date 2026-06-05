# Founder Insights - 创始人认知捕获

这个目录存储通过 `founder-insight-capture` skill 捕获的认知变化。

## 目录结构

```
docs/insights/
├── README.md                           # 本文件
├── YYYY-MM-DD-insight-[slug].md        # 完整的 insight 记录（内部版）
├── reality-checks/                     # Reality Check 日志
│   └── YYYY-MM-DD.md
└── public/                             # 可公开的 Think in Public 素材
    └── [slug].md
```

## 文件命名规范

### Insight 文件
- 格式：`YYYY-MM-DD-insight-[slug].md`
- 例子：`2026-06-06-insight-from-capability-to-feedback-loop.md`
- slug 规则：全小写，单词用 `-` 连接，不超过 5 个单词

### Reality Check 文件
- 格式：`reality-checks/YYYY-MM-DD.md`
- 按日期归档，一天可以有多次 Reality Check

### 公开素材文件
- 格式：`public/[slug].md`
- 只包含值得公开的内容
- 去除商业敏感信息和个人隐私

## 使用 founder-insight-capture Skill

### 第一次使用

```
"激活 founder-insight-capture skill，帮我做第一次 Reality Check"
```

### 记录认知变化

当你发现自己的判断发生变化时：

```
"我最近发现 [新认知]，这和我之前认为的 [旧认知] 不同，帮我记录这个洞察"
```

### 主动检查现实锚点

当你连续几天在做架构/设计/研究时：

```
"帮我做个 Reality Check，看看我是不是在逃避用户验证"
```

## 质量标准

✅ **值得记录的**：
- 有明确的"原来 → 现在"对比
- 有触发事件（用户反馈/自己使用/数据观察）
- 会改变产品决策或优先级
- 通过 Reality Check（有用户现实锚点）

❌ **不值得记录的**：
- 流水账（"今天完成了XX"）
- 无对比（"我觉得XX很重要"）
- 无影响（"这个想法很有启发"但不改变任何决策）
- 逃避模式（0 用户却在讨论架构）

## 成功标志

这个目录成功的标志**不是**文件数量多，而是：

1. 每月有 > 30% 的认知被 Reality Check 拦截（说明在防止自嗨）
2. 每个 insight 都有下一步验证计划
3. 6 个月后回看，> 60% 的记录仍然有价值
4. 用户数增长速度 > insight 记录增长速度

## 最重要的提醒

**认知不值钱，用户反馈值钱。**

如果这个目录下的文件越来越多，但用户数还是 0，那说明你正在用"记录认知"逃避"获取反馈"。

---

_创建于 2026-06-06_
