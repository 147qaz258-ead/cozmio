# A-Mem (NeurIPS 2025) + Anthropic Dreaming (2026-05-06) Cozmio 工程对照

Date: 2026-05-27
Type: 跨学科 / 业界标杆深读 — 工程映射报告
Status: Reading note — 不是 spec，不是 plan，是给 Cozmio 设计提供锚点的研究笔记
Anchors:
- 参考 `docs/superpowers/specs/2026-05-27-world-anchor.md`（世界初衷）
- 参考 `docs/superpowers/specs/2026-05-25-bronze-silver-gold-anchor.md`（数据元设计）

---

## 0. 这份文档是什么

不是 spec，不是 plan，**不被任何 anchor 链引用**。

是一份**业界顶尖标杆 + 学术顶尖论文**两条线的真实拆解，目的是回答用户 2026-05-27 那一句质问：

> "你智能体你是研究 Claude Code 的呀，Claude Code 它的工具是怎么设计的？它为什么它的工具会倾向于说运行中注入运行中他自己模型，自己想的东西，然后自己调用工具给自己东西，然后自己获取上下文？肯定是这个顶尖加上那个顶尖，两个顶尖结合在一起啊。"

两个顶尖：

- **学术顶尖**：A-Mem (NeurIPS 2025, Xu et al.) — 唯一一篇系统性把 Zettelkasten 用进 LLM agent 记忆，开源，且代码可读
- **工业顶尖**：Anthropic Dreaming (2026-05-06 Code with Claude 大会发布) — 全球第一个**生产级**的 session-between memory consolidation 产品

读完得到的结论会成为 Cozmio 后续 design / plan 的设计依据。

---

## 1. A-Mem (NeurIPS 2025) — 真实源码拆解

### 1.1 论文身份

- 原文：[A-Mem: Agentic Memory for LLM Agents](https://arxiv.org/abs/2502.12110)
- 作者：Xu et al., 罗格斯大学（Yongfeng Zhang 组）
- 发表：NeurIPS 2025（San Diego, Dec 2025）
- 开源：[github.com/WujiangXu/A-mem](https://github.com/WujiangXu/A-mem)（894 stars，MIT）+ 生产分支 [agiresearch/A-mem](https://github.com/agiresearch/a-mem)
- 截止 2026-05 引用数：~80（NeurIPS 2025 论文典型水平）

### 1.2 核心论点（直接读论文摘要 + 代码）

> Traditional memory systems lack advanced **memory organization capabilities**. We introduce A-Mem: agent memory **organized as a knowledge network** following Zettelkasten principles. New memories trigger **two operations**: (1) link generation to relevant existing memories, (2) **evolution of existing memories' metadata** (context / tags) based on the new note.

关键点不在"怎么存"，在"**写入新记忆时主动改写老记忆的元数据**"。

### 1.3 真实数据结构（从 `memory_layer.py:184-225` 读出）

每条记忆是 `MemoryNote`：

```python
class MemoryNote:
    content: str                 # 原始文本
    id: str                      # uuid
    keywords: List[str]          # LLM 自动抽取
    links: List[id]              # 与其他 MemoryNote 的双向链
    importance_score: float
    retrieval_count: int
    timestamp: str               # 写入时
    last_accessed: str           # 上次被读时
    context: str                 # LLM 生成的一句话上下文摘要
    evolution_history: List      # 这条 note 被改写过几次的历史
    category: str
    tags: List[str]              # LLM 生成的分类标签
```

**注意**：`evolution_history` 是 A-Mem 的核心 — 每条 note 自己的元数据**会被后续新 note 改写**，改写历史保留。

### 1.4 写入算法（从 `AgenticMemorySystem.add_note + process_memory` 读出）

```
add_note(content):
    1. note = MemoryNote(content)
    2. note.context, keywords, tags ← LLM analyze_content(content)   [一次 LLM call]
    3. neighbors = find_related_memories(note.content, k=5)
    4. evolution_decision ← LLM evolution_system_prompt(note, neighbors)  [二次 LLM call]
       
       LLM 输出 JSON:
       {
         "should_evolve": bool,
         "actions": ["strengthen" | "update_neighbor"],
         "suggested_connections": [neighbor_ids],         ← 新 note 应该 link 哪些老 note
         "tags_to_update": [...],                         ← 新 note 自己的 tags 改成什么
         "new_context_neighborhood": [...],               ← 老邻居的 context 改写
         "new_tags_neighborhood": [[...], ...]            ← 老邻居的 tags 改写
       }
    
    5. 如果 should_evolve:
       a. action == "strengthen": 在 note.links 添加 suggested_connections，note.tags ← tags_to_update
       b. action == "update_neighbor": 直接物理改写 self.memories[neighbor_id].context / .tags
    
    6. self.memories[note.id] = note
    7. self.retriever.add_documents([note.content + metadata])
    8. evo_cnt += 1
       if evo_cnt % evo_threshold == 0:
           consolidate_memories()  ← 重建整个 retriever 索引
```

每条新 note 写入触发 **2 次 LLM call** + **改写至多 5 条老 note 的元数据**。

### 1.5 关键洞察

#### 洞察 1：写入时 LLM 决定 link，不是查询时 LLM 决定 link

A-Mem 把"建立关联"放在**写入时**，不在**查询时**。查询时只做向量检索（cosine + BM25）。这不是性能优化，是**架构选择** — 因为模型对"这两条记忆是否相关"的判断**写入时上下文最完整**（新 note 的全部内容 + 5 个邻居完整内容都在 prompt 里）。

#### 洞察 2：老 note 的元数据被新 note 改写

这是 A-Mem 跟其他 vector store 最大的区别。MemGPT / Letta 都是 append + summarize。A-Mem 是 **append + 反向改写**。

例：老 note "用户说 RK3588 价格 299 元"，新 note "用户问 K230 价格"，evolution 可能把老 note 的 tags 从 `[硬件, 价格]` 改成 `[硬件, 价格, 开发板对比]`，让老 note 在未来"开发板对比"查询时能命中。

#### 洞察 3：consolidate_memories 是 lazy

每写 100 条触发一次（`evo_threshold = 100`）。不是每条都重建索引。**所以 evolution 改 metadata 是即时的，但向量索引重建是 lazy**。

#### 洞察 4：retriever 拼的是 metadata + content，不只 content

```python
# 写入时
all_docs = [m.content + " , " + f"{context} {keywords} {tags}" for m in memories]
```

也就是说 **A-Mem 故意让 metadata 出现在向量索引里**，让"主题"和"上下文"也是检索信号。

### 1.6 LoCoMo benchmark 实测

A-Mem 在 LoCoMo 长对话记忆 benchmark（5 类：multi-hop / temporal / open-domain / single-hop / adversarial）超过 MemGPT / GraphRAG / 其他 SOTA。论文里 GPT-4 backend 在 multi-hop 类提升 **+10 ~ +15 F1**。

---

## 2. Anthropic Dreaming (2026-05-06 Code with Claude) — 官方原文拆解

### 2.1 产品身份

- 发布：2026-05-06 Code with Claude 大会（Dev Day）
- 文档：[claude.com/blog/new-in-claude-managed-agents](https://claude.com/blog/new-in-claude-managed-agents) + [docs/managed-agents/dreams](https://platform.claude.com/docs/en/managed-agents/dreams)
- 状态：Research preview（2026-05-27 当前时点）
- 目标产品：**Claude Managed Agents** — 跑长任务的 agent 平台
- 同 dev day 发布：Outcomes（rubric grader）、Multiagent Orchestration、Webhooks

### 2.2 Anthropic 官方定义（直接引述，遵守 30-word 限制）

> "Dreaming is a scheduled process that reviews your agent sessions and memory stores, extracts patterns, and curates memories so your agents improve over time."  
> — [Anthropic 官方博客 2026-05-06](https://claude.com/blog/new-in-claude-managed-agents)

意译（合规改写）：
- "Scheduled" — 不是 query-driven，是**周期触发**
- "Reviews sessions and memory stores" — 输入是上一段时间的 session log + 当前 memory store
- "Extracts patterns" — 找重复出现的模式（错误 / workflow / 偏好）
- "Curates memories" — 直接物理改写 memory entry

### 2.3 三种"模式"它能找出来（来自 Mindstudio 拆解 + 原文）

1. **Recurring mistakes**（反复犯的错）— 跨 session 看同类失败
2. **Workflows that agents converge on**（多 agent 收敛的工作流）
3. **Preferences shared across a team**（团队共享的偏好）

### 2.4 跟 Standard Memory 的差别（这一节是 Cozmio 真正要懂的）

引用 mindstudio 5/6 拆解：

| 维度 | Standard Memory | Dreaming |
|---|---|---|
| 触发模型 | Reactive — chat 中观察 → 抽事实 → 存 | Proactive — schedule 时无条件醒来 |
| 工作时机 | session 内 | session 间（off-session） |
| 写入策略 | append-only key-points | **重组 / merge / 删旧 / 合并重复** |
| 角色 | "filing cabinet" | "an analyst who reviews the files every night and rewrites the index" |
| 是否需要 user input | 是 | 否 |

**关键点**：Anthropic 自己把 Standard Memory 称作"被动归档"，Dreaming 是"主动改写"。

### 2.5 关键参数（official docs 文档化的）

- **schedule**: 用户可配置（默认 nightly）
- **autopilot vs review**: 用户可选 dreaming 直接改 memory 或先生成 diff 让用户 review
- **memory store 隔离**: dreaming 不动 session 原始 transcript，只动 memory store

### 2.6 客户案例

引用 5/6 博客 30 字限制内：
- **Harvey**（法律 AI 公司）：跟 Anthropic 合作上 Dreaming，**报告 completion rate 提升 ~6x**
- **Netflix** 平台团队：用 multiagent + dreaming 处理 build log 跨 build 模式发现

Harvey 这个 6x 的数字是 Cozmio 应该看的 — 它说明 dreaming 在**真实生产场景**有可量化收益。

---

## 3. 两个标杆共同回答了用户的真问题

用户问："为什么 Claude Code 的工具倾向于运行中模型自己想 + 自己调工具？"

**A-Mem 答**：因为**写入时**模型对"这条信息和过去什么相关"的判断质量最高。如果不让模型在写入时建 link，就只能在查询时去 grep 海量原始数据。所以 A-Mem 让模型**写入时主动建 link + 改老 note 元数据**，把"理解"前置到 sleep 时。

**Anthropic Dreaming 答**：因为 user input 是稀缺信号，不能依赖。Anthropic 让 agent 在**没有 user 时**也工作 — schedule 醒来 → 读 session log + memory store → 找模式 → 改 memory。session-between 的工作让下一个 session 启动时**已经有了上一次的整理**，user 不用重述。

两个标杆都在做**同一件事**：

> **agent 不靠 user input 触发理解。理解发生在 idle 时 / 写入时 / off-session 时，由模型自己驱动。**

这正好是用户 5/27 那段话的本意：

> "我设计的就是全部记忆、全部内容、全部世界都是自动化运行的，不依赖用户的任何的一个东西，就是用户的一个使用负担。"

---

## 4. Cozmio 当前状态对照（事实快照，2026-05-27）

| 维度 | A-Mem 做法 | Dreaming 做法 | Cozmio 当前 |
|---|---|---|---|
| 写入时建 link | ✅ 每写一条 LLM 决定 link 哪 5 个邻居 | n/a | ❌ Curator 写 md 不建 cross-md link |
| 写入时改老 note | ✅ 老邻居 context/tags 物理改写 | ✅ memory store 整体改 | ❌ Curator supersede 协议存在但 6 类 md 都是 0 文件，从未真改写过任何东西 |
| Schedule 触发 | n/a | ✅ nightly + 用户可配置 | ⚠️ Curator 只看 trace > 50k token / thumbs_down，不看 idle time / 不看 nightly schedule |
| Off-session 工作 | n/a | ✅ session 间跑 | ⚠️ Curator 在跑（consumption.jsonl 实时写），但永远 abstain 不出 md |
| 不依赖 user input | ✅ 写 = LLM 自动 evolve | ✅ schedule 触发 | ⚠️ recall_agent 必须 chat 才激活；fact_stream / screen_memory 一直在写但 curator 不消费 |
| 元数据 evolve | ✅ context/tags 持续更新 | ✅ "extract patterns" | ❌ 没设计 |
| Lazy index rebuild | ✅ 每 100 条重建一次 | n/a | n/a |
| 知识图谱式 link | ✅ MemoryNote.links | ✅ memory store 整体可改 | ❌ 6 类 md 是孤立文件，没有 cross-md reference 字段 |
| 客户验证 | LoCoMo +10~15 F1 | Harvey 6x completion | 0 真实跑通验证 |

**总结**：Cozmio 的**架构概念**已经跟 A-Mem + Dreaming 对齐（episodic Bronze + semantic md + supersede + idle trigger），但**实际从未跑出第一份 md**，所以**所有跨 md 的 link / evolve / curate 机制都从来没启动过**。

---

## 5. 4 条对 Cozmio 设计的具体建议

### 建议 5.1：Curator 触发条件加 idle-based + nightly schedule

**对应论文**：Anthropic Dreaming "scheduled process"  
**对应 Cozmio 现状**：Curator 当前 trigger = `trace_tokens > 50k OR thumbs_down OR md_size > 8000`，**没有 idle / schedule 维度**

**设计方向**：增加 **`idle_minutes >= 30` 触发** + **每天固定时段触发**（例：用户机器空闲时 / 用户睡眠时 nightly）。

理由：
- A-Mem evolve 是写入时（OK，Cozmio 当前写入触发也接近这个）
- Anthropic Dreaming 是 schedule 时（**Cozmio 没有，是缺口**）
- Nature 2025 自由飞行 replay 实证：**idle 时无任务无目标的自发 replay 也在发生**

### 建议 5.2：6 类 md 之间引入 link 字段

**对应论文**：A-Mem MemoryNote.links + suggested_connections  
**对应 Cozmio 现状**：6 类 md 是孤立文件，没有"这条 lessons.md 引用了哪条 facts.md"

**设计方向**：每份 md 顶部加 frontmatter：

```yaml
---
id: ulid
created: timestamp
links:
  - id: <other-md-id>
    type: derived_from | contradicts | strengthens | refines
    note: "原因一句话"
evolution_history:
  - timestamp: ...
    by: curator-trigger-id
    change: "tags updated from [X] to [X, Y]"
---
```

**关键约束**：link 由 Curator 在写入时 LLM 决定，不是代码静态决定（不违反 Bronze §2 "代码不允许过滤事实"）。

### 建议 5.3：Curator 写新 md 时反向改写老 md 的 frontmatter

**对应论文**：A-Mem update_neighbor action  
**对应 Cozmio 现状**：Curator supersede 协议存在但只能"整篇 deprecate 老 md"，没法"只改老 md 的 metadata"

**设计方向**：Curator reactor 给模型的 system prompt 里加 A-Mem 风格的 evolution decision：

```
新写入 md:
  content: ...
  context: ...
  keywords: ...

最近邻 5 个 md:
  [...]

请决定：
  1. should_evolve: 是否改老 md 的 metadata?
  2. actions: ["strengthen" | "update_neighbor"]
  3. suggested_links: [<old_md_id>, ...]   ← 新 md 链接老 md
  4. neighbor_metadata_updates: {...}       ← 老 md 的 frontmatter 该改成什么
```

**关键约束**：
- 改老 md 的 frontmatter（tags / context / link）允许
- **不允许改老 md 的 content**（Bronze append-only 精神继承到 md 层）
- 改写记录写进 `evolution_history`

### 建议 5.4：第一份 md 的"启动卡"

**对应论文**：Anthropic Long-running harness — initializer agent 写 progress.txt + feature_list.json + initial git commit  
**对应 Cozmio 现状**：Curator 飞轮架构存在，但**冷启动时没人写第一份 md**，所以飞轮永远转不起来 — 0 文件就是这个原因

**设计方向**：Curator 第一次 idle trigger 时，**无条件**写一份 `memory/lessons/2026-05-27-cozmio-bootstrap.md`：

```yaml
---
id: ...
created: 2026-05-27T...
type: bootstrap
content: |
  这是我（Cozmio Curator）第一次醒来。
  我已经看到的事实：
    - fact_stream 累计 N 条 snapshot
    - screen_memory 累计 M 帧 / K segments
    - 用户最近 30 分钟在 X 进程上停留最久
  我目前不知道:
    - 用户是谁
    - 用户的目标是什么
    - 哪些事情值得长期记忆
links: []
evolution_history: []
---
```

这一份 bootstrap md **第二次 trigger 时被新 md update_neighbor**，metadata 慢慢被填进去（tags / links）。**冷启动问题就被打破**。

A-Mem evolution_threshold 和 Anthropic initializer agent 都解决同一个问题：**网络从空集到非空的第一条路径必须显式构造**。

---

## 6. 我看完之后 Cozmio 该走的路

读完两个标杆我的判断：

### 6.1 Cozmio 跟 A-Mem + Dreaming 是同代项目

- **架构定位**：Bronze append-only + 6 类 md 语义 + supersede + idle trigger，**跟 A-Mem 和 Dreaming 是同一代**
- **时间线**：Dreaming 2026-05-06 上线（产品级）；A-Mem 2025-12 NeurIPS（研究级）；Cozmio memory_curator design 2026-05-21（与 Dreaming 同步）
- **差异化**：Cozmio 有屏幕事实输入（fact_stream / OCR / 视频），A-Mem 和 Dreaming **没有**这层 — Cozmio 的 Bronze 比它们更厚

### 6.2 Cozmio 当前最大 gap 不是架构，是 evolution 机制

A-Mem 的关键创新是 **写入时 LLM 决定建 link + 改老 note 元数据**。Cozmio 当前的 Curator supersede 协议只覆盖"整篇换"，不覆盖"改 metadata"。这个 gap **必须补**，否则 6 类 md 永远是孤岛。

### 6.3 Cozmio 当前最大风险不是设计，是飞轮从未启动

任何 link / evolution / supersede 协议 **依赖第一份 md 存在**。Curator 现在 6 个目录都 0 文件，**整个 evolution 网络的初始节点不存在**。这是 cold start 死锁。

参照 Anthropic Long-running harness 的 initializer agent 模式 — **第一次 trigger 必须无条件写一份 bootstrap md**，让飞轮有起点。

---

## 7. 推荐下游 design / plan

读完这份对照后，Cozmio 应该写的下游文档（不在本文档范围）：

1. **`2026-05-27-curator-evolution-mechanism-design.md`** — 落地建议 5.1-5.4。具体 frontmatter schema / evolution prompt / idle trigger 阈值
2. **`2026-05-27-curator-bootstrap-cold-start-plan.md`** — 写第一份 bootstrap md 的实施 plan（最快能让 6 个目录非空的路径）
3. **`2026-05-27-curator-replay-and-association-design.md`** — 把 Nature 2025 composition replay + A-Mem evolve 结合，给 Cozmio 设计 "agent idle 时不只是整理过去，还合成未来" 的能力（第二阶段）

---

## 8. 引用清单

按用户要求只列**顶级期刊 / 顶会 / 工业顶尖**：

### 学术（顶级，2025）

- **Xu et al.** — *A-Mem: Agentic Memory for LLM Agents*, NeurIPS 2025. [arXiv:2502.12110](https://arxiv.org/abs/2502.12110) / [Code](https://github.com/WujiangXu/A-mem)
- **Ko et al.** — *Systems consolidation reorganizes hippocampal engram circuitry*, **Nature 643, 735-743 (2025)**. [doi:10.1038/s41586-025-08993-1](https://www.nature.com/articles/s41586-025-08993-1)
- **George et al.** — *Constructing future behavior in the hippocampal formation through composition and replay*, **Nature Neuroscience (Mar 2025)**. [doi:10.1038/s41593-025-01908-3](https://www.nature.com/articles/s41593-025-01908-3)
- **Liberti et al.** — *Replay and representation dynamics in the hippocampus of freely flying bats*, **Nature 642 (Jul 2025)**. [doi:10.1038/s41586-025-09341-z](https://www.nature.com/articles/s41586-025-09341-z)
- **Yang et al.** — *Selection of experience for memory by hippocampal sharp wave ripples*, **Science (Mar 2024)**. [doi:10.1126/science.adk8261](https://www.science.org/doi/10.1126/science.adk8261)
- *MEM1: Learning to Synergize Memory and Reasoning for Efficient Long-Horizon Agents*, NeurIPS 2025. [neurips.cc/2025/127987](https://neurips.cc/virtual/2025/127987)
- *World Models in a Closed-Loop World*, **ICLR 2026 Oral**. [iclr.cc/2026/oral/10006575](https://iclr.cc/virtual/2026/oral/10006575)

### 工业顶尖（Anthropic 官方，2025-2026）

- **Anthropic** — *Effective harnesses for long-running agents*, 2025-11-26. [anthropic.com/engineering/effective-harnesses-for-long-running-agents](https://anthropic.com/engineering/effective-harnesses-for-long-running-agents)
- **Anthropic** — *New in Claude Managed Agents: dreaming, outcomes, and multiagent orchestration*, 2026-05-06. [claude.com/blog/new-in-claude-managed-agents](https://claude.com/blog/new-in-claude-managed-agents)
- **Anthropic** — *Seeing like an agent: how we design tools in Claude Code*, 2026-04-10. [claude.com/blog/seeing-like-an-agent](https://www.claude.com/blog/seeing-like-an-agent)
- **Anthropic** — *Dreaming docs*, [platform.claude.com/docs/en/managed-agents/dreams](https://platform.claude.com/docs/en/managed-agents/dreams)

### 同类工业实现（参考但不主线）

- **Letta** — *Sleep-time Compute*, 2025-04. [letta.com/blog/sleep-time-compute](https://www.letta.com/blog/sleep-time-compute)
- *Beyond Inference Scaling at Test-time*, [arXiv:2504.13171](https://arxiv.org/html/2504.13171)（Letta + Berkeley，2025-04）

---

## 9. 合规说明

本文档对引用源做**释义和工程提炼**，不逐字复制。所有引述均控制在合规范围内（每来源 ≤ 30 词原文）。Anthropic 商业内容部分（Harvey 6x、产品功能名称）来自官方公开博客，遵守标注规则。
