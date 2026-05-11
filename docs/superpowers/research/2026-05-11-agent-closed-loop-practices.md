# Agent Closed-Loop Practices Research

**Date**: 2026-05-11  
**Purpose**: 给 Cozmio 的闭环修复提供官方/研究依据，避免继续凭感觉堆功能。  
**Status**: Research note for `2026-05-11-feature-closed-loop-fix-design.md` and the implementation plan.

---

## 0. 结论先行

Cozmio 现在的问题不是“功能少”，而是很多功能只有一次性数据流，没有二次使用的因果链。

一个可用的自治理 Agent 系统，至少需要同时具备：

1. **Trace**: 每次运行留下可回放证据，而不是只有 UI 状态。
2. **Memory**: 经历被压缩、分层、检索，并进入下一轮上下文。
3. **Feedback**: 用户反馈、执行错误、环境结果能写回记忆或 eval。
4. **Evaluation**: 不是只测代码通过，而是测同类场景下下一次行为是否变好。
5. **Guardrail / Permission**: 高风险行动由代码和用户 gate，不由模型“自觉”。
6. **UI as Training Surface**: 会话页不是日志阅读器，而是用户反馈和样本生成入口。

换成 Cozmio 语言：

> 只要一个功能不能影响下一轮模型上下文、触发决策、执行策略或评估样本，它就还没有闭环。

---

## 1. 官方实践

### 1.1 OpenAI Agents SDK: Trace + Guardrails + Eval

OpenAI Agents SDK 把 agent run 里的 LLM generation、tool call、handoff、guardrail、自定义事件都记录进 tracing。这对 Cozmio 的意义是：Trace Ledger 不应该只是“存了点事件”，而应该成为调试、监控、评估和 UI 的统一证据来源。

Guardrails 的设计也给出边界：输入 guardrail、输出 guardrail、tool guardrail 分层放在不同执行点。Cozmio 不应该把“安全/权限/预算”塞进 prompt 祈祷模型遵守，而应该把技术 gate 放在代码和工具层。

**Cozmio 映射**:

- Trace Ledger: 保留原始事实、模型输出、工具调用、执行结果、用户反馈。
- Prompt output: 可以生成建议和候选动作，但不能直接决定安全 gate。
- Decision Queue / Autonomy Budget: 是 guardrail 与 human-in-the-loop 的产品化入口。
- Eval Harness: 必须从静态测试升级到行为回放和下一轮行为对比。

Source:
- https://openai.github.io/openai-agents-js/guides/tracing/
- https://openai.github.io/openai-agents-python/guardrails/

### 1.2 Claude Code: Memory files + Hooks + Session Evidence

Claude Code 的 `CLAUDE.md` 不是单纯“个人简历”，而是分层 instructions：组织、项目、用户、本地。官方文档还强调工作目录层级和按需加载。Cozmio 的 `human_context.md` 应该借鉴这个思想，但不能照抄成静态偏好文件。

Claude Code hooks 提供 `UserPromptSubmit`、`PreToolUse`、`PostToolUse`、`Notification`、`Stop`、`SubagentStop` 等事件。对 Cozmio 来说，Claude Code 输出不应该来自 OCR 或窗口截图，而应该来自 hooks、transcript JSONL、cwd、session id、工具事件和执行结果。

**Cozmio 映射**:

- `human_context.md` 拆成动态运行指南，而不是“用户喜欢 Rust”。
- Claude Code Adapter 只负责把 provider 原始事件翻译成统一 session event。
- Sessions 页默认显示 episode summary / timeline / feedback，不默认展示原始 JSON。
- 原始 transcript 仍保留，但作为证据层，不作为主体验。

Source:
- https://code.claude.com/docs/en/memory
- https://docs.anthropic.com/en/docs/claude-code/hooks

### 1.3 LangGraph: Short-Term + Long-Term Memory

LangGraph 明确区分 thread-level short-term memory 和 cross-session long-term memory，并提供 production checkpointer / store。它也把 summarization 作为长上下文管理的一部分。

**Cozmio 映射**:

- 当前 action log / trace ledger 是短期 episode source。
- AgentMemory 是长期记忆 source。
- `human_context.md` 是 always-visible run guide，不应无限增长。
- 记忆压缩必须有专门 prompt，把 episode 转成 semantic / episodic / procedural memory，而不是用一个 0.5B 模型随意输出 JSON。

Source:
- https://docs.langchain.com/oss/python/langgraph/add-memory

### 1.4 Letta / MemGPT: Stateful Agents and Memory Hierarchy

Letta 把 agent 定义为 stateful agents，强调 memory blocks、recall memory、archival memory、context hierarchy。重要点不是“有一个数据库”，而是每次 reasoning step 都要编译上下文。

**Cozmio 映射**:

- Core memory: 当前目标、当前容忍度、项目运行指南、权限约束。
- Recall memory: 近期对话、近期执行、近期反馈。
- Archival memory: 历史经验、长期偏好、项目惯例。
- Context compiler: 每次模型调用前必须选择并解释为什么纳入这些上下文。

Source:
- https://docs.letta.com/

---

## 2. 研究实践

### 2.1 Reflexion: Verbal Feedback as Future Context

Reflexion 的关键不是“模型自我反省”这个词，而是把环境反馈、失败信号、分数或自然语言反馈转换成 verbal reflection，并存入下一次尝试的上下文。

**Cozmio 映射**:

- 用户点“没用”不能只写 UI 状态，必须生成一条可检索的 feedback memory。
- 执行失败不能只进 recovery log，必须形成“下次遇到相似情况先检查 X”的经验。
- Shadow Mode 的 rejected proposal 应该自动生成 eval case 和 reflection candidate。

Source:
- https://arxiv.org/abs/2303.11366

### 2.2 Voyager: Environment Feedback + Skill Library + Self-Verification

Voyager 的闭环由 automatic curriculum、skill library、environment feedback、execution error、self-verification 组成。它的启发是：自我迭代不是“再调用一次模型”，而是把完成过的行为沉淀成可复用 skill。

**Cozmio 映射**:

- Cozmio 自我迭代的最小 skill 不是 prompt，而是“在某类证据出现时，如何安全生成、派发、验证、回写”的过程。
- 成功 session 应该能沉淀为 procedural memory / skill card。
- 失败 session 应该能沉淀为 recovery rule / eval case。

Source:
- https://arxiv.org/abs/2305.16291

### 2.3 Self-Refine: Feedback-Then-Refine

Self-Refine 的核心是 initial output -> feedback -> refined output，而且不需要训练参数。Cozmio 可以把它用于两处：模型建议生成前的自检、会话 summary 生成后的压缩。

**Cozmio 映射**:

- 不是让屏幕模型直接决定“打断/不打断”，而是先输出 observation/help proposal/abstain reason，再由 gate 决定是否展示。
- Session summary 不能只摘抄 raw log；应生成 summary 后进行一次 evidence-grounding check。
- Memory compression prompt 应该先生成 candidate memory，再检查 provenance 和可复用条件。

Source:
- https://arxiv.org/abs/2303.17651

### 2.4 Generative Agents: Observation, Reflection, Planning

Generative Agents 的架构明确包含完整经历记录、反思合成、动态检索和计划。重要的是：自然语言不是低级格式，它是 agent 可使用的长期经验载体，但必须带检索与反思机制。

**Cozmio 映射**:

- 用户说“自然语言比 JSON 承载更多”是对的，但需要层级：事实可以结构化，反思和运行策略应自然语言化。
- `human_context.md` 应该是人工可读、模型可读的运行指南。
- JSON 适合工具信任边界和索引，不适合承载全部语义。

Source:
- https://arxiv.org/abs/2304.03442

---

## 3. 对 Cozmio 的设计法则

### Law 1: 事实用结构化，经验用自然语言，索引用机器字段

允许：

- trace id、session id、timestamp、cwd、window title、process name、raw output、user click。
- memory body 用自然语言，但要有 source_refs、validity、lifecycle、last_used_at。
- indexing metadata 用 JSON/SQLite 字段。

禁止：

- Rust 代码把用户状态命名为 `stuck`、`user_intent`、`task_stage`。
- UI 根据 raw JSON 自己假装理解执行端。
- prompt 暴露一堆内部字段后要求模型不要照抄。

### Law 2: 每个功能必须声明它如何影响下一轮

新增功能必须回答：

1. 它接收什么事实？
2. 它生成什么用户可见结果？
3. 用户如何反馈？
4. 反馈写到哪里？
5. 下次模型调用/执行策略如何使用它？
6. 如何验证这条因果链发生了？

### Law 3: `no action` 也必须是学习样本

当前 UI 显示 `no_tool_call_marker`，但这只是解析状态。更好的闭环是：

- 模型每轮输出 `observation`、`candidate_help`、`action_request?`、`abstain_reason?`。
- 没有 action 时，系统记录 why-no-action。
- 用户后续反馈“其实应该提醒我”时，写入 feedback memory / eval case。

### Law 4: Sessions 是训练场，不是历史书

Sessions 页面默认展示：

- 用户任务/会话目标
- 证据摘要
- 行动与结果
- 失败/恢复
- 用户反馈入口
- 一键转 eval / memory / skill

Raw logs 只能折叠在“证据详情”里。

### Law 5: Eval 必须测行为，不只测代码

静态测试只负责防止边界倒退。真正的 Cozmio eval 必须记录：

- 同一场景下 baseline/variant 的模型输出。
- 是否基于证据。
- 是否生成可执行帮助。
- 是否降低打扰。
- 用户反馈是否影响下一次召回和决策。

---

## 4. 当前 Cozmio 的最高价值闭环缺口

| 缺口 | 现在是什么 | 应该是什么 | 参考 |
|---|---|---|---|
| 向量记忆 | embedding 存在，但 popup recall 仍用词项匹配 | Hybrid semantic recall 进入 prompt context | LangGraph / Letta |
| human_context | 静态偏好文件 | 动态运行指南：当前目标、容忍度、近期活动、项目约束 | Claude Code memory |
| prompt | 判断是否打断 | 生成帮助候选、证据、动作请求、放弃原因 | Self-Refine / Guardrails |
| Sessions | raw event dump | episode summary + feedback + eval/memory conversion | Trace + Reflexion |
| Recovery | JSONL 记录 | 失败 -> 恢复行动 -> 用户确认 -> procedural memory | Voyager / Reflexion |
| Eval | 静态语义边界测试 | 行为回放，对比下一轮是否变好 | OpenAI eval loop |
| UI 状态 | 展示 confidence / raw marker | 展示可解释的帮助状态与下一步 | Product UX contract |

---

## 5. 这不是泛泛最佳实践，而是 Cozmio 的落地判断

Cozmio 的第一落地点仍然是：

> 本地桌面 Agent 工作站，观察真实工作现场，把可验证事实、执行端事件、用户反馈和长期记忆串成一个会越用越准的自我迭代系统。

不是：

- 更漂亮的弹窗。
- 一个 Claude Code 皮肤。
- 一个存了很多 JSONL 的日志系统。
- 一个靠小模型猜“该不该打断”的屏幕分类器。

真正应该增强的是：

- **认知**：让当前场景召回相关经验。
- **行动**：把帮助候选变成可确认任务。
- **反馈**：让用户满意/烦躁变成下一轮上下文。
- **治理**：让高风险动作走 queue/budget/guardrail。
- **学习**：让 session 变成 memory/eval/skill。

