# 功能闭环修复设计文档

**日期**: 2026-05-11
**状态**: 草稿，待讨论
**范围**: 打通 Cozmio 现有功能闭环，激活死功能，修复核心触发问题

---

## 一、什么是"有效闭环"

### 五阶段闭环模型

```
感知 (Perception) → 认知 (Cognition) → 决策 (Decision) → 行动 (Action) → 反馈 (Feedback)
                                                                                    ↓
                                                                              回到感知
```

**有效闭环的定义**：数据不仅在某个阶段"存在"或"被注入"，而是能完整走完五个阶段，并且反馈能影响下一轮感知/决策。

**半闭环**：数据走了 1-3 个阶段就断了。
**死功能**：基础设施存在，但数据完全没进入闭环。

### 三个关键闭环

| 闭环 | 路径 | 价值 |
|------|------|------|
| **认知闭环** | 感知 → 向量搜索 → 注入相关记忆 → 模型决策 | 模型从"盲人摸象"变"有地图的观察" |
| **意图闭环** | 用户声明意图 → 注入 prompt → 模型基于意图判断 → 触发 → 反馈回意图层 | 模型从"该不该打断"变"这对目标有没有影响" |
| **反馈闭环** | 模型建议 → 用户点赞/否定 → 写入记忆 → 向量召回 → 影响下次决策 | 系统越用越准 |

---

## 二、功能闭环审计（重新评估）

### 2.1 死功能（3个）

| 功能 | 断在哪里 | 状态 |
|------|---------|------|
| 向量 Embedding | 认知阶段断：embedding 已生成，但 `recall_active_by_text()` 用子串匹配，不走 `search.rs` | 有神经没接上 |
| confidence_score | 决策→展示阶段死：后端永远返回 0.0，前端仍渲染 | 遗骸 |
| Recovery 记录 UI | 反馈→展示阶段断：后端写 JSONL，IPC 存在，但无前端组件 | 数据进了黑洞 |

### 2.2 半闭环功能（5个）——"活"但不"闭环"

| 功能 | 走了哪几步 | 断在哪里 | 怎么接 |
|------|-----------|---------|--------|
| **human_context.md** | 写入 → 注入 prompt | 注入后模型无法将其转化为决策偏移。内容太静态（"用户喜欢 Rust"），无法指导"这一秒该不该弹窗" | 结构化为意图+容忍度+近期活动，让模型有决策锚点 |
| **窗口监控** | 抓截图 → 传给模型 | 感知频率固定（3秒），不随用户状态变化。用户在思考/离开时浪费资源，用户在快速切换时又不够快 | 引入感知增益：窗口切换频率高→加快分析，长时间静止→降频 |
| **Sessions 页面** | 展示历史 | 用户看完就完了，没有"这个建议没用"的反馈回路。用户满意或烦躁没有反哺系统 | 增加修正/点赞按钮，反馈写入记忆，影响向量召回 |
| **记忆 Consolidation** | 写入 memory.db | 写入了但召回时用子串匹配，等于入库了但取不出来（语义取不出来） | 依赖向量激活 |
| **action_log.jsonl** | 写入 | 日志只用于事后分析，不参与实时决策。失败模式（60% Ollama 不可用）没有触发降级策略 | 失败模式应触发自动降级（如切换到更轻的模型、延长超时） |

### 2.3 真闭环功能（2个）

| 功能 | 闭环路径 | 为什么算闭环 |
|------|---------|-------------|
| 主循环心跳 | 感知→抓图→传模型→决策→展示 | 完整走了五步，但决策质量低（因为认知和意图层断了） |
| Autonomy Budget | 决策→检查预算→限制/放行→记录消耗 | 预算消耗影响下一轮决策，形成反馈 |

---

## 三、修复方案（按闭环优先级排序）

### 3.1 认知闭环：向量 Embedding 激活

**打通路径**：感知 → **向量搜索（认知）** → 注入相关记忆 → 模型决策

**现状**：
- `cozmio_memory/src/search.rs`：完整混合搜索（FTS5 + 向量余弦相似度 + 元数据过滤）
- `agent_memory.rs:recall_active_by_text()`（line 307-322）：用 `recall_score()`（line 621）做子串匹配
- 240 事件 + 29 切片已嵌入 Qwen3 1024 维向量，从未被使用

**改动**：
1. `agent_memory.rs`: `recall_active_by_text()` 内部调用 `HybridSearchEngine::search()`
2. 保留子串匹配作为 fallback（embedding 为 null 时）
3. `prompt_context.rs`: `build_popup_context()` 中 recall 结果带相似度分数
4. 验证：查询 "路径调试" → 返回 "文件路径问题排查" 语义相关结果

**闭环效果**：模型看到屏幕内容后，能从记忆中找到"相关场景经验"，而不是只有精确关键词匹配。这是"认知"环的接通。

### 3.2 意图闭环：human_context.md 结构化 + user_intent 注入

**打通路径**：用户声明意图 → 注入 prompt → 模型基于意图判断 → 触发 → **反馈回意图层**

**现状**：
- `human_context.md` 被注入 prompt（via `load_hot_stable_context()`），但内容是扁平自然语言 dump
- 内容太静态，无法指导"这一秒"的决策
- 没有"当前意图"层

**改动**：
1. 重构 `human_context.md` 为四层结构（见下）
2. `prompt_context.rs`：`build_popup_context()` 中单独提取"当前意图"注入 prompt
3. `model_client.rs`：prompt 中新增 `## 用户当前意图` 区块
4. Prompt 从"只有你认为应该打断时才调用"改为列出具体触发条件

**四层结构**：
```markdown
# 用户档案

## 当前意图
<!-- 由聊天页面写入，带 TTL -->
<!-- 或由模型从近期活动推断 -->
（当前未声明）

## 近期活动
<!-- 最近 3 天的主要开发行为，由 human_memory.rs 更新 -->
- 在调试文件路径问题
- 使用 Claude Code 进行代码分析

## 长期偏好
<!-- 由 consolidation 从行为模式提取 -->
- 偏好中文交流
- 使用 Rust + Tauri 技术栈

## 项目上下文
<!-- 相对稳定 -->
- Cozmio: 主动 AI 桌面助手
```

**新 prompt 结构**：
```
你是 Cozmio 的桌面观察助手。
你看到的是用户当前屏幕的一小段现场。

## 用户当前意图
{user_intent 或 "用户未声明意图，仅在看到严重问题时提醒"}

## 触发条件（满足任一即调用 request_user_attention）
- 屏幕内容与用户意图直接相关
- 看到明确的错误信息或异常状态
- 用户在重复做同一个操作（可能遇到困难）
- 发现能帮助用户当前任务的上下文信息

request_user_attention(message): 请求 Cozmio 向用户显示确认窗口。
```

**闭环效果**：模型从"盲人摸象"变"有地图的观察者"。33% 的"不动作"有了锚点。

### 3.3 反馈闭环：Sessions 页面增加反馈入口

**打通路径**：模型建议 → **用户点赞/否定** → 写入记忆 → 向量召回 → 影响下次决策

**现状**：Sessions 页面展示历史，但用户无法对建议给出反馈。

**改动**：
1. Sessions 页面的每条记录增加"有用"/"没用"按钮
2. 点击后写入 `agent_memory`，类型为 `feedback`，权重标记为高
3. 向量召回时，`feedback` 类型记忆优先级更高
4. 验证：点击"没用"后，下次类似场景，模型不再给出同类建议

**闭环效果**：系统越用越准。用户的"烦躁"变成训练信号。

### 3.4 感知增益：窗口监控自适应频率

**打通路径**：**感知频率** → 随用户状态变化 → 资源用在最需要的时刻

**现状**：固定 3 秒轮询，无论用户在写代码还是发呆。

**改动**：
1. `main_loop.rs`：计算最近 N 次窗口切换频率
2. 频率高（用户在快速切换/查资料）→ 缩短轮询间隔（如 1.5s）
3. 频率低（长时间同一窗口）→ 延长轮询间隔（如 10s）
4. 有新窗口切换事件时立即触发（不等轮询）

**闭环效果**：系统资源和 Autonomy Budget 集中在用户最活跃的时刻。

### 3.5 action_log 失败模式降级

**打通路径**：**失败模式识别** → 自动降级 → 恢复服务

**现状**：Ollama 60% 不可用时，系统只是反复重试然后放弃。

**改动**：
1. `main_loop.rs`：连续 3 次 MODEL_ERROR 后，自动切换到更轻的模型或延长超时
2. 恢复后自动切回原配置
3. 在 StatusPanel 显示当前模型状态（降级中/正常）

**闭环效果**：系统从"碰壁就停"变"自动绕路"。

### 3.6 confidence_score 移除 + Recovery UI 连接

**改动**：
- `StatusPanel.js`：移除 confidence 渲染
- StatusPanel 或 Sessions 页面增加 Recovery 记录展示

**闭环效果**：清理死代码，打通最后一个数据黑洞。

---

## 四、实施优先级

| 序号 | 任务 | 打通的闭环 | 依赖 |
|------|------|-----------|------|
| 1 | 向量 Embedding 激活 | 认知闭环 | 无 |
| 2 | human_context.md 结构化 + prompt 重写 | 意图闭环 | 无（可先用文件写入，不依赖聊天页面） |
| 3 | confidence_score 移除 | 清理 | 无 |
| 4 | 聊天页面（user_intent 输入入口） | 意图闭环（完整版） | 任务 2 的 prompt 已支持 intent |
| 5 | Sessions 反馈入口 | 反馈闭环 | 依赖任务 1（向量激活后反馈才能影响召回） |
| 6 | 感知增益 | 资源闭环 | 无 |
| 7 | 失败模式降级 | 韧性闭环 | 无 |
| 8 | Recovery UI | 清理 | 无 |

**关键依赖**：
- 任务 4 不阻塞任务 2：user_intent 可以先通过文件直接写入（如 `intent.txt`），聊天页面是后续的 UX 优化
- 任务 5 强依赖任务 1：没有向量搜索，反馈写入记忆也取不出来

---

## 五、验证计划

### 5.1 向量 Embedding 激活
- **测试用例**：
  - 查询 "路径调试" → 返回 "文件路径问题排查"（语义匹配，非子串）
  - 查询 "Ollama 错误" → 返回 "502 错误"
  - 查询 "不存在的内容" → 返回空或低分
- **判断标准**：语义相似查询返回相关结果，不相关查询不返回

### 5.2 Prompt 重写 + 意图注入
- **测试用例**：
  - intent = "调试文件路径"，屏幕显示文件管理器 → 应触发
  - 无 intent，屏幕显示正常浏览 → 不应触发
  - 屏幕显示错误信息 → 应触发（无论有无 intent）
- **判断标准**：触发率从 ~7% 提升到 ~30%+，误触发率可接受

### 5.3 Sessions 反馈
- **测试用例**：点击"没用" → 下次类似场景不给同类建议
- **判断标准**：反馈写入记忆，向量召回时可检索到

### 5.4 感知增益
- **测试用例**：快速切换窗口 → 轮询加快；长时间静止 → 轮询减慢
- **判断标准**：轮询间隔与窗口切换频率负相关

### 5.5 失败模式降级
- **测试用例**：Ollama 关闭 → 系统自动降级 → Ollama 恢复 → 自动切回
- **判断标准**：降级期间仍有模型输出，恢复后自动切回

---

## 六、风险与开放问题

### 风险
1. **向量搜索性能**：240 条记录下混合搜索延迟需 <100ms
2. **Prompt 改动后误触发**：需要平衡，不能太激进
3. **user_intent TTL**：过期后影响判断，需要明确清除机制
4. **感知增益的边界**：最低频率不能太低（否则用户操作后等太久才有反应）

### 开放问题
1. **聊天页面 UI 位置**：独立 Tab / 侧边栏 / 弹窗？
2. **user_intent TTL**：30 分钟？1 小时？直到主动清除？
3. **无意图时的隐式意图**：human_context.md 的"近期活动"是否应自动作为隐式意图？
4. **评估框架**：prompt 重写后需要收集样本评估，当前没有框架
5. **Ollama 60% 不可用**：是否需要 fallback 模型？

---

## 七、产品类型标注

- **传统软件实现型**：向量激活、confidence 移除、Recovery UI、聊天页面、human_context 结构化、感知增益、失败降级
- **模型输出验证型**：Prompt 重写 + 意图驱动触发、Sessions 反馈闭环

---

## 八、2026-05-11 Codex 复核补充：当前设计需要再收紧

### 8.1 最大问题不是弹窗，而是“下一轮没有变聪明”

当前设计文档已经抓到了方向，但还要再明确一层：

> Cozmio 的闭环不是“数据从 A 流到 B”，而是“用户、执行端、环境给出的反馈会改变下一轮上下文、决策、动作或评估”。

因此，以下功能即使代码层面存在，也不能算完成：

- Trace Ledger 只记录事实，但没有进入 session summary / eval / memory。
- Sessions 只展示历史，但没有反馈、修正、转 eval、转 memory。
- Recovery 只记录失败，但没有生成可处理的 decision，也没有沉淀成下次恢复策略。
- Memory 只写入，但召回不走语义检索。
- Shadow Mode 只记录本来会做什么，但用户 rejection 没有稳定改变后续行为。

### 8.2 研究依据

研究与官方实践已整理到：

`docs/superpowers/research/2026-05-11-agent-closed-loop-practices.md`

关键参考包括：

- OpenAI Agents SDK: tracing / guardrails 证明 trace 和 gate 是 agent harness 的一等基础设施。
- Claude Code: `CLAUDE.md` / hooks 证明 memory、instructions、hook event 是工作流闭环入口。
- LangGraph / Letta: short-term / long-term / archival memory 证明记忆不是数据库，而是每轮上下文编译。
- Reflexion / Voyager / Self-Refine / Generative Agents: 证明反馈、环境结果、反思、技能库、动态检索是自循环 agent 的核心结构。

### 8.3 修正后的产品中心

旧中心：

```text
观察屏幕 -> 判断是否弹窗
```

新中心：

```text
观察工作现场 -> 召回相关经验 -> 生成帮助候选 -> 用户确认/反馈 -> 执行或记录 -> 写回记忆/eval/恢复策略 -> 下一轮更准
```

弹窗只是 action request 的一种 UI，不是产品核心。

### 8.4 `human_context.md` 的修正

`human_context.md` 不应该是“个人简历”，也不应该无限堆用户偏好。它应该变成 Cozmio Run Guide：

```markdown
# Cozmio Run Guide

## Current Goal
- body:
- source: user_declared | agent_inferred
- created_at:
- expires_at:
- evidence_refs:

## Interruption Preference
- tolerance: low | normal | high
- source:
- expires_at:

## Recent Working Context
- 带 timestamp/source_ref 的事实 bullet

## Stable Preferences
- 长期稳定偏好

## Project Operating Notes
- 项目稳定约束
```

语义边界要求：

- 用户明确声明的目标可以直接进入 prompt。
- 模型推断的目标必须带 `source=agent_inferred`、TTL 和 evidence refs。
- Rust 代码不能把窗口事实命名成 `user_intent`、`stuck`、`task_stage`。

### 8.5 Prompt 的修正

当前 prompt 的问题是把模型放在“是否打断用户”的窄位置。更合理的契约是：

```text
你是 Cozmio 的桌面工作助手。
你需要基于屏幕和事实材料，产出：
1. 你看到了什么。
2. 这可能如何帮助用户当前目标。
3. 如果现在不行动，原因是什么。
4. 只有当需要用户确认才能继续时，才调用 request_user_attention。
```

也就是说，不应该把“没有 tool call”当成失败。真正失败的是：没有把普通输出转成 observation / candidate_help / abstain_reason，并进入下一轮经验。

### 8.6 Sessions 页的修正

Sessions 页不是历史书，也不是 raw JSON viewer。它是训练场。

默认展示：

- Session 目标。
- 执行端。
- 发生了什么。
- Cozmio 做了什么。
- 结果如何。
- 用户可以如何反馈。

折叠展示：

- 原始 transcript。
- raw refs。
- stdout/stderr JSON。

必须新增：

- `有用`
- `没用`
- `修正`
- `转为评估样本`
- `转为记忆候选`

### 8.7 新主计划

完整 RP 计划已写入：

`docs/superpowers/plans/2026-05-11-closed-loop-repair-master-plan.md`

向量模型的专项设计已写入：

`docs/superpowers/specs/2026-05-11-vector-cognition-loop-design.md`

这里需要特别修正一个容易误判的点：向量模型不是“把 recall_active_by_text 换成 vector search”这么小的改动。它应该成为 Cozmio 的认知竞争层：

```text
当前现场
-> 召回历史 episode / 用户反馈 / 当前目标候选 / procedure / recovery / executor capability
-> 在 token 预算内竞争
-> 输出带 source_refs 的候选上下文
-> 进入模型判断
-> 用户或执行端反馈
-> 产生新的候选和 embedding
```

当前项目里的 Qwen3 embedding 脚本是手动迁移工具，不是产品运行时。CLI 和桌面 memory command 目前也有路径显式禁用了 embedding provider。因此“向量已接入”不能作为完成状态。

推荐第一刀：

1. RP-CL1 Prompt Output Contract
2. RP-CL10 UI Cleanup

先让产品停止展示 `no_tool_call_marker` / `0.00 confidence` 这类内部残留，再接 RP-CL2 / RP-CL6 打通向量召回和反馈学习。
