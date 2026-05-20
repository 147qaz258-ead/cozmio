# Agent Memory Practices And Cozmio Direction Research

Date: 2026-05-18
Purpose: 研究别人如何做 agent 长期记忆、上下文文件、后台整理和人类大脑式认知层，并转化为 Cozmio 的产品和架构方向。
Status: Research note. Extends `docs/superpowers/research/2026-05-11-agent-closed-loop-practices.md` and `docs/superpowers/specs/2026-05-07-agent-self-maintained-memory-flywheel-design.md`.

## 0. 结论先行

“长期记忆”这个词确实容易唬人。落到工程上，很多系统本质上就是：

1. 一个或多个可读文件，作为 always-loaded / high-priority context。
2. 一个可检索索引，负责从大量历史里找少量相关片段。
3. 一个后台整理流程，把 raw events 压缩成 episode / reflection / procedure。
4. 一个上下文编译器，每次调用模型前决定哪些内容进入 prompt。

所以关键不是“有没有长期记忆”，而是这四个问题：

1. **Load contract**: 哪些内容永远加载？多大？优先级如何？
2. **Recall contract**: 哪些内容按需检索？为什么被选中？来源是什么？
3. **Promotion contract**: 一条观察什么时候能升级成稳定记忆？
4. **Invalidation contract**: 旧记忆什么时候被覆盖、降级、过期、拒绝？

对 Cozmio 最重要的结论：

> Cozmio 不应该把长期记忆讲成玄学能力。它应该做成一个本地、可读、可审计、可被多个 agent 调用的个人上下文层。

也就是说，Cozmio 的护城河不是“我也有 memory”，而是：

- 它能观察真实工作环境。
- 它能把屏幕、链接、文件、聊天、执行结果变成有 provenance 的上下文。
- 它能维护当前任务 brief，而不是让旧偏好覆盖新意图。
- 它能把主动性限制在 proposal，而不是未经确认直接执行。
- 它能把这些上下文交给 Claude Code、Codex、豆包、Get 笔记、滴答清单或本地硬件 worker。

## 1. 外部项目怎么做

| 项目/系统 | 记忆形态 | 召回/加载方式 | 维护方式 | 对 Cozmio 的启发 |
|---|---|---|---|---|
| Claude Code | `CLAUDE.md`，分项目/用户/组织/本地层级；另有 auto-memory | 启动时加载，按目录层级生效；官方还强调不要把硬约束只放进记忆文件 | 人写为主，`#` 可快捷加入记忆；hooks 做硬规则 | 文件记忆不是落后做法。关键是层级、范围、可读和不把权限规则交给模型自觉 |
| OpenClaw | `MEMORY.md`、daily notes、`DREAMS.md`、memory search/get 工具 | 热记忆 + 搜索工具 + compaction 前自动 flush | 有“梦境/整理”概念，强调 reviewable artifacts | 很接近 Cozmio 的方向：文件是认知表面，搜索/梦境是维护机制 |
| Letta / MemGPT | Core memory blocks + archival memory + recall memory | 每轮 reasoning 编译上下文；外部 archival memory 按需拉入 | Agent 可通过工具修改 memory blocks | “文件/块”只是表层，核心是 context hierarchy 和 agent-owned memory operation |
| LangGraph / LangMem | thread short-term memory + cross-session long-term store；semantic / episodic / procedural 分类 | checkpoint 保存短期状态，store 保存跨会话记忆 | 支持后台 memory writing 和 profile/collection 两种长期记忆策略 | Cozmio 应该明确区分当前任务工作记忆、情景记忆、语义记忆、程序记忆 |
| Mem0 | 抽取、更新、删除、检索 user memories；也有 graph memory | 用 memory layer 在应用和 LLM 之间做提取与检索 | 每次交互后抽取/合并记忆，强调低延迟和生产可用 | 适合借鉴“记忆操作 API”和“不要每次都把全量历史塞进 prompt” |
| Zep / Graphiti | temporal knowledge graph：episode、entity、fact、时间有效性 | 图查询 + 语义搜索，适合更新频繁、关系密集的事实 | 新 episode 进入图，事实有时间边界 | 如果 Cozmio 做项目、人、链接、任务之间的关系图，Graphiti 的 temporal graph 思路很有价值 |

### 1.1 Claude Code: 文件不是缺陷，缺陷是没有治理

Claude Code 的 memory 说明了一个很朴素但重要的事实：高价值 agent 并不一定需要把长期记忆做成复杂数据库。`CLAUDE.md` 这种可读文件可以非常有效，因为它：

- 对人可见、可编辑。
- 对模型语义友好。
- 可以按组织、项目、用户、本地范围分层。
- 可以放项目惯例、命令、代码风格、工作流。

但 Claude Code 也隐含了边界：记忆文件适合放“如何在这个项目工作”的 context，不适合承载安全权限、工具 gate、预算和不可绕过的系统策略。这些应该在 hooks / 工具层实现。

**Cozmio 映射**:

- `human_context.md` 不要被羞于承认为文件。文件是好东西。
- 但它不能成为唯一记忆，更不能无限增长。
- 需要从单个 `human_context.md` 升级为一组 scoped files：用户、项目、当前任务、程序记忆、反思、候选提案。

Source: [Claude Code memory docs](https://docs.anthropic.com/en/docs/claude-code/memory)

### 1.2 OpenClaw: 记忆文件 + 搜索 + 梦境整理

OpenClaw 的公开资料显示出一种很“脑式”的组合：工作区文件承载热记忆，daily memory 记录短期经历，`DREAMS.md`/dreaming 负责离线整理，memory search/get 负责按需召回。

这比“一个 memory.md”进一步：文件不是终点，而是 agent 可以读写、搜索、整理、复盘的认知介质。

**Cozmio 映射**:

- 可以保留可读文件作为稳定界面。
- 每天/每任务生成 episode notes。
- 每隔一段时间做 dream / consolidation，把 raw notes 合并成 reflection 和 procedure。
- 所有 dream 结果必须可审查，不能直接污染 stable guide。

Source: [OpenClaw memory concept](https://github.com/openclaw/openclaw/blob/main/docs/concepts/memory.md)

### 1.3 Letta / MemGPT: 不是“记住更多”，而是“管理上下文层级”

MemGPT 的核心不是向量库，而是把 LLM 看成有上下文限制的进程，把外部存储当成可分页的记忆层。Letta 延续这个方向，把 agent 定义成 stateful agent，并把 memory blocks、recall memory、archival memory 分层。

这件事对 Cozmio 很重要：真正的长期记忆产品，不是把所有历史放进数据库，而是每次调用模型前有一个 context compiler。

**Cozmio 映射**:

- Core memory: 当前任务目标、用户当前约束、项目规则、权限预算。
- Recall memory: 近期相关 episode、用户反馈、执行结果。
- Archival memory: 长期项目知识、历史链接、稳定偏好、过程经验。
- Context compiler: 负责生成带来源的模型输入。

Sources:
- [MemGPT paper](https://arxiv.org/abs/2310.08560)
- [Letta docs](https://docs.letta.com/)

### 1.4 LangGraph / LangMem: 短期状态和长期记忆分开

LangGraph 把 short-term memory 和 long-term memory 分开：thread 内状态由 checkpoint 保存，跨会话记忆由 store 保存。LangMem 又把长期记忆分成 semantic、episodic、procedural。

这和“人类大脑”的类比很接近：

- 工作记忆：当前 thread / current task state。
- 情景记忆：发生过什么。
- 语义记忆：稳定事实、偏好、项目背景。
- 程序记忆：下次怎么做。

**Cozmio 映射**:

- 当前任务 brief 不是长期记忆，而是工作记忆。
- 用户今天新补充的要求必须优先于历史偏好。
- 稳定指南只放多次确认、长期有效的东西。
- 程序记忆应该来自完成过的 session，而不是模型空想。

Sources:
- [LangGraph memory docs](https://docs.langchain.com/oss/python/langgraph/memory)
- [LangMem concepts](https://langchain-ai.github.io/langmem/concepts/conceptual_guide/)

### 1.5 Mem0: 生产记忆层的朴素 API

Mem0 走的是工程产品路线：在应用和模型之间加一层 memory layer，从对话中抽取记忆，做增删改查，再在后续 prompt 中召回。它的价值不是“像人脑”，而是把记忆做成可嵌入应用的 API。

**Cozmio 映射**:

- Cozmio 也可以提供 memory API 给其他 agent 调用。
- 外部 agent 不应该直接读全量历史，而是调用“给我当前任务相关上下文”。
- 记忆写入应该是 operation：add/update/delete/merge/reject，而不是直接覆盖全文。

Sources:
- [Mem0 paper](https://arxiv.org/abs/2504.19413)
- [Mem0 GitHub](https://github.com/mem0ai/mem0)

### 1.6 Zep / Graphiti: 记忆里的时间很重要

很多个人上下文不是永久事实，而是有时间边界的事实。例如：

- 用户上次想做 B 站视频。
- 用户今天说这篇只适合小红书图文。
- 某篇文章曾经是开头材料，但后来被替换成结尾论点。

Graphiti/Zep 的 temporal knowledge graph 思路适合这种场景：事实不是简单 key-value，而是带时间、来源、关系和有效期。

**Cozmio 映射**:

- “旧偏好”和“当前意图”必须分层。
- 每条记忆需要 valid_from / valid_until / supersedes / contradicted_by。
- 当前任务 brief 的最新 amendment 应该覆盖历史召回。

Sources:
- [Graphiti GitHub](https://github.com/getzep/graphiti)
- [Zep docs](https://help.getzep.com/)

## 2. 论文研究怎么做

### 2.1 CoALA: 语言 agent 的认知架构

CoALA 把 language agent 拆成 memory、action space、decision-making、learning 等模块。它的价值在于提醒我们：不要把 agent 全部压进一个 prompt。一个有记忆的 agent，至少需要：

- 外部环境输入。
- 内部状态/记忆。
- 可执行动作。
- 决策循环。
- 学习机制。

**Cozmio 映射**: 你说“像人类大脑”是对的，但 Cozmio 不应该模仿神经科学细节，而应该模仿认知功能分工。

Source: [Cognitive Architectures for Language Agents](https://arxiv.org/abs/2309.02427)

### 2.2 Generative Agents: observation -> reflection -> planning

Generative Agents 的经典结构是 memory stream、reflection、planning。它不是把每件事都永久记住，而是让 agent 从观察中生成反思，再用反思影响未来计划。

**Cozmio 映射**:

- raw screen/window/link 是 memory stream，不是长期记忆。
- consolidation 才把经历变成 reflection。
- planning 对应 Cozmio 的 task proposal / task queue。

Source: [Generative Agents](https://arxiv.org/abs/2304.03442)

### 2.3 Reflexion: 反馈变成下一次上下文

Reflexion 的核心不是“自我反省”这个词，而是把失败、环境反馈、自然语言反馈写成 verbal reflection，进入下一轮尝试。

**Cozmio 映射**:

- 用户说“这次不做 B 站，只做小红书”应成为 current-task correction。
- 用户说“你又套用了旧流程”应成为反思候选。
- 只有有反馈的模型输出才有资格进入稳定记忆。

Source: [Reflexion](https://arxiv.org/abs/2303.11366)

### 2.4 Voyager: 程序记忆比偏好记忆更值钱

Voyager 的闭环由环境反馈、技能库、自验证和自动课程组成。它说明 agent 变强不只是记住“用户喜欢什么”，还要沉淀“下次如何做”。

**Cozmio 映射**:

- 成功的执行 session 应该沉淀为 procedure / skill card。
- 失败的执行 session 应该沉淀为 recovery rule / eval case。
- 程序记忆比一堆偏好句子更能带来实际效果。

Source: [Voyager](https://arxiv.org/abs/2305.16291)

### 2.5 MemoryBank: 遗忘和强化同样重要

MemoryBank 模拟人类记忆的保留与遗忘：重要、频繁、近期的记忆更容易保留。它的工程启发是：长期记忆不应该只增不减。

**Cozmio 映射**:

- 每条 memory 要有 last_used_at、use_count、feedback_score、superseded_by。
- 被检索但导致坏结果的记忆需要降权或进入 review。
- 被长期不用的 episode 应该留在 archive，不应该进入 hot context。

Source: [MemoryBank](https://arxiv.org/abs/2305.10250)

### 2.6 Evaluation: 记忆要测“下一次是否更好”

LOCOMO、LongMemEval、MemoryAgentBench、StructMemEval 等 benchmark 都在往同一个方向走：长期记忆不能只测“能不能回忆事实”，还要测长期对话、更新、冲突、时间顺序、用户偏好变化、结构化管理。

**Cozmio 映射**:

- eval 不应只问“它记得吗”。
- 应问：它是否错误套用了旧偏好？是否承认当前任务覆盖历史？是否问了正确澄清问题？是否减少返工？

Sources:
- [LOCOMO / long-term conversational memory](https://arxiv.org/abs/2402.17753)
- [MemoryAgentBench](https://arxiv.org/abs/2507.05257)
- [LongMemEval](https://arxiv.org/abs/2410.10813)
- [StructMemEval](https://arxiv.org/abs/2602.11243)

## 3. “人类大脑”类比应该怎么落到 Cozmio

这个类比有用，但要工程化：

| 人脑类比 | Cozmio 实现 |
|---|---|
| 感觉系统 | 屏幕、窗口、链接、聊天、文件、执行结果、外部 API 原始事实 |
| 注意力 | Context admission：什么值得进入当前模型调用 |
| 工作记忆 | `tasks/<task_id>/brief.md`，当前目标、材料、约束、最新修正 |
| 情景记忆 | `episodes/YYYY-MM-DD.jsonl` + episode summaries |
| 语义记忆 | `stable/user.md`、`stable/projects/*.md`、长期偏好和项目背景 |
| 程序记忆 | `procedures/*.md`，成功/失败 session 沉淀出的做事方法 |
| 海马体 consolidation | daily dream / background consolidation |
| 前额叶控制 | task proposal queue、autonomy budget、user confirmation gate |
| 遗忘机制 | decay、supersede、reject、archive |

重要边界：

- 代码记录事实，不记录“用户意图”。
- Agent 从事实中合成 episode/reflection/procedure。
- 用户拥有最终修正权。
- 当前任务 brief 的最新 amendment 高于历史稳定记忆。

## 4. 推荐的 Cozmio 记忆文件协议

不要把所有东西塞进一个 `human_context.md`。建议把“文件记忆”做成一个小型认知文件系统：

```text
memory/
  stable/
    user.md
    projects/
      cozmio.md
    preferences.md
  tasks/
    current/
      <task_id>/
        brief.md
        materials.md
        amendments.md
        decisions.md
  episodes/
    2026-05-18.jsonl
    2026-05-18-summary.md
  reflections/
    2026-05-18-context-overrides-old-preference.md
  procedures/
    write-research-report-from-links.md
    handle-user-mid-task-amendment.md
  proposals/
    pending/
    accepted/
    rejected/
  dreams/
    DREAMS.md
  index/
    memory.sqlite
    embeddings.sqlite
```

每类文件的职责：

| 文件/目录 | 作用 | 是否 always loaded |
|---|---|---|
| `stable/user.md` | 稳定身份、长期偏好、工作风格 | 是，但要小 |
| `stable/projects/*.md` | 项目卡、长期背景 | 当前项目时加载 |
| `tasks/current/<task_id>/brief.md` | 当前任务目标和约束 | 当前任务时最高优先级加载 |
| `amendments.md` | 用户中途插入的新想法、新链接、新约束 | 当前任务时最高优先级加载 |
| `episodes/*.jsonl` | 原始事实时间线 | 不直接加载，按需检索 |
| `reflections/*.md` | 反馈沉淀出的经验 | 按需召回，强相关时加载 |
| `procedures/*.md` | 复用做事流程 | 按任务类型召回 |
| `proposals/*` | 主动建议和任务候选 | 不进入 stable，先等用户确认 |
| `DREAMS.md` | 后台整理日志和待审查合并建议 | 不直接污染模型 hot context |

这套设计的重点是：**文件仍然是一等公民，但不再只有一个文件。**

## 5. Cozmio 的产品定位启发

别人多数是在“某个 agent 内部”做 memory：

- Claude Code 记住某个代码项目怎么工作。
- Letta/MemGPT 维护某个 agent 的 state。
- Mem0/Zep 给某个 app 提供 memory layer。

Cozmio 的机会不该局限在“另一个 agent 的 memory”。它可以做成：

> Personal Context Layer for humans and agents.

或者更中文一点：

> 跟着人走的个人认知基础设施。

这意味着 Cozmio 的价值来自跨系统：

- 观察屏幕和窗口。
- 接收链接、笔记、文档、任务清单。
- 维护当前任务 brief。
- 把正确上下文交给任意 agent。
- 记录执行结果和用户反馈。
- 把反复有效的经验沉淀成 procedure。
- 在硬件盒子上本地常驻，形成数据跟人走的形态。

## 6. 对今天反馈的直接回答

用户担心的核心问题是：

> AI 再了解我，也不可能知道我脑子里最新想法。它如果主动做错一堆东西，还不如我直接丢给别的模型。

外部研究和项目实践都支持这个担心。正确做法不是让 Cozmio 更激进，而是让它更会“确认任务”：

1. 主动发现只能生成 proposal，不直接生成完整交付。
2. proposal 必须说明依据、建议动作、缺少的信息。
3. 用户确认后才进入 task loop。
4. task brief 必须支持中途 amendment。
5. 最新 amendment 必须覆盖历史偏好。
6. 执行完成后，用户反馈才决定是否进入 reflection/procedure。

最小用户体验应该是：

```text
Cozmio: 我看到你刚保存了 3 篇关于 X 的文章。
我判断它们更适合做“小红书图文选题”，不适合直接展开 B 站长视频。
是否加入一个任务：整理 3 个图文角度？

用户: 加入，但第 2 篇作为结尾，不要当主体。

Cozmio: 已更新任务 brief。当前输出目标：小红书图文；第 2 篇仅作为结尾论点；不生成 B 站脚本。
```

这比“自动生成 100 版”更像一个真正可用的主动 agent。

## 7. 推荐路线

### Phase 1: Memory-as-file protocol v0

目标：把长期记忆从单一 `human_context.md` 升级为 scoped files，但不引入过重知识图谱。

做法：

- 保留 `human_context.md` 作为 legacy stable guide。
- 新增 task brief / amendment / proposal / reflection / procedure 文件层。
- 每个文件都有 provenance sidecar。
- Context compiler 优先读 current task brief，再读 stable guide。

### Phase 2: Task Proposal Queue

目标：主动性先变成可审查的任务候选。

做法：

- self-iteration trigger 不直接执行，只生成 proposal artifact。
- proposal 包含 source facts、suggested task、missing question、risk。
- 用户可以 accept / edit / reject / defer。
- reject 也进入 eval/reflection，不进入 stable memory。

### Phase 3: Context Compiler

目标：每次模型调用都有可解释上下文。

做法：

- 输入 current task brief、latest amendments、selected stable memories、recent episodes。
- 输出人可读 packet，带 source refs。
- 记录 admitted_context，以便之后 eval “为什么模型看到这些”。

### Phase 4: Dream / Consolidation

目标：离线整理经历，而不是热路径乱写记忆。

做法：

- 每日或每 N 条事件生成 episode summary。
- 对用户反馈强的片段生成 reflection candidate。
- 对完成成功的 session 生成 procedure candidate。
- 所有 candidate 先进入 review/proposal，不直接污染 stable guide。

### Phase 5: Memory Eval

目标：证明 Cozmio 真的更有用。

测试集应该覆盖：

- 最新任务要求覆盖旧偏好。
- 用户中途插入链接并改变文章结构。
- 系统主动提出 proposal 但不越权执行。
- 被拒绝建议不会下次继续重复。
- 成功流程能沉淀为 procedure。
- 错误记忆能被 supersede/reject。

## 8. 不建议做什么

1. 不要把“长期记忆”做成一个越来越长的万能文件。
2. 不要只上向量库，然后以为记忆问题解决了。
3. 不要让代码写 `user_intent`、`task_stage`、`stuck` 这种语义标签。
4. 不要在用户反馈前把模型输出写入稳定记忆。
5. 不要让历史偏好压过当前任务 brief。
6. 不要把权限、预算、安全 gate 放进 memory 文件里祈祷模型遵守。
7. 不要追求“AI 像人一样全懂我”。更好的目标是“AI 知道自己不知道，并会问关键问题”。

## 9. 一句话产品叙事

最值得讲的不是：

> Cozmio 有长期记忆。

而是：

> Cozmio 是一个跟着人走的个人上下文层。它把真实工作中的屏幕、链接、文档、任务、反馈整理成可审计的工作记忆、情景记忆、语义记忆和程序记忆，再把正确上下文交给任何 AI Agent。

这个叙事比“主动助手”更稳，也比“长期记忆”更不虚。

## 10. Sources

- Anthropic Claude Code memory docs: https://docs.anthropic.com/en/docs/claude-code/memory
- OpenClaw memory concept: https://github.com/openclaw/openclaw/blob/main/docs/concepts/memory.md
- MemGPT: https://arxiv.org/abs/2310.08560
- Letta docs: https://docs.letta.com/
- LangGraph memory docs: https://docs.langchain.com/oss/python/langgraph/memory
- LangMem conceptual guide: https://langchain-ai.github.io/langmem/concepts/conceptual_guide/
- Mem0 paper: https://arxiv.org/abs/2504.19413
- Mem0 GitHub: https://github.com/mem0ai/mem0
- Graphiti GitHub: https://github.com/getzep/graphiti
- Zep docs: https://help.getzep.com/
- Cognitive Architectures for Language Agents: https://arxiv.org/abs/2309.02427
- Generative Agents: https://arxiv.org/abs/2304.03442
- Reflexion: https://arxiv.org/abs/2303.11366
- Voyager: https://arxiv.org/abs/2305.16291
- MemoryBank: https://arxiv.org/abs/2305.10250
- LOCOMO / long-term conversational memory: https://arxiv.org/abs/2402.17753
- MemoryAgentBench: https://arxiv.org/abs/2507.05257
- LongMemEval: https://arxiv.org/abs/2410.10813
- StructMemEval: https://arxiv.org/abs/2602.11243
