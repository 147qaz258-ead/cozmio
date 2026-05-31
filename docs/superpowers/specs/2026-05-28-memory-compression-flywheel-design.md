# Memory Compression Flywheel Design

Date: 2026-05-28
Status: Design
Type: Agent 系统型（单 Curator agent，从 world projection 读取屏幕活动事实，压缩成持久记忆 md 文件）
Scope: 桌面端 `cozmio/src-tauri/src/memory_curator/` 改造；world_projector 不改；前端不在范围

Anchors:
- `docs/superpowers/specs/2026-05-27-world-anchor.md` — 世界锚点（顶级）
- `docs/superpowers/specs/2026-05-25-bronze-silver-gold-anchor.md` — 数据层
- `docs/superpowers/specs/2026-05-21-memory-curator-design.md` — Curator 原设计
- `docs/superpowers/specs/2026-05-24-memory-curator-v2-flywheel-hardening-design.md` — Curator v2

---

## 0. 这份 spec 是什么

**记忆压缩飞轮的数据源切换 + 压缩机制设计。**

不是替换 Curator 原设计。是在它基础上做 3 处核心改动：

1. **数据源切换**：从 recall traces（聊天日志）→ world projection（屏幕活动事实）
2. **压缩机制**：引入 cursor 机制，增量消费 world projection，避免单次 ReAct 面对 15000+ events
3. **自我覆写**：新事实到来时，读旧记忆 → 合并 → 写更新版本（不是 append-only）

**为什么写这一份**：当前 Curator 每次 abstain（`reason: "no_op_gate"`），6 类 md 全空。根因是 Curator 读的是 recall traces（聊天日志），不是屏幕活动。用户的设计初衷是"记忆飞轮压根没打算按聊天来处理"。

---

## 1. 不可妥协原则（继承）

> **写入时只存事实；语义判断只在 agent 调用工具回答时由模型完成。**

本 spec 的 3 处改动严格遵守：

- **数据源切换**：world projection 只提供机械事实（timestamp, window_title, process, OCR text, frame_id）—— 不打 "user is working / browsing / coding" 任何语义标签
- **压缩机制**：cursor 是纯机械事实（已消费到第 N 个 event），不打 "important / trivial / noise" 标签
- **自我覆写**：模型决定什么该记住、什么该废弃，代码只做文件 I/O + cursor 更新

---

## 2. Reframing 讨论记录

### 当前 framing（用户原方案）
- 把 Curator 的数据源从 recall traces 切换到 world projection
- 隐含假设：单 agent 读 world projection 就能完成全部压缩
- 盲区：world/days 一天 15000+ events，一次 ReAct 循环读不完

### 替代 A：两层系统（抄 Claude Code）
- 核心：轻量提取（每会话末尾）+ 深度整理（定期 idle 时）
- 优势：轻量层实时反馈，深度层不抢资源
- 代价：两套 prompt + 两套触发逻辑

### 替代 B：单 Curator 读 world projection（选定方案）
- 核心：一个 agent，idle 时读 world/days，cursor 机制增量消费
- 优势：实现简单，一套代码，现有 Curator 形状
- 代价：需要 cursor 机制处理 15000+ events

### 替代 C：增量压缩
- 核心：每 N 分钟读 world projection 最新 M 个 events，增量压缩
- 优势：延迟低
- 代价：频繁调 ollama，资源竞争

### 决策
选定 B。理由：现有代码已经是这个形状，cursor 机制解决 15000+ events 问题，最小改动先跑通。A 过度设计，C 有资源竞争问题。

---

## 3. Agent 架构

### 3.1 形状：C（带工具的 agent）

单 agent + ReAct 循环。现有 Curator 已经是这个形状。

### 3.2 触发设计

```
Gate 1: idle >= 10 分钟（用户不活跃，对齐 Curator v2 spec §3.1）
Gate 2: world projection 累积 >= 100 events since last cursor（有新材料可压缩）
Gate 3: lock（防并发，沿用现有 consolidation_lock）
Gate 4: debounce（距上次 run >= 300 秒）
```

触发检查顺序：debounce → idle → events → lock（最便宜的先检查）。

### 3.3 上下文设计

**进模型的**：
- world projection 事实（timestamp, window_title, process, OCR text, frame_id）
- 现有 memory 文件列表（path, mtime, description from INDEX.md）
- memory INDEX.md 内容
- 触发事实（idle 时间、累积事件数、cursor 位置）

**不进模型的**：
- 代码合成的语义标签（FORBIDDEN_FIELDS 全部）
- "用户在做什么" 的代码推断
- 模型上次的输出
- recall traces（聊天日志）

**判断标准**：把上下文给一个不懂系统的人看，他能理解 = 语义；不能理解 = 程序结构。

### 3.4 System prompt

```
你是 Cozmio 的记忆整理器。

你的任务：观察屏幕活动事实，压缩成持久记忆文件。

判断标准：
- 模式是否重复出现？（同一应用/窗口/操作出现多次）
- 用户是否受益于记住？（下次类似场景能用上）
- 是否被更新事实否定？（新事实与旧记忆矛盾）

输出：
- 写 md 文件到 memory/{decisions,lessons,preferences,procedures,facts,open_questions}/
- 每个文件必须带 [frame_id:xxx] 或 [segment_id:xxx] 引用
- 使用 write_memory 或 supersede_memory 工具

不确定时：abstain，不写。宁可不记也不要记错。
```

### 3.5 工具列表（5 个）

| 工具 | 用途 | 输入 | 前提 | 用户确认 | 失败处理 |
|------|------|------|------|----------|----------|
| read_world | 读屏幕活动事实（带 cursor） | date, from_event_idx | 文件存在 | 否 | 报错 + abstain |
| read_memory | 读现有记忆文件 | path | 文件存在 | 否 | 报错 |
| grep_memory | 搜索记忆内容 | query | 目录存在 | 否 | 返回空 |
| write_memory | 写新记忆 | category, content, evidence_ref | 目录存在 | 否 | 报错 + abstain |
| supersede_memory | 废弃旧记忆 | path, reason, new_ref | 文件存在 | 否 | 报错 |

### 3.6 Cursor 机制

```
状态文件：%LOCALAPPDATA%\cozmio\memory_curator\world_cursor.json
内容：{ "date": "2026-05-28", "last_event_idx": 15240 }
更新时机：Curator 成功消费一批 events 后更新
作用：下次触发时从 cursor 位置继续读，不重复消费
```

代码逻辑：
1. 读 cursor 文件，得到 last_event_idx
2. 读 world/days/<date>.md，从 last_event_idx 开始读新 events
3. 将新 events 注入 Curator 上下文
4. Curator 完成后，更新 cursor 到最新消费位置
5. 如果 date 变了（跨天），cursor 重置为 0

### 3.7 与现有 Curator 的关系

| 组件 | 现有 | 改后 |
|------|------|------|
| trigger_monitor | trace tokens > 5000 | world events > 100 + idle > 10min |
| reactor | 读 recall traces | 读 world projection (via read_world tool) |
| tools | read_trace / read_memory / grep_memory / write_memory / supersede_memory | read_world / read_memory / grep_memory / write_memory / supersede_memory |
| consumption.jsonl | 记录每次 run | 不变 |
| cursor | recall trace cursor | world projection cursor |

**改动范围**：
- `trigger_monitor.rs`：改触发条件
- `reactor.rs`：改 read_trace → read_world
- `tools/`：新增 read_world 工具，移除 read_trace 工具
- `world_cursor.json`：新增 cursor 状态文件
- `system.md`：重写 prompt（从"读聊天记录"改成"读屏幕活动"）

---

## 4. 压缩飞轮生命周期

```
用户使用电脑
    ↓
fact_stream 记录窗口元数据（1Hz，Bronze 层）
screen_memory 记录帧 + OCR（Bronze 层）
    ↓
world_projector 生成 world/days/<date>.md（Silver 层，机械投影）
    ↓
Curator idle 时触发
    ↓
read_world 从 cursor 位置读新 events
    ↓
模型观察模式，决定是否写记忆
    ↓
write_memory / supersede_memory 写 md 文件（Gold 层）
    ↓
更新 cursor + consumption.jsonl
    ↓
Recall Agent 启动时 grep_memory 拿到记忆 → 答得更准
    ↓
飞轮闭环
```

---

## 5. 与 Claude Code 的对比

| | Claude Code | Cozmio |
|---|---|---|
| 记忆来源 | 用户对话 + 聊天记录 | 屏幕活动事实（world projection） |
| 输入 | session transcript JSONL | world/days/<date>.md |
| 轻量提取 | extractMemories（每会话末尾） | 不做（屏幕活动是连续流，没有"会话末尾"） |
| 深度整理 | autoDream（24h + 5 sessions） | Curator（idle + events） |
| 压缩方式 | 读旧 → 合并新 → 删矛盾 | 同 |
| 索引 | MEMORY.md（200 行上限） | INDEX.md（机械扫描） |
| 触发 | 时间 + 会话数 | idle + 事件数 |

**不抄的部分**：
- extractMemories（每会话末尾轻量提取）— 屏幕活动是连续流，没有"会话末尾"概念
- KAIROS daily-log 模式 — 不需要 append-only 日志 + 夜间 distillation，直接增量压缩

**抄的部分**：
- autoDream 的 4 阶段 prompt（orient → gather → consolidate → prune）
- cursor 机制（类似 Claude Code 的 lastConsolidatedAt）
- lock 防并发
- "读旧 → 合并新 → 删矛盾" 的覆写模式

---

## 6. 验证场景

### 场景 1：正常压缩
```
输入：world/days/2026-05-28.md 有 15000+ events，用户一天切换了多个应用
期望：memory/{procedures,preferences,facts}/ 目录下出现 md 文件
      文件内容包含 [frame_id:xxx] 引用
      consumption.jsonl 最后一条 actions 非空，abstain 为 null
判断：md 文件数 > 0 && 每个文件有 evidence_ref
```

### 场景 2：增量消费
```
输入：第一次 run 消费了 events 0-500，cursor 更新到 500
      第二次 run 触发，从 cursor 500 继续读
期望：第二次 run 不重复消费 0-500，只处理 500+
判断：read_world 的 from_event_idx == 500
```

### 场景 3：跨天
```
输入：日期从 2026-05-28 变为 2026-05-29
期望：cursor 重置为 0，开始消费新一天的 events
判断：world_cursor.json 的 date 更新，last_event_idx = 0
```

### 场景 4：自我覆写
```
输入：第一次 run 写了 "用户习惯用 Chrome 浏览器"
      第二次 run 发现用户切换到了 Firefox
期望：旧记忆被 supersede，新记忆写入
判断：旧 md 文件被标记为 superseded，新 md 文件存在
```

---

## 7. 不在范围（明确划线）

| 事项 | 处理方式 |
|---|---|
| 两层系统（extractMemories + autoDream） | 未来阶段，先跑通单层 |
| 前端"记忆查看"UI | 独立 spec |
| Recall Agent 的 presence injection | 独立 spec（世界锚点 §4） |
| INDEX.md 自动重建 | Curator v2 spec 已覆盖 |
| 跨天自动压缩旧天数据 | 未来阶段 |
| 向量检索 / embedding | YAGNI；md + grep 已足够 |

---

## 8. 与既有 spec 的关系

本 spec 不替换任何已有 spec，是增量改动：

- **世界锚点 (2026-05-27)**：本 spec 实现了"较久前"圈层的压缩机制，但不实现"此刻/不久前"的 presence injection
- **Bronze/Silver/Gold (2026-05-25)**：本 spec 的 read_world 读 Silver 层（world projection），写 Gold 层（memory md）
- **Memory Curator (2026-05-21)**：本 spec 改 Curator 的数据源 + 触发条件，不改工具集结构
- **Curator v2 (2026-05-24)**：本 spec 实现了 idle-based trigger，对齐 v2 spec §3.1

---

## 9. 已知限制

1. **单次 ReAct 的 event 上限**：world projection 一天 15000+ events，单次 ReAct 读不完。cursor 机制解决了增量消费，但单次 run 的 batch size 需要调参（当前建议 100-500 events）。

2. **OCR 质量依赖**：Curator 压缩质量取决于 OCR 数据质量。如果 OCR 数据稀疏或噪声大，Curator 可能持续 abstain。

3. **模型能力限制**：qwen3-vl:4b 可能仍然过于保守（对 NO-OP gate）。如果持续 abstain，需要调 prompt 或换模型。

4. **没有轻量提取**：屏幕活动是连续流，没有"会话末尾"概念，所以不做 extractMemories。这意味着实时性不如 Claude Code。

---

## 10. Success Picture

### 主路径
1. 用户一天使用电脑，切换了多个应用（Chrome、VSCode、PowerPoint）
2. Curator 在用户不活跃 10 分钟后自动触发
3. Curator 从 world projection 读取最近的屏幕活动 facts
4. Curator 观察到模式："用户在 Chrome 和 VSCode 之间频繁切换，可能是调试 Web 应用"
5. Curator 写入 `memory/facts/web-debugging-session.md`，内容包含 [frame_id:xxx] 引用
6. consumption.jsonl 记录：actions 非空，abstain 为 null
7. 下次用户问"我刚才在做什么"，Recall Agent grep_memory 命中这个文件，给出有引用的答案

### 边界场景
- world projection 没有新 events（cursor 已到最新）→ Curator 不触发，不浪费资源
- OCR 数据稀疏 → Curator 看不到有意义的模式 → abstain（正常行为）
- 用户不活跃超过 1 小时 → Curator 正常触发，处理累积的 events

### 失败场景
- ollama 不可用 → Curator 触发但模型调用失败 → consumption.jsonl 记录 abstain: model_call_failed
- world projection 文件损坏 → read_world 返回错误 → Curator abstain
- lock 被占用 → Curator 跳过本轮，等下次 idle

### 不属于这次的
- Presence injection（此刻/不久前的实时注入）— 世界锚点 §4，独立 spec
- 两层系统（extractMemories + autoDream）— 未来阶段
- 前端记忆查看 UI — 独立 spec

---

## 11. 维护规则

**改 spec 触发条件**：
- 触发条件（idle 时间、events 阈值）需要调参
- 工具集需要增减
- cursor 机制需要改变
- 与其他 spec 的从属关系变化

**不触发改 spec 的事**：
- 具体 prompt 文本调整 → 改 system.md
- 工具实现细节 → 改对应 Rust 文件
- 触发条件的具体数值 → 改 trigger_monitor.rs 常量
- 评测维度调整 → 改 eval 对应 plan

---

## 12. 状态机

| 状态 | 触发 |
|---|---|
| Draft（当前） | 主 agent 起草，等用户首读 |
| Active | 用户接受全文 |
| Amended | 用户修订过的版本 |
| Superseded | 由更高级别 spec 替代 |
