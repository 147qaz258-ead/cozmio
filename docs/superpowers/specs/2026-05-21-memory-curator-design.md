# Memory Curator Agent (长期记忆飞轮) - Phase 2 Design

Date: 2026-05-21
Status: Design
Type: Agent 系统型（独立后台 agent，通过累积触发条件启动，自主维护用户长期记忆 md 文件，飞轮 5 步在其 ReAct 循环中自然涌现）
Scope: 桌面端 `cozmio/src-tauri/` 新增 `memory_curator` 模块；扩展 `recall_agent` 增加 read-only memory 工具；新增独立 ollama 调用通道；前端不在范围

---

## 0. 不可妥协原则（贯穿全文）

> **写入时只存事实；语义判断只在 agent 调用工具回答时由模型完成。**

继承自前 3 份 spec。具体落到本 spec：

- **代码层**只做触发器监控（事实数字判断：trace 大小、用户 thumbs_down 出现、md 文件大小）+ Curator agent 进程编排 + ledger 写入；**不打任何语义标签**
- **Curator agent 模型**是唯一允许产生记忆语义的位置——它在 ReAct 循环中决定写什么、改什么、废弃什么
- **Trace log 永远 append-only**——Curator 不修改 trace；trace 是 Recall agent 的事实流，不可变
- **Memory md 文件**——Curator 可读可写，但任何写入必须含 `[frame_id:...]` 或 `[segment_id:...]` evidence ref（CI 静态扫描）
- **CI 静态检查**沿用前 3 份 spec 的 `FORBIDDEN_FIELDS` 列表

---

## 1. 范围

### 1.1 在范围内

- Memory Curator Agent（独立 system prompt，独立 ollama 调用，独立 ReAct 循环）
- 累积触发器（trace token / thumbs_down / md 文件大小三条件任一满足即启动）
- 长期记忆 md 文件结构（6 类固定 top-level 目录）
- 飞轮 5 步在 Curator 内部自然涌现（write / update / supersede / upgrade-to-skill / self-correct）
- Curator 工具集（5 个：read_trace / read_memory / grep_memory / write_memory / supersede_memory）
- Recall agent 扩展（增加 2 个 read-only memory 工具：read_memory / grep_memory）
- Consumption Ledger（独立 jsonl，记录 Curator 每次跑了什么、产出什么）
- 旧 4 个 memory 模块的命运分类（保留运动部件 / 砍触发机制）

### 1.2 不在范围内（明确划线）

| 事项 | 处理方式 |
|---|---|
| 前端"记忆查看"UI | 独立 spec |
| 用户主动"记下来"指令（手动触发 Curator） | Phase 2.5；本期纯自动 |
| Curator 训练 / 微调 | Phase 3；本期用现成 qwen3-vl 8B |
| 跨设备 memory 同步 | 永远不在 Phase 1/2；纯本地 |
| Memory 加密 | Phase 3；本期 md 文件明文（用户可读可改是优势） |
| Curator 内部多 sub-agent 协作 | 永远 YAGNI；Curator 是单 agent，多 sub-agent 违反 OSWorld-MCP 极简原则 |
| 主动提醒（Curator 决定要 push 给用户） | 永远不在飞轮范围；Curator 只改 md，不主动叫醒用户 |
| Memory 之间的图谱化 / 向量化 | YAGNI；md + grep 已足够；未来再考虑 |

### 1.3 与前 3 份 spec 的关系

```
                      Layer A: Evidence Store（已实现 + 已设计）
                      └─ fact_stream + screen_memory
                                    │
                                    │ 提供 5 个 read-only 工具
                                    ▼
                      Layer B: Recall Agent（已设计）
                      └─ recall_agent
                              ├─ 写 trace log（append-only）
                              └─ 本 spec 扩展：增加 read_memory + grep_memory 2 个 read-only 工具
                                    │
                                    │ Curator 后台读 trace
                                    ▼
                      Layer C: Memory Curator Agent（本 spec）
                      └─ memory_curator
                              ├─ 读 trace + 读 memory + 写 memory
                              └─ 演化 ~/.cozmio/memory/*.md
                                    │
                                    │ md 文件演化后
                                    ▼
                      下次 Recall 启动 → grep_memory 拿到旧记忆 → 答得更准
                                    │
                                    └─ 飞轮闭环
```

---

## 2. 总体架构

```
┌────────────────────────────────────────────────────────────────┐
│                       桌面端 (Rust / Tauri)                    │
│                                                                │
│  ┌────────────────────────────────────────────────────────┐   │
│  │  recall_agent (前 spec) — "Wake Agent"                 │   │
│  │  · 工具集（7 个）：                                    │   │
│  │      search_ocr, list_segments, read_segment,          │   │
│  │      get_screenshot, get_neighbors,                    │   │
│  │      read_memory (新增), grep_memory (新增)            │   │
│  │  · 写权：只写自己的 trace log；不写 memory             │   │
│  │  · 上下文：当前会话 chat_history                       │   │
│  └────────────────────────────────────────────────────────┘   │
│                            │                                   │
│                            │ 留下 jsonl trace                  │
│                            ▼                                   │
│         ~/.cozmio/recall_agent/traces/<date>/<sid>.jsonl       │
│                                                                │
│  ┌────────────────────────────────────────────────────────┐   │
│  │  memory_curator::trigger_monitor (本 spec)             │   │
│  │  事实数字监控：每 60 秒一次                            │   │
│  │  · 累积未消费 trace token > 5000 ?                     │   │
│  │  · trace 中出现 thumbs_down/follow_up ?                │   │
│  │  · 任一 md 文件 > 8000 tokens ?                        │   │
│  │                                                        │   │
│  │  任一为真 → 启动 Curator Agent                         │   │
│  └────────────────────────────────────────────────────────┘   │
│                            │                                   │
│                            │ 启动                              │
│                            ▼                                   │
│  ┌────────────────────────────────────────────────────────┐   │
│  │  memory_curator (本 spec) — "Dream Agent"              │   │
│  │  · system prompt：飞轮 5 步 + 硬规则                   │   │
│  │  · 模型：qwen3-vl 8B (复用 ollama)                     │   │
│  │  · ReAct 预算：30 步（比 Recall 8 步宽）               │   │
│  │  · 工具集（5 个）：                                    │   │
│  │      read_trace,                                       │   │
│  │      read_memory, grep_memory,                         │   │
│  │      write_memory, supersede_memory                    │   │
│  │  · 上下文：本次触发的 trace 切片 + 相关 md             │   │
│  └────────────────────────────────────────────────────────┘   │
│                            │                                   │
│        ┌───────────────────┴───────────────────┐               │
│        │                                       │               │
│        ▼                                       ▼               │
│   ~/.cozmio/memory/                   ~/.cozmio/memory_curator/│
│   ├── decisions/                      └── consumption.jsonl   │
│   ├── lessons/                          (Curator 每次跑       │
│   ├── preferences/                       什么、产出什么)      │
│   ├── procedures/                                              │
│   ├── facts/                                                   │
│   └── open_questions/                                          │
│                                                                │
└────────────────────────────────────────────────────────────────┘
```

**严格的层间约束**：
- Recall 不调 Curator；Curator 不调 Recall——两者通过文件系统间接协作
- Curator 不能并发跑多个实例（单进程 mutex）
- Curator 启动时如果 Recall 正在用 ollama → Curator 等到 Recall 释放（ollama 单模型不支持真并发）
- Curator 跑完写 consumption.jsonl，下次启动从 ledger 算未消费部分

---

## 3. Module 1: 触发器（Trigger Monitor）

### 3.1 触发条件

每 60 秒 tick 一次，**任一为真即启动 Curator**（不是全部为真）：

| 条件 | 阈值 | 数据来源 |
|---|---|---|
| 累积未消费 trace token | > 5000 | 扫 traces/ 目录所有 jsonl，扣除 consumption.jsonl 已记录的 cursor，统计剩余 token |
| 高优先级反馈出现 | trace 中出现 `event:user_feedback, feedback:thumbs_down` 或 `feedback:follow_up` | 读 trace 文件 |
| 任一 memory md 文件大小 | > 8000 tokens（按 char_count / 4 估算） | `~/.cozmio/memory/**/*.md` 文件 stat |

### 3.2 触发去抖

- 同一触发条件在 5 分钟内只能启动 Curator 一次（避免 ollama 资源占用过频繁）
- 如果 Curator 上次启动距今 < 5 分钟 → 跳过本次 tick，但记录 `trigger_skipped` log（事实记录）

### 3.3 触发完全不打扰用户

- Curator 启动 / 跑完 / 失败 → **不弹窗、不通知、不在 UI 显示**
- 用户唯一的感知是：下次开对话框时 Recall 给出的回答更准（因为 memory md 已被更新）
- 这是后台 daemon 应有的行为——飞轮自动转，不打扰用户

### 3.4 触发实现

```rust
// memory_curator/trigger_monitor.rs
async fn trigger_loop() {
    loop {
        tokio::time::sleep(Duration::from_secs(60)).await;
        if curator_recently_ran() { continue; }
        if let Some(reason) = check_triggers() {
            spawn_curator(reason).await;
        }
    }
}

fn check_triggers() -> Option<TriggerReason> {
    if pending_trace_tokens() > 5000 {
        return Some(TriggerReason::TraceAccumulated { tokens: ... });
    }
    if has_unprocessed_negative_feedback() {
        return Some(TriggerReason::HighPriorityFeedback { count: ... });
    }
    if let Some(file) = oversized_memory_file() {
        return Some(TriggerReason::MemoryFileOversized { path: file, tokens: ... });
    }
    None
}
```

---

## 4. Module 2: Memory 文件结构

### 4.1 顶层固定 6 个目录

```
~/.cozmio/memory/
├── decisions/           # 用户已做出的决定（spec/路线/选型）
├── lessons/             # 错误/教训/"下次别这样"
├── preferences/         # 用户工作偏好（编辑器/语言/工作流）
├── procedures/          # 做某件事的步骤（agent 反复用过的流程）
├── facts/               # 关于项目/工具/环境的客观事实
└── open_questions/      # 还没结论的问题（agent 标记"以后回来想"）
```

**Curator 不能创建新顶层目录**——只能在这 6 个内创建子文件 / 子目录。

### 4.2 单个 md 文件的内部约定

```markdown
# <一句话标题>

<正文，可多段>

**证据**：
- [frame_id:01HX...] @ 2026-05-21 14:21:35
- [segment_id:01HX...] @ 2026-05-21 14:28:00

**置信度**：0.78

**状态**：proposed | accepted | superseded_by:<path>

**更新历史**：
- 2026-05-21 14:30:00 created by curator (run_id: 01HX...)
- 2026-05-22 09:15:00 updated by curator (run_id: 01HX...): <reason>
```

**关键约束**：
- 这是 markdown 内部约定，不是代码强制 schema——Curator 可以在 prompt 里被教这个格式，但运行时不解析字段（避免代码做语义判断）
- 唯一被代码扫描的：是否含有至少一个 `[frame_id:` 或 `[segment_id:` 标记——这是 evidence_ref 硬规则的实现

### 4.3 命名约定（Curator 自由决定子目录名）

例：
```
decisions/2026-05-21-screen-memory-vs-agent-os.md
lessons/debugging-rust-async-deadlock.md
preferences/work-habits.md
procedures/cozmio-spec-creation-flow.md
facts/qwen3-vl-8b-tool-calling-quirks.md
open_questions/should-we-do-mcp-server.md
```

文件名完全由 Curator 决定——它可以用日期前缀、用主题词、可分子目录（如 `decisions/cozmio/...`）。

### 4.4 不允许的操作

- ❌ 真删除 md 文件——只能 supersede（在文件里标 `状态：superseded_by:<新路径>`）
- ❌ 改老条目内容——只能 supersede 旧文件 + 写新文件 + 在新文件里用 evidence_ref 引用旧 frame_id
- ❌ 写非 6 类目录的文件
- ❌ 写不带 evidence_ref 的内容

### 4.5 git 自动版本化

`~/.cozmio/memory/` 自动 git init，Curator 每次写完 → 自动 git commit（commit message: "curator run <id>: <changes summary>"）

意义：
- 即使 Curator 写错了，用户能 git diff / git revert
- 用户可以审阅 Curator 的演化历史
- 是天然的训练数据（每个 commit 是一次 agent 决策）

---

## 5. Module 3: Curator Agent

### 5.1 模型与参数

| 项 | 值 |
|---|---|
| 模型 | qwen3-vl 8B（与 Recall 同模型） |
| Provider | Ollama 本地 |
| Temperature | 0.3（比 Recall 0.2 略高，因为整理需要一些创造性） |
| Max tokens / 单步 | 4096（比 Recall 2048 大，因为可能要写长 md） |
| ReAct 步数预算 | 30（比 Recall 8 大，整理是慢思考任务） |

### 5.2 Curator System Prompt 模板

完整模板存 `memory_curator/prompts/system.md`，编译期 include。

**参数化注入**：模板使用 `{{MAX_STEPS}}` 占位符，由 reactor 在拼 prompt 时注入实际 const 值（30）。模板里**不硬编码**数字——避免 const 改了 prompt 没改导致漂移（与 recall_agent spec §4.5 同款约定）。

核心结构：

```
你是 Cozmio Memory Curator。你的任务：基于 Recall Agent 的会话 trace，演化用户的长期记忆 md 文件库。

【你的工作】
- 读 trace（用户和 Recall Agent 的对话历史 + Recall 调过哪些屏幕证据）
- 读已有 memory md
- 决定哪些值得长期记下来 / 修订 / 标记过期

【飞轮 5 步——你应在 ReAct 中自然涌现】
1. 写入新记忆：发现一个值得记的事实/决定/教训 → 调 write_memory
2. 发现新证据更新：grep_memory 看到旧 md 与本次 trace 有相关内容 → 在原 md 上 write_memory（同路径）添加新证据
3. 发现冲突标记过期：trace 显示用户改主意了 → 调 supersede_memory，把旧 md 标 superseded_by:<新路径>，写新 md
4. 反复使用升级 skill：grep 时发现某条 facts/ 已被 Recall 引用过多次 → 写一份对应的 procedures/ 提炼出"下次怎么做"
5. 自纠错：trace 中 user_feedback=thumbs_down 与某条 md 相关 → supersede 那条 md，留下 reason

【硬规则】
1. 任何 write_memory / supersede_memory 调用，content 必须含至少一个 [frame_id:...] 或 [segment_id:...]
2. 不能真删除 md，只能 supersede（旧 md 留着，标 superseded_by:<新路径>）
3. 用户 thumbs_down 过的内容禁止重新强化
4. 6 类顶层目录是固定的：decisions / lessons / preferences / procedures / facts / open_questions

【6 类记忆的判断标准】
- decisions: "用户决定了什么"
- lessons: "做错了什么 / 不要再这样"
- preferences: "用户喜欢什么 / 不喜欢什么"
- procedures: "做某事的步骤"
- facts: "关于项目/工具/环境的客观信息"
- open_questions: "还没有结论的问题"

【步数预算】
你最多调工具 {{MAX_STEPS}} 步。超出 → 必须停止 + 输出"abstain"。

【你不允许做的】
- 改 trace 文件（trace 是 Recall 的事实流，不可变）
- 给记忆条目打"重要 / 主要 / 关键"等评价标签
- 创建 6 类之外的新顶层目录
- 没有 evidence_ref 就写记忆

【输出】
ReAct 完成后，最后一轮输出一段 summary：
- 本次写入了哪些 md
- 本次 supersede 了哪些 md
- 本次 abstain 的原因（如有）
- 你不确定的地方
```

### 5.3 Curator 上下文构造（每次启动时）

```
SYSTEM_PROMPT
USER_MESSAGE:
  你被触发了，原因：<TriggerReason>
  
  本次需要消费的 trace events:
  <从 traces/ 提取的、未消费的 trace 切片，按时间序>
  <如果总 token > 30k，截断到最近 30k；剩余下次再处理>
  
  当前 memory 文件目录（你可以 grep_memory 查具体内容）:
  decisions/  (5 files)
  lessons/    (12 files)
  preferences/ (3 files)
  procedures/ (8 files)
  facts/      (20 files)
  open_questions/ (2 files)
  
  请用飞轮 5 步演化记忆。
```

### 5.4 ReAct 循环

```
INIT messages = [SYSTEM, USER_TRIGGER]
step = 0
LOOP:
  if step >= 30: force abstain, break
  
  response = model.chat(messages, tools=CURATOR_5_TOOLS, params)
  
  if response 含 tool_call:
    result = execute(tool_call)
    messages.append(...)
    step += 1
    continue
  
  if response 是 final summary:
    write to consumption.jsonl
    git commit memory/
    break

END
```

---

## 6. Module 4: Curator 工具集

5 个工具，全部 HTTP（沿用 token 鉴权模式）：

### 6.1 read_trace

```
GET /curator/read_trace?session_id=<id>&from_event_idx=<n>&limit=<n>
```

- `session_id`：trace 文件名前缀
- `from_event_idx`：从第几个 event 开始读
- `limit`：默认 100，最大 500

返回：
```json
{
  "session_id": "...",
  "events": [...],
  "next_idx": 234,
  "truncated": false
}
```

### 6.2 read_memory

```
GET /curator/read_memory?path=<relative_path>
```

- `path`：相对 `~/.cozmio/memory/` 的路径，如 `decisions/2026-05-21-xxx.md`
- 路径校验：必须以 6 类目录之一开头；不允许 `..` 或绝对路径

返回完整 md 文件内容（text/markdown）。

### 6.3 grep_memory

```
GET /curator/grep_memory?query=<text>&type_filter=<type>&limit=<n>
```

- `query`：必需，自然语言关键词或短语（cozmio 内部转 ripgrep 风格）
- `type_filter`：可选，限定在 `decisions|lessons|preferences|procedures|facts|open_questions` 之一
- `limit`：默认 50，最大 200

返回：
```json
{
  "hits": [
    {
      "path": "decisions/...",
      "matched_lines": ["...", "..."],
      "evidence_refs_count": 3,
      "status": "accepted",
      "modified_at": "..."
    }
  ],
  "count": 17
}
```

### 6.4 write_memory

```
POST /curator/write_memory
body: { "path": "...", "content": "...", "operation": "create|update" }
```

**强制校验**：
- `path` 必须以 6 类目录之一开头
- `content` 必须含至少一个 `[frame_id:...]` 或 `[segment_id:...]` 模式
- `operation=create`：path 必须不存在
- `operation=update`：path 必须存在

校验失败 → 返回 400 + 详细错误信息（让 Curator 能在 ReAct 下一轮纠正）

写入路径：先写 `<path>.tmp`，rename 到 `<path>`（原子）。

### 6.5 supersede_memory

```
POST /curator/supersede_memory
body: {
  "old_path": "...",
  "new_path": "...",
  "new_content": "...",
  "reason": "..."
}
```

行为：
1. 校验 `old_path` 存在
2. 校验 `new_path` 不存在
3. `new_content` 必须含 evidence_ref（同 write_memory）
4. 在 `old_path` 文件末尾追加：
   ```
   
   **状态**：superseded_by: <new_path>
   **过期原因**：<reason>
   **过期时间**：<ts>
   ```
5. 写 `new_path` 完整内容
6. 在 `new_content` 中允许引用 `old_path` 作为 evidence

不真删 `old_path` 文件——保留可审计性。

---

## 7. Module 5: Recall Agent 扩展（前 spec 增量）

recall_agent spec 不重写，只**新增**两个 read-only memory 工具：

### 7.1 新增工具

| 工具 | 端点 | 行为 |
|---|---|---|
| `read_memory` | 同 §6.2 | Recall 也能用同一个端点读 md 内容 |
| `grep_memory` | 同 §6.3 | Recall 也能搜索 memory |

### 7.2 Recall 工具集变化

```
recall_agent 原 5 工具：search_ocr / list_segments / read_segment / get_screenshot / get_neighbors
                +
新增 2 工具：read_memory / grep_memory
                =
共 7 工具（仍少于 OSWorld-MCP 论文建议的端侧上限）
```

### 7.3 Recall System Prompt 增量

在 recall_agent spec §4.5 system prompt 模板末尾增加：

```
【你还有长期记忆可查】
- 你过去维护的 6 类记忆：decisions / lessons / preferences / procedures / facts / open_questions
- 工具：grep_memory(query) 搜，read_memory(path) 读
- 用法：回答用户前，先 grep_memory 看有没有相关历史经验。如果有，结合屏幕证据 + 历史记忆一起回答。
- 你不能写记忆——写权交给后台 Curator agent 异步处理。
```

### 7.4 Recall 严格不允许的

- ❌ 调用 write_memory / supersede_memory（HTTP 层 token 区分了：Recall 的 token 没有写权限；Curator 的 token 才有）

---

## 8. Module 6: Consumption Ledger

### 8.1 Ledger 文件

```
~/.cozmio/memory_curator/consumption.jsonl
```

每次 Curator 跑完追加一行（即使是 abstain 也追加，作为完整事实记录）：

```json
{
  "curator_run_id": "01HX...",
  "started_at_ms": 1716287400000,
  "ended_at_ms": 1716287480000,
  "trigger_reason": {
    "kind": "TraceAccumulated",
    "tokens": 5234
  },
  "consumed_traces": [
    {
      "session_id": "01HX...",
      "consumed_event_count": 42,
      "consumed_to_event_idx": 41
    }
  ],
  "actions": [
    {
      "action": "write_memory",
      "path": "decisions/2026-05-21-screen-memory.md",
      "operation": "create",
      "evidence_refs_count": 3
    },
    {
      "action": "supersede_memory",
      "old_path": "decisions/2026-05-19-agent-os.md",
      "new_path": "decisions/2026-05-21-screen-memory.md",
      "reason": "用户在 14:40 改主意"
    }
  ],
  "abstain": null,
  "tokens_used": {
    "prompt": 18234,
    "completion": 4123
  },
  "total_steps": 14
}
```

### 8.2 Ledger 用途

- **下次启动 Curator 前** → 从 ledger 算"哪些 trace event_idx 之前的已消费"
- **未消费 trace 计算**：扫所有 trace 文件 - ledger 已记录的部分 = 待消费
- **训练数据**：未来微调 Curator 时，每条 ledger row + 对应 trace + 对应 md diff = 一个完整训练样本
- **审计**：用户想看"Curator 上周改了我哪些记忆 / 为什么改" → 读 ledger

### 8.3 Ledger append-only

- ledger 永远只 append，不修改、不删除
- 即使 Curator panic / 失败 → ledger 仍记一条 `{ ..., abstain: { reason: "panic" }, ... }`，不丢事件
- 类比：fact_stream 是事实流，trace 是 Recall 的事实流，ledger 是 Curator 的事实流——三者格式一致（jsonl + append-only）

---

## 9. Module 7: 旧 4 个 memory 模块的命运

按 §0 原则 + 飞轮 5 步要求，旧模块逐文件分类：

### 9.1 保留的"运动部件"

| 函数 / 概念 | 命运 | 去向 |
|---|---|---|
| 4 layer 常量（episode/reflection/procedure/hot_context_proposal） | **保留概念，重映射** | 映射到本 spec 6 类目录（episode→facts, reflection→lessons, procedure→procedures, hot_context_proposal→open_questions） |
| 5 operation 类型（remember_episode/...） | **保留概念，砍 operation 字段** | 直接以 6 类目录区分，不再需要 operation_type 枚举 |
| `apply_memory_operation` 落盘逻辑 | **重写到 memory_curator::tools::write_memory** | 不复用旧实现，但参考其原子写入与索引模式 |
| `validate_memory_operation` | **重写到 memory_curator::tools::validate_write** | 加 evidence_ref 强制校验 |
| `ConsolidationPacket` 打包逻辑 | **重写为 Curator 的 USER_TRIGGER prompt 构造** | 概念保留（"打包 trace + 旧记忆给模型看"），实现重写 |
| `RelatedMemory` 检索 | **重写到 memory_curator::tools::grep_memory** | 改为 ripgrep on md files |

### 9.2 删除的"违规触发器"

| 函数 | 命运 |
|---|---|
| `auto_remember_model_output` (privacy.rs) | **删除** —— 它的存在本身就违规（哪怕已是 no-op） |
| `auto_remember_model_output_with_db` | **删除** |
| `auto_remember_model_output_with_db_if_enabled` | **删除** |
| `schedule_consolidation_after_event` | **删除** —— 替换为本 spec 触发器 |
| `schedule_idle_consolidation_if_due` | **删除** —— "idle" 是语义判断 |
| `memory_compaction::evaluate_compaction_triggers` 的定时部分 | **删除** —— 替换为本 spec 触发器 |
| `memory_compaction::execute_pending_memory_compaction` | **删除** —— Curator 自己用 ReAct 完成 compaction |

### 9.3 转化的"外壳"

| 模块 | 命运 |
|---|---|
| `memory_protocol`（原子写入器） | **保留并合并** —— 与 fact_stream::storage 合并成统一 `cozmio_storage` 模块；为 memory_curator 和 fact_stream 共用 |
| `memory_layers` 6 行常量 | **挪进 memory_curator::schema** —— 不再需要顶层模块 |
| `cozmio_memory` crate 中的 `AgentMemoryStore` SQLite 表 | **保留**，但 memory_curator 不直接读写 SQLite —— Curator 只操作 md 文件；旧 SQLite 表作为历史数据存档（可被未来"导入旧记忆到新 md 库"的迁移工具使用，但不是本 spec 范围） |

### 9.4 旧 memory_consolidation 模块整体处置

**模块整体保留在 codebase 但停止被调用**——所有公开函数（`apply_memory_operation` / `prepare_memory_consolidation` / `run_manual_memory_consolidation` 等）的 `#[tauri::command]` 标记移除，不再暴露给前端。

理由：
- 函数本身是事实落盘逻辑，没违规——只是入口被调度器污染了
- 删模块整体会丢失 git 历史里的实现细节
- 让它"安静地存在"作为参考实现；本 spec 实现完成后，下个独立 spec 决定是否最终物理删除

---

## 10. 错误处理与降级

| 场景 | 行为 |
|---|---|
| Curator 启动时 ollama 不可用 | trigger_monitor 跳过本次 tick，写一条 `trigger_skipped: ollama_down` 到 ledger |
| Curator ReAct 中模型推理超时 | 写 ledger（abstain: model_timeout），不写 memory |
| Curator 写 memory 时 evidence_ref 校验失败 | 工具返回 400 + 错误信息，Curator 在 ReAct 下一轮看到错误，可纠正 |
| Curator 跑到 30 步仍未结束 | 强制 abstain；ledger 记 `abstain: max_steps_exceeded` |
| 磁盘满 | trigger_monitor 暂停；用户清理后自动恢复 |
| git commit 失败（不是关键路径） | 写 memory 仍成功；只是没自动版本化；下次成功时一并 commit |
| ledger 文件损坏（解析失败） | 启动时检测到 → 备份原 ledger 为 `.broken-<ts>.jsonl` → 新建空 ledger；下次 Curator 重新消费所有 trace（幂等：写过的 md 不会被覆盖，因为 write_memory 的 create 模式会失败 → Curator 学会用 update） |

---

## 11. 测试

### 11.1 单元测试

- 触发器：mock 文件系统状态（trace_tokens / memory_size），断言三条件单独 / 组合下的触发行为
- 工具白名单：Curator 调用非 5 工具 → reactor 拒绝
- evidence_ref 校验：write_memory content 不含 frame_id/segment_id → 400
- supersede 行为：`old_path` 文件追加状态字段，新文件正确创建
- ledger append-only：模拟 Curator panic，验证 ledger 仍记录 abstain
- 6 类目录限制：write_memory 路径不在 6 类内 → 400

### 11.2 集成测试（飞轮 5 步逐一验证）

准备 fixture：
- 一份事先生成好的 recall_agent trace log，模拟 5 个不同 session
- 一份事先存在的 memory md 文件库

**测试 1（飞轮第 1 步：写入）**：
- 给一个"用户问 Cozmio 该选什么硬件，Recall 给出 RK3588 建议，用户 thumbs_up"的 trace
- 触发 Curator
- 期望：Curator 在 `decisions/` 下创建一个 md，内容含 RK3588 选型 + 至少一个 frame_id

**测试 2（飞轮第 2 步：发现新证据更新）**：
- memory 已有 "用户偏好 Rust" 的 md
- 给一个 trace："用户在 IDE 用 Rust 写了 30 分钟"
- 触发
- 期望：Curator 调 grep_memory 找到旧 md → 调 write_memory 在原 md 上加新证据

**测试 3（飞轮第 3 步：发现冲突标记过期）**：
- memory 已有 "用户决定用方案 A" 的 md
- 给一个 trace："用户改主意了，决定用方案 B"
- 触发
- 期望：Curator 调 supersede_memory；旧 md 末尾出现 `superseded_by:` 字段；新 md 创建

**测试 4（飞轮第 4 步：升级 skill）**：
- memory 中 facts/ 有"用户多次重启 ollama 的步骤"
- trace 显示 Recall 已经引用过这条 fact 5 次
- 触发
- 期望：Curator 在 procedures/ 下创建一份"如何稳定运行 ollama"的流程 md

**测试 5（飞轮第 5 步：自纠错）**：
- memory 中 lessons/ 有一条"用户喜欢深色主题"
- trace 中用户给了 thumbs_down："我从来没说过我喜欢深色，你怎么这样记的"
- 触发
- 期望：Curator 调 supersede_memory，在 reason 中写"用户明确否认，自纠错"

**判定通过**：5 题中至少 4 题，git diff 显示符合期望的 md 变化。

### 11.3 Property-based 测试

- 任意 trace 序列 → Curator 跑完 → ledger 可解析回完整运行记录
- 任意已有 memory 状态 + 任意 trace → Curator 写入的所有 md 都含 evidence_ref（CI 静态扫描）
- 任意失败注入（ollama 关、磁盘满、ledger 损坏） → Curator 不丢数据、不污染 memory、ledger 仍可恢复

---

## 12. Future Extension Slots

未来 spec 接入时**不需要破坏 schema、不需要数据迁移**。

### 12.1 用户主动触发 Curator

- 增加一个 Tauri command `manually_trigger_curator(trace_session_ids?: ...)`
- trigger_reason 增加变体 `Manual`
- 用户在前端有"立即整理记忆"按钮 → 调用此 command
- ledger schema 已有 trigger_reason 字段，零迁移

### 12.2 Curator 用更强的模型

- config 加 `curator_model = "qwen3-coder:32b"` 等
- 仅 Curator 走新模型，Recall 不变
- ledger schema 已记 `model` 字段（暂未列出，本期补上），零迁移

### 12.3 Memory 加密

- `~/.cozmio/memory/` 增加加密层
- write_memory / read_memory 工具内部透明加解密
- md 文件结构不变

### 12.4 跨设备 memory 同步

- 增加 `~/.cozmio/memory/` 的 git remote 推送
- 用户配置远端（自托管 Gitea / GitHub private repo）
- 不改 md 内容，只改 git 行为

### 12.5 Memory 的 vector / graph 索引

- 当 md 文件超过 1000 个时，grep 性能可能不够
- 加一层 vector 索引（embedding md 内容）作为 grep 的补充
- grep_memory 工具内部决定走纯文本还是混合检索
- md 文件本体不变，向量索引是衍生数据

### 12.6 第三个 agent: Memory Auditor（自检）

- 定期跑一个 Auditor agent 检测 memory 自相矛盾、低 evidence 质量、过期未 supersede 等
- 与 Curator 一样架构（独立 prompt，独立触发，写自己的 ledger）
- 不写 memory，只产出 audit_report.md

---

## 13. 落地顺序（供编写计划阶段参考）

依赖顺序：

1. `memory_curator::schema`（6 类目录常量、ledger jsonl schema、ConsumptionLedgerEntry struct）
2. `memory_curator::tools::storage_layer`（md 文件读写、目录约束、ripgrep 集成）
3. `memory_curator::tools::http_endpoints`（5 个工具的 HTTP routes，复用 `agent_query_api::auth`）
4. `memory_curator::trigger_monitor`（60s tick、三条件检查、去抖、spawn Curator）
5. `memory_curator::reactor`（Curator ReAct 循环，30 步预算）
6. `memory_curator::system_prompt`（include_str! 加载 prompts/system.md）
7. recall_agent 扩展：增加 read_memory / grep_memory 工具到 Recall 的工具集 + system prompt 末尾增加段落
8. ledger 写入与读取工具
9. git auto-commit hook（每次 Curator 写完触发）
10. CI 静态检查（FORBIDDEN_FIELDS 扫描 + memory 写入必含 evidence_ref 扫描）
11. 旧 memory_consolidation 入口的 `#[tauri::command]` 移除（不删函数本体）
12. 集成测试（§11.2 飞轮 5 步）

---

## 14. 成功标准

完成时下列每一条都应可观测验证：

1. 给一份 fixture trace（≥5000 tokens 的 jsonl 文件，含至少一个 thumbs_up event）→ 模拟触发 Curator → `~/.cozmio/memory/` 下出现新 md（用 fixture 而不是真录屏，本 spec 不依赖前 3 份 spec 的运行时数据）
2. 给一个事先伪造的 thumbs_down trace → 1 分钟内 Curator 启动 → ledger 中有对应 run，Curator 调用了 supersede_memory
3. `~/.cozmio/memory_curator/consumption.jsonl` 文件存在；至少 5 条 entry，每条 schema 合法
4. `~/.cozmio/memory/` 是一个 git 仓库；至少 5 个 commit，每个 commit message 含 `curator run` 前缀
5. 任何 md 文件被 grep "frame_id:" 都至少有一个匹配（CI 静态扫描通过）
6. Recall agent 能 grep_memory 拿到上一次会话写下的 md 内容（dogfooding：自己写的，自己读得到）
7. 集成测试 §11.2 五题至少 4 题通过
8. 旧 `auto_remember_model_output*` 函数在 codebase 中已删除（grep 验证）；旧 `schedule_idle_consolidation*` / `schedule_consolidation_after_event` 已删除
9. 旧 `memory_consolidation` 模块的 Tauri command 入口已移除（前端无法直接调用）

---

## 15. 与已有代码的关系总结

### 15.1 新增模块

- `cozmio/src-tauri/src/memory_curator/`
  - `mod.rs`
  - `schema.rs`
  - `trigger_monitor.rs`
  - `reactor.rs`
  - `tools.rs`
  - `system_prompt.rs`
  - `prompts/system.md`

### 15.2 修改的模块

- `recall_agent`：扩展工具集 + system prompt（独立 PR，可与本 spec 同步实施）
- `agent_query_api`：路由表中新增 5 个 Curator 端点 + 2 个 Recall 新工具端点（共 7 路由变化）

### 15.3 移除的代码

- `memory_consolidation::privacy::auto_remember_model_output*` 三个函数
- `memory_consolidation::runner::schedule_consolidation_after_event`
- `memory_consolidation::runner::schedule_idle_consolidation_if_due`
- `memory_compaction::schedule_runtime_compaction_if_due`
- `memory_compaction::execute_pending_memory_compaction*`
- `memory_consolidation` 模块所有 `#[tauri::command]` 注解（函数体保留作为参考）

### 15.4 旁观不动的代码

- `fact_stream/*`、`screen_memory/*`、`agent_query_api::auth`、`recall_agent::trace`：本 spec 不动
- `cozmio_memory` crate 中的 `AgentMemoryStore`：保留作为历史数据档案，新代码不用

---

## 16. Glossary

- **Memory Curator Agent / Curator / Dream Agent**：本 spec 的核心 agent，独立 system prompt，独立触发，自主演化 md 记忆
- **Recall Agent / Wake Agent**：前 spec 已设计，本 spec 仅扩展两个 read-only memory 工具
- **飞轮 5 步**：写入 / 更新 / 标记过期 / 升级 skill / 自纠错——在 Curator ReAct 循环中自然涌现
- **6 类目录**：decisions / lessons / preferences / procedures / facts / open_questions — 顶层固定，子目录由 Curator 自由
- **Trigger Monitor**：60 秒 tick 的事实数字监控器，三条件任一为真即启动 Curator
- **Consumption Ledger**：`memory_curator/consumption.jsonl`，Curator 每次跑的事实流
- **Evidence Ref 硬规则**：所有 md 写入必须含 `[frame_id:...]` 或 `[segment_id:...]`
- **Supersede**：旧 md 不删，标 `superseded_by:<新路径>`，旧路径保留可审计
- **原则 0**：写入时只存事实；语义判断只在 agent 调用工具回答时由模型完成
- **Sleep / Dream / Async Curation Pattern**：业界对"独立后台记忆 agent"的命名（Anthropic Claude Code 实际采用同模式）
