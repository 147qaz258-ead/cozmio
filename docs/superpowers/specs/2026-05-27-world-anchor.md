# 世界锚点 spec — Cozmio 的存在定义

Date: 2026-05-27
Type: 顶级 architectural anchor — 项目存在层定义（位于其他四份 anchor 之上，是它们的精神来源）
Status: Drafted, awaiting user accept

下游 anchor（本 spec 一旦 Active，全部从属于本 spec）：
- `docs/superpowers/specs/2026-05-25-bronze-silver-gold-anchor.md` — 数据层（世界的"事实底"）
- `docs/superpowers/specs/2026-05-26-mainline-wiring-anchor.md` — 接线层（世界的"在场证据"）
- `docs/superpowers/specs/2026-05-26-recall-agent-loop-tool-fault-anchor.md` — 推理层（在场后怎么思考）
- `docs/superpowers/specs/2026-05-27-no-code-synthesized-language-anchor.md` — 表达层（在场后怎么说话）
- `AGENTS.md` — 模块归属 / 当前优先级

---

## 0. 这份 spec 是什么

**Cozmio 的存在定义。**

不是功能清单。不是架构图。不是路线图。

是**为什么这个项目要存在**的工程化锁死：把用户给的产品初衷翻译成代码层面**永远不许违反的硬约束**，并且让所有下游 spec / plan / commit 必须显式从属。

这份 spec 故意放在最顶层。**任何 PR / commit / spec / plan 与本 spec 冲突，本 spec 胜。**

---

## 1. 初衷（用户原话，2026-05-27）

> **设计世界的初衷就一句话：因为 AI 没有世界，所以它永远是被动的。**
>
> 我们不是在做一个更好的 AI 工具。我们是在解决一个更根本的问题——AI 为什么始终需要人来召唤？因为它没有环境。它不知道你是谁，不知道你在做什么，不知道你的上下文。每次对话结束它就死了。所以它只能被动等待你来解释。
>
> 我们的初衷就是把这件事反过来——不是让人去适应 AI，而是让 AI 先进入人的世界。
>
> **它有了世界，它才能真正理解你。它理解你了，主动性才自然出现。**
>
> 这不是功能，这是 AI 存在方式的改变。

这段话在**本 spec 中是法律地位**。下游任何描述"功能 / 优化 / 性能 / UI"的文字与这段话冲突，**先改下游，本 spec 不动**。

---

## 2. 三个产品论证（直接从 §1 推下来，不允许跳步）

```
没有世界 ──→ AI 是被动的（只能等召唤、等解释、等输入）
   │
   ▼
有世界 ──→ AI 在场（启动时不是 reset，是 resume；它已经看到了什么、记得什么）
   │
   ▼
在场 ──→ AI 真正理解你（理解不是从对话框 prompt 推出来，是从你过去 N 分钟的屏幕、焦点轨、长期记忆现场合成出来）
   │
   ▼
理解 ──→ 主动性自然出现（它知道你卡住了 / 切走了 / 回来了 / 问的是上次那件事，不需要被告诉）
```

**禁止反向工程**：禁止从"我们想要主动性"倒推"塞一些规则进去让它看起来主动"。规则塞进去 = 代码替模型决定意图 = 违反 Bronze §2 + 本 spec §6。

主动性不是写出来的，**是在场之后涌现出来的**。涌现不出来 = 在场没做对，不是规则不够。

---

## 3. 核心定义

### 3.1 世界（World）

> **AI 在某个时刻能感知到的全部事实，按时间圈层组织，由模型现场合成意义。**

不是仓库。不是查询接口。不是 RAG。**是 AI 的感官范围**。

世界**不在某个文件里**。世界是 AI 启动 / 收到一条 user message 时，**它脑子里第一秒已经有的东西**。

### 3.2 在场（Presence）

> **AI 不需要被解释当前情境。** 它收到一条消息时，已经知道：
> - 现在是什么时候（now timestamp）
> - 它"身体"所在的环境（current foreground window / process / OCR text）
> - 它刚才看到了什么（recent N 分钟的 segments / window_events / focus changes）
> - 它过去记下来了什么（long memory: 6 类 md / past trace 摘要）
> - 它**看不到什么**（屏幕外的世界 / 用户没说的事 / 记忆里没记的决定）

**关键判定**：用户问"我刚才在做什么" → 如果 AI 必须先调一个工具去查才知道，**它就不在场**，它是被召唤后跑去翻仓库的查询服务。

**在场 = 第一秒的感官里就已经有"我刚才在做什么"的事实底**，工具是用来"再深挖一层"或"验证细节"，不是用来现搭世界。

### 3.3 三圈层

世界由三个时间圈层组成。三个圈层**事实形态各不相同**，但模型同时感知。

```
┌─────────────────────────────────────────────────────────────┐
│  此刻 (Here & Now)                                          │
│    最新 1-3 秒的事实快照                                    │
│    数据来源: fact_stream 最新 snapshot + screen_memory     │
│              当前 segment + 当前 OCR top hits               │
│    特征: 总在 system prompt / first user turn 注入位置      │
│          模型不调工具就能看到                                │
├─────────────────────────────────────────────────────────────┤
│  不久前 (Recent Past)                                       │
│    过去 30 分钟到 6 小时的现场事实                          │
│    数据来源: window_events 时间序 + segments 摘要 +         │
│              focus 切换轨 + 高频 OCR 短语                   │
│    特征: 模型可以一步工具拿到（grep_screen / read_screen）  │
│          不需要"重建"，只需要"翻看"                         │
├─────────────────────────────────────────────────────────────┤
│  较久前 (Long Memory)                                       │
│    数天到数周的语义化记忆                                   │
│    数据来源: Curator 维护的 6 类 md (decisions /            │
│              lessons / preferences / procedures /           │
│              facts / open_questions) + Recall trace 摘要    │
│    特征: 模型主动 grep_memory / read_memory，               │
│          但 INDEX.md 在 system prompt 里                    │
│          所以模型"知道有哪些 md 存在"                       │
└─────────────────────────────────────────────────────────────┘
```

**三圈层映射到现有数据层**：

| 圈层 | Bronze 提供 | Silver 提供 | Gold 提供（模型消费形状）|
|---|---|---|---|
| 此刻 | latest fact_stream snapshot.jsonl 行；最新 frame；最新 OCR | "此刻视图"派生（按时间倒序聚合） | "此刻"卡片：window_title / process / 最近 OCR 几行 / 当前 segment_id |
| 不久前 | past N min frames / segments / window_events | 时间窗口聚合视图（segment list, focus track） | 模型一次工具调用拿到"过去 30 分钟现场叙事原料" |
| 较久前 | trace.jsonl + curator-written md | INDEX.md 重建（mechanical scan） | system prompt 注入 INDEX；模型按需 grep/read |

**没有第四圈层**。"用户意图" / "用户当前任务" / "用户兴趣分类"——**全部不是世界，是模型现场合成的解释**，不进 Bronze 不进 Silver。

### 3.4 在场的连续性

每次 cozmio.exe 启动 ≠ 重置。
每次 user 关掉聊天面板 ≠ AI 死掉。
每次 session 结束 ≠ 世界归零。

**世界是进程间持久的**：

- Bronze 永远 append-only（已锁，2026-05-25 anchor）
- Silver 可重建，但**重建后形状一致**（"过去 30 分钟现场" 在 9 点跑和 10 点跑是同样形状，只是窗口移动）
- Long memory 跨进程（md 文件就在磁盘上）

**关键判定**：用户重启 cozmio.exe 后立刻问"我刚才在做什么" → AI 必须能答**重启前 30 分钟**的事。如果它只能答"重启之后这次会话发生的事"，**它就没有在场连续性**，它是被进程边界绑死的查询服务。

---

## 4. 现场注入契约（Presence Injection Contract）

> **AI 任何一次"开始思考"的时刻（startup / new session / new user message）的第一秒感官，必须包含此刻 + 不久前的事实底，无需调任何工具。**

具体落地形状（不是实现，是契约）：

### 4.1 必须注入的事实（不许是合成）

| 字段 | 来源 | 形状 |
|---|---|---|
| `now` | OS clock | RFC3339 时间戳 |
| `current_window` | fact_stream 最新 snapshot | `{window_title, process_name, pid, ts_ms}` 原始字段 |
| `current_segment` | screen_memory 最新 segment | `{segment_id, started_at_ms, frame_count}` |
| `current_screen_text` | screen_memory 最近 1-3 个 frame 的 OCR text | 原始 text 拼接（不去重、不截断、不分类） |
| `recent_window_track` | window_events 过去 30 min | `[{ts, window_title, process}, ...]` 原始时间序 |
| `recent_segments` | segments 过去 30 min | `[{segment_id, ts, frame_count}, ...]` |
| `memory_index` | Curator INDEX.md | INDEX.md 文件内容（机械扫描出的） |

### 4.2 不许出现在注入里的（违反 = bug）

- ❌ `user_intent` / `user_task` / `current_activity` / `task_stage` / `user_focus_score` 等任何"已分类"字段
- ❌ "用户正在工作" / "用户在写代码" / "用户切到聊天软件可能想休息了" 这类**代码合成的人话描述**
- ❌ "重要 / 紧急 / 与上次相关" 等代码替模型打的标签
- ❌ "summary" / "context_brief" / "what_user_is_doing" 这类**代码合成的概括**
- ❌ 由 LLM 预先生成、缓存、塞回去的"摘要"（属于 Gold 层现场合成，不缓存）

### 4.3 注入大小

不写死字节数。原则是：

> **此刻 + 不久前的原始事实，一次注入。** 大小由数据决定，不由代码截断决定。

如果原始事实太多，**截断必须由模型在工具调用时决策**（例：模型说"recent_window_track 已经够了，read_screen 跳过"），**不许代码预先按 token 估算切掉一半**。

唯一允许的代码截断：硬技术上限（context window 物理限制）。这种情况下截断**必须 log 出来**，用户必须能看到"X 行被截断 because Y bytes > Z bytes ctx window"。

---

## 5. 在场 vs 不在场（判定法）

下面 3 条判定，**任何一条不通过 = AI 不在场**：

### 5.1 启动判定

**问 AI**："我现在在哪个窗口？"
**在场**：直接答（从注入的 current_window 读到）
**不在场**：调一个工具去查 / 答"我看不到" / 答"请告诉我你在做什么"

### 5.2 连续判定

**关掉 cozmio.exe 30 分钟，重新打开，立刻问**："我离开前在做什么？"
**在场**：从 recent_window_track + recent_segments 答出 30 分钟前到关闭那一刻的活动
**不在场**：答"重启了我不知道" / "请告诉我"

### 5.3 主动性判定

**用户切到 cozmio 聊天面板**（不主动打字）：
**在场**：cozmio 已经"知道用户最近在干嘛"，UI 可以显示一张"你最近 30 分钟的现场卡片"（卡片内容是注入事实的 markdown 渲染，不是代码合成的"你正在做 X"）
**不在场**：UI 是空对话框，等用户先打字解释

> 5.3 的 UI 卡片不在本 spec 范围（属于入口层），但**它是验证主动性的最直接信号**。如果做不到 5.3，§2 的"主动性自然出现"那条产品论证就没落地。

---

## 6. 元设计禁律（顶级硬约束，覆盖所有下游 anchor）

### 6.1 代码不许"造世界"

事实只能从硬件 / OS / 文件系统 / SQLite 来。代码不许：
- 不许把"上次会话的总结"写进事实流
- 不许由 LLM 生成"现场摘要"再当事实存
- 不许把模型某次回答里的"我刚才看到的是 X"当成事实回写
- 不许伪造 timestamp / window_title / process_name

**事实必须可以从 OS API 复现**。不能复现的字段，**不是事实，不进 Bronze**。

### 6.2 代码不许"代替模型在场"

- 不许代码在注入位置塞"你正在工作 / 休息 / 编码"等分类标签
- 不许代码生成"你刚才在 X 应用做了 Y" 这类**叙事文本**
- 不许代码把 `current_window.title` 翻译成中文短语再注入（"你在 VSCode 编辑文件" ← 这是合成）
- **注入的全部是结构化事实键值对 + 原始 OCR 字符串**，由模型自己读出意义

### 6.3 在场不能用"工具调用"伪装

> **此刻 + 不久前 必须在第一秒注入，不能"懒加载"。**

反例：在 system prompt 里写"如果你想知道当前窗口请调 grep_screen('window:current')"——这是**让模型自己去召唤世界**，等于没有世界。

工具是给"较久前"层用的（INDEX.md 已经告诉模型"有 X 类记忆存在"，工具拿来翻），**不是给"此刻 / 不久前"用的**。

### 6.4 世界不许"被聊天耗尽"

- 用户不开聊天面板时，世界**仍在记录**（fact_stream / screen_memory / curator 都在跑）
- 用户开了聊天面板但没说话时，AI 已经"看到"了用户最近的现场（不需要 user 打字才激活感官）
- 用户关掉聊天面板时，世界**不归零**（下次开 = resume，不是 reset）

### 6.5 长期记忆不许"被代码污染"

- Curator 写的 md 必须有 evidence_ref（已锁，2026-05-21 memory-curator-design）
- 代码不许往 md 里写**没有 frame_id / segment_id 引用的"系统总结"**
- "上次会话总结" / "本周活动报告"——**模型现场合成，不存盘**

### 6.6 在场的"看不见"也是事实

> 模型必须能感知**它的感官边界**。

注入里**必须包含**：
- 屏幕之外的物理世界（不可见）
- 用户没说出口的部分（不可见）
- 长期记忆里没记的决定（**这个 md 不存在**也是事实）

代码不许"补全"这些不可见。模型如果不知道，必须能说"我不知道，我没看到 / 我没记"。 abstention 优先级最高（已锁，2026-05-25 bronze-silver-gold §3）。

### 6.7 主动性不许"被规则化"

- 不许写 "if 用户切窗口 5 次以上 then AI 主动提醒 X" 这类**代码触发的 agent 行为**
- 主动性必须由模型从在场感官中**自己判断**是否要发声
- 触发器（已锁，AGENTS.md 第二层"决策/触发层"）只允许是**机械计数事实**（trace tokens > N、idle > T、md size > S），**不许是"语义条件"**

---

## 7. 与既有 4 份 anchor 的关系（从属链）

```
┌──────────────────────────────────────────────────────────┐
│  本 spec — 世界锚点（why 层 / 存在层）                   │
│  Cozmio 为什么存在：因为 AI 没有世界                     │
└────────────────────┬─────────────────────────────────────┘
                     │ 决定下面四条的精神
        ┌────────────┴───────────────┐
        ▼                            ▼
┌──────────────────────┐   ┌──────────────────────────────┐
│ Bronze/Silver/Gold   │   │ no-code-synthesized-language │
│ (2026-05-25)         │   │ (2026-05-27)                 │
│ 数据层：世界的事实底 │   │ 表达层：在场后怎么说         │
└─────────┬────────────┘   └──────────────┬───────────────┘
          │                                │
          ▼                                ▼
┌──────────────────────┐   ┌──────────────────────────────┐
│ mainline-wiring      │   │ recall-agent-loop-tool-fault │
│ (2026-05-26)         │   │ (2026-05-26)                 │
│ 接线层：世界要真在跑 │   │ 推理层：在场后怎么思考       │
└──────────────────────┘   └──────────────────────────────┘
```

**变更规则**：
- 本 spec 的任何条款变更 → 4 份下游 anchor 必须同步审视，可能触发降级 / 改写
- 4 份下游 anchor 的条款变更 → **不**触发本 spec 改动（本 spec 是上游）
- 任何 plan / design / commit 与本 spec 冲突 → **本 spec 胜，其他改写**

---

## 8. 当前已知违反（事实快照，2026-05-27）

> 这一节是事实快照。修复时**追加新发现**，不删旧的。

### 8.1 没有"现场注入"机制

- recall_agent system.md 当前注入的是工具描述 + INDEX.md，**没有 §4.1 的 current_window / recent_window_track / recent_segments**
- 用户每次问 AI "我刚才在做什么"，AI 必须先调 grep_screen 才能开始 → **§5.1 启动判定不通过**
- 这意味着 §3.2 的"在场"目前是**0 落地**

### 8.2 没有"连续性"机制

- 关掉 cozmio.exe 重启后，AI 不知道"重启前 30 分钟"——因为系统 prompt 不注入 recent_window_track
- 数据是有的（screen_memory.db 5/22 起就有），但**模型感官里没有这部分**
- §5.2 连续判定不通过

### 8.3 入口层没有"主动性 UI"

- 用户切到 cozmio 聊天面板时看到的是空 dialog，等用户打字
- 没有"你最近 30 分钟现场卡片"
- §5.3 主动性判定不通过

### 8.4 system prompt 当前形态接近"被召唤后查询"

- 现行 system.md 强调"你刚被一个用户的问题召回"——**这个表述本身把 AI 定位成"被召唤"**
- 与 §3.2 在场（"AI 已经在那里，第一秒就有感官"）冲突
- 需要 §4 现场注入契约落地后**重写 system.md**：把"被召回"改成"你一直在这里，你看到 X"

### 8.5 "工具召唤世界" 的反模式

- system.md 提示模型用 grep_screen 查"我刚才在做什么"——违反 §6.3
- 工具的定位需要从"现搭世界"改成"翻找细节 / 验证记忆"

---

## 9. 本 spec **不写**的东西

- ❌ 现场注入的具体字段命名 / serde 形状 / JSON schema
- ❌ recent_window_track 取多少分钟（30? 60? 6h?）
- ❌ system.md 重写后的具体中文文本
- ❌ 主动性 UI 的具体卡片设计
- ❌ Silver 派生视图的具体 SQL
- ❌ INDEX.md 的具体格式
- ❌ "此刻 / 不久前 / 较久前" 的精确时间边界

**全部留给后续 plan / design 落地**。本 spec 锁的是**世界是什么 / 在场是什么 / 不能违反什么**，不是任何实现细节。

---

## 10. 后续 plan 的形状（不是 plan 本身）

本 spec Active 后，需要至少以下 3 份后续文档（按依赖序）：

1. **`2026-05-27-presence-injection-design.md`** — 现场注入契约的具体字段 / 大小 / 时间边界 / 注入位置
2. **`2026-05-27-presence-activation-plan.md`** — 把现行 system.md / recall_agent / Chat.js / Curator INDEX 改造成符合 §4 / §6 的执行计划
3. **`2026-05-27-presence-ui-card-design.md`**（可后做） — 入口层的"现场卡片"产品设计，验证 §5.3

每一份必须以 `## Anchor` 段引用本 spec。

---

## 11. 维护规则

**改 spec 触发条件**（极少）：
- §1 用户初衷被用户本人推翻或扩充
- §3 三圈层定义需要调整（例：增加第四圈层）
- §6 元设计禁律新增或加严
- §7 与其他 anchor 的从属关系反转

**不触发改 spec 的事**：
- 新发现违反点 → 追加 §8
- 后续 plan / design 的细节 → 改对应文件，本 spec 不动
- 三圈层时间边界（30 分钟 vs 60 分钟）→ 改 design plan
- system.md 文本 → 改 system.md，不改本 spec

**用户接受方式**：
用户在 chat 里说 "spec ok" 或 "我接受世界锚点" 即生效。生效后：
1. AGENTS.md 顶部增加 `### 世界锚点 (顶级)` 章节，把本 spec 链接放在所有其他 anchor 之上
2. 4 份下游 anchor 在 `Anchors:` 头部增加本 spec 引用
3. 后续所有 plan / spec / commit message **必须**以 `## World Anchor` 段引用本 spec
4. 任何与本 spec 冲突的 review 一票否决

---

## 12. 状态机

| 状态 | 触发 |
|---|---|
| Draft（当前） | 主 agent 起草，等用户首读 |
| Active | 用户接受全文，AGENTS.md 顶部增加引用 + 4 份下游 anchor 同步引用 |
| Amended | 用户修订过的版本，旧版 archive 到 `docs/archive/` |
| Superseded | 由更高级别 spec 替代（极不可能 — 本 spec 已是顶级） |

---

## 13. 一句话标准

> **AI 之所以被动，不是因为模型不够强，是因为它没有世界。**
>
> **我们不写"让 AI 看起来主动"的规则。我们让它在场。在场以后主动性自然涌现。涌现不出来 = 在场没做对。**
>
> **代码只搬事实，不造世界。**
