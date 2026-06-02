# Cozmio Stage 1 修正版目标与验收标准

日期：2026-05-31

状态：取代早先“复盘卡 / 页面锚点 / 状态判断 / Skill 草稿固定字段”版本。

## 0. 一句话目标

Stage 1 要证明：

```text
真实电脑过程 -> 可读世界文件 -> 可压缩上下文 -> 主 Agent 连续对话 -> 可复用 Markdown 能力/画像自然形成
```

不是让代码要求模型填写复盘字段，也不是把状态词写进事件流。

## 1. 核心原则

- 世界只记录事实。
- 上下文只组装事实和可读文本。
- 模型自由合成表达。
- UI 渲染 message stream 和 Markdown。
- 可复用能力保存为 Markdown 文件。
- 个人画像保存为 Markdown 文件。
- 代码不解析这些 Markdown 的业务语义。

## 2. 生物学类比

这是设计隐喻，不是代码字段。

### 2.1 感觉输入

对应：
- screen_memory
- fact_stream
- window metadata
- OCR
- tool result

产物：

```text
world/current.md
world/days/YYYY-MM-DD.md
world/sessions/<session-id>.jsonl
world/sessions/<session-id>.md
```

### 2.2 海马体：短期情景记忆

对应最近会话和上下文。

产物：

```text
agents/main/<session-id>.jsonl
memory/session/<session-id>.md
```

作用：
- 支持连续追问。
- 支持短期上下文恢复。
- 支持压缩前的可追溯情景。

### 2.3 睡眠/梦境：离线压缩

对应 daily/context compaction。

产物：

```text
memory/compact/<session-id>/<compact-id>.summary.md
memory/daily/YYYY-MM-DD.summary.md
```

作用：
- 把旧上下文压成继续工作所需的文本。
- 把长时间使用痕迹变成 Agent 可读摘要。
- 保留 source_refs，不把模型判断写成事实。

### 2.4 皮层：长期技能与个人画像

对应长期可复用经验。

产物：

```text
memory/skills/<name>.md
memory/profile.md
memory/project/*.md
```

作用：
- 保存用户确认后仍有价值的 Markdown。
- 让 Agent 未来通过 read/grep/glob 重新读到。
- 形成单文件个人画像，但画像是可编辑文本，不是代码字段。

## 3. Stage 1 不做什么

- 不做固定复盘卡 schema。
- 不做页面锚点 schema。
- 不做状态判断 enum。
- 不做 session_search / skill_search 业务工具。
- 不做主动弹窗主循环。
- 不恢复 shadow / decision queue / task proposal。
- 不做高风险自动执行。
- 不自动把模型输出写成长期事实。

## 4. Stage 1 做什么

### 4.1 世界文件

让最近电脑过程稳定落成 Markdown/JSONL，能被通用工具读取。

验收：
- `world/sessions/*.md` fresh。
- `grep` 能搜到窗口标题、OCR 原文、文件名。
- 不含 forbidden semantic fields。

### 4.2 上下文构建

让聊天请求带上可读 context bundle。

验收：
- bundle 包含用户问题、短期聊天历史、世界文件路径、可用工具。
- bundle 不含业务字段协议。

### 4.3 压缩

长上下文触发 compact summary。

验收：
- 生成 `memory/compact/**/*.summary.md`。
- 下一轮对话能引用 summary。
- transcript 有 compact boundary。

### 4.4 子 Agent / Task 隔离

主 Agent 能按需委派长搜索或长任务。

验收：
- 子 Agent transcript 独立。
- 主 history 只收子 Agent 最终结果或输出路径。
- UI 显示子 Agent 运行状态。

### 4.5 Markdown Skill

用户确认后保存可复用 Markdown。

验收：
- `%LOCALAPPDATA%\cozmio\memory\skills\*.md` fresh。
- 后续对话能通过通用工具读到。
- 不解析 Skill 字段。

### 4.6 Markdown 个人画像

长期反复出现的偏好、工作方式、项目背景进入可编辑 Markdown。

验收：
- `%LOCALAPPDATA%\cozmio\memory\profile.md` fresh。
- 文件包含来源引用。
- 用户能编辑或删除。
- Agent 后续能通过通用工具读到。

## 5. 阶段性成功标准

10 个真实或半真实使用片段中：

- 7 次对话能基于世界文件说出有证据支持的自然语言回答。
- 5 次连续追问不丢上下文。
- 3 次触发 compact summary 后仍能继续工作。
- 2 个 Markdown skill 被用户保存。
- 1 个 Markdown skill 在后续对话中被通用工具读到。
- 1 个 `memory/profile.md` 被生成、编辑或删除。

## 6. 阶段性失败标准

- UI 仍然只显示工具调用，没有最终自然语言回答。
- 世界文件存在，但 Agent 不会用 read/grep/glob 查它。
- 压缩文件生成后，后续对话完全没有使用。
- 代码出现固定复盘/状态/页面锚点字段协议。
- 用户无法编辑或删除长期画像。

## 7. 开发顺序

1. Gate-0 字段化协议扫描。
2. world/session Markdown。
3. context bundle builder。
4. context compact summary。
5. message stream UI。
6. subagent/task runtime。
7. Markdown skill。
8. Markdown profile。
9. legacy mechanical extraction。
10. stage1 bench。

## 8. 最终定义

Cozmio Stage 1 不是“字段化复盘系统”。

它是：

```text
本地世界事实 + 人脑式上下文压缩 + 通用 Agent 工具 + 可编辑长期 Markdown 记忆
```

它的价值来自 Agent 自己读世界、压缩世界、解释世界，再把反复出现的经验变成用户可编辑的长期能力。
