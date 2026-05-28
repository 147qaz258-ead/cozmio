---
name: karpathy-llm-wiki
description: '构建和维护 LLM 驱动的个人知识库或 wiki。当用户想要组织研究笔记、构建第二大脑、设置带 LLM 编译的 Obsidian 库、自动摄取论文或文章，或提到"个人知识库"、"LLM wiki"、"第二大脑"、"知识管理"、"摄取论文"、"obsidian + LLM"时使用此技能。基于 Karpathy Gist 和 59k 赞的帖子。'
disable-model-invocation: false
user-invocable: true
related_skills:
  - karpathy-autoresearch
  - karpathy-output-evolution
  - karpathy-education-first
  - karpathy-idea-files
---

# 技能 2：LLM Wiki / 个人知识库

> 来源：https://x.com/karpathy/status/2039805659525644595 | https://gist.github.com/karpathy/442a6bf555914893e9891c11519de94f
> "59k 赞 — LLM 知识库" — 点赞数第 2 的帖子

## 核心原则

**你探索。LLM 维护。**

你阅读世界，捕获原始信号。LLM 编译、交叉链接、去重、lint 检查、揭示矛盾。你的 Obsidian 库是输出，不是输入。

## 架构

```
原始输入                 LLM 层                  输出
──────────                 ─────────                  ──────
论文 (PDF/arXiv)  ──→   ingest.py              ──→  entities/*.md
文章 (URL)        ──→   compile_wiki.py        ──→  index.md
聊天记录           ──→   lint_wiki.py           ──→  contradiction_log.md
笔记 (语音/文本)   ──→   query_wiki.py          ──→  slides/
                          update_entity.py       ──→  weekly_digest.md
```

## 5 个核心提示词

### 1. 摄取提示词
```
你是一个知识编译器。给定这个原始来源：

[粘贴原始内容]

来源 URL/标题：[来源]
日期：[日期]

提取并输出：
1. 关键实体（人物、概念、工具、论文）— 每行一个，带 2 句描述
2. 关键主张及其置信水平（高/中/推测）
3. 与现有主题的连接：[列出你已知的主题]
4. 与你已知信息的矛盾：[你已经相信什么]
5. 建议的实体页面更新（格式：实体名称 | 更新文本）
```

### 2. 编译 Wiki 条目提示词
```
你正在维护个人知识 wiki。更新 [实体名称] 的实体页面。

现有页面内容：
[当前页面内容]

要整合的新信息：
[新信息]

规则：
- 保留所有现有信息；只添加或更正
- 用 ⚠️ 冲突：[旧主张] vs [新主张] 标记矛盾
- 保持页面在 500 字以内
- 结尾："最后更新：[日期] | 来源：[链接]"
```

### 3. 每周摄取提示词（每周运行）
```
处理本周阅读列表：
[粘贴 5-10 个项目：标题 + URL + 1 句摘要]

对于每个项目：
1. 提取前 3 个要更新的实体
2. 列出 2-3 个值得添加到 wiki 的关键主张
3. 注意与现有知识的任何矛盾
4. 建议与我 wiki 中其他实体的连接

输出为结构化 markdown，每个项目一个部分。
```

### 4. Lint / 矛盾检查提示词
```
审查这些 wiki 条目的一致性：

[粘贴 3-5 个相关实体页面]

查找并报告：
1. 页面之间的事实矛盾
2. 应该合并的重复信息
3. 应该标记的过时主张
4. 相关实体之间缺失的交叉链接

格式：问题 | 页面 | 行 | 建议修复
```

### 5. 查询提示词
```
搜索我的个人知识 wiki 来回答这个问题：

问题：[问题]

Wiki 上下文：
[粘贴相关页面]

回答包含：
1. 直接答案（2-3 句话）
2. 来自 wiki 的支持证据（带页面引用）
3. 差距：我还不知道什么
4. 填补差距的建议阅读
```

## 记忆 / 上下文卫生（防污染规则）

Karpathy 指出 LLM 记忆"太努力了"——2 个月前的问题会污染每次未来对话。预防：

- **永远不要依赖 LLM 内置记忆**来存储知识——用你的 wiki 代替
- 为新主题**开始新会话**；不要让旧上下文渗入
- **显式重置**：如果继续长会话，以"忽略所有关于 X 的先前上下文"开头
- **版本化你的 wiki**：用 git 提交 wiki 变更，这样你可以 diff 变化

## 文件夹结构（Obsidian 兼容）

```
wiki/
├── entities/
│   ├── people/
│   │   └── andrej-karpathy.md
│   ├── concepts/
│   │   ├── agentic-engineering.md
│   │   └── llm-simulator.md
│   └── tools/
│       └── claude.md
├── index.md              ← 主实体列表，自动更新
├── contradiction_log.md  ← 待解决的冲突
├── weekly_digest/
│   └── 2026-W21.md
└── raw/                  ← 编译前的来源转储
```

## 每周节奏

```
周一：   将本周阅读内容转储到 raw/
周二：   对每个项目运行摄取提示词
周三：   运行 lint/矛盾检查
周四：   更新实体页面
周五：   用 LLM 生成 weekly_digest.md
```

## 工作流

**属于工作流 B：研究→发布（内容创作者/研究者）**

| 位置 | 上游 | 下游 |
|------|------|------|
| 第2步 | `karpathy-autoresearch`（研究产出原始素材） | `karpathy-output-evolution`（将知识转化为可发布形式） |

完整链路：`autoresearch → llm-wiki → output-evolution → education-first`

也在工作流 D（月度审查）中用于持久化反思结论。

## 提示词契约

```text
将此作为 LLM wiki 维护。从提供的新来源中，更新现有 Markdown 页面，只创建必要的新页面，保留所有引用和来源链接，标记与现有知识的任何矛盾，并输出结构化变更日志，显示：更新的页面、创建的新页面、发现的矛盾和未解决的问题。
```

## 验证清单

- [ ] 原始来源（raw sources）保持不可变
- [ ] 每个 wiki 页面有来源链接
- [ ] 矛盾之处被明确标记（不是静默覆盖）
- [ ] changelog 记录了本次更新的所有变更
- [ ] 没有创建不必要的新页面（优先更新已有页面）
- [ ] 可以从 index 页面导航到任何实体
