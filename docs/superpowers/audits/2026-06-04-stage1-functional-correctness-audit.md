# Stage 1 功能正确性审计

> 日期：2026-06-04
> 状态：主线口径修正
> 目的：把 Stage 1 从“产物存在 / 静态通过”拉回“Recall 能基于真实证据回答第一体验”。

## 审计结论

Stage 1 后半段的主要风险不是代码能不能跑，而是完成口径被基础设施化：

```text
进程启动了
文件写了
health fresh
验证脚本 PASS
上下文里出现路径
模型理论上可以 read/grep
```

这些只能证明系统产物存在，不能证明产品功能成立。

Stage 1 的真实产品目标只有一句：

```text
用户问“刚才发生了什么”，模型能自己找到真实证据并回答。
```

## 审计口径

每个 Stage 1 功能块必须回答四个问题：

1. 它服务第一体验里的哪个问题？
2. 模型能不能用现有通用工具自己发现并读取它？
3. 文件或工具返回的内容是否就是设计想记录的内容？
4. 后续模型是否真的用它改变回答或行动？

只满足文件存在、mtime fresh、health PASS、静态扫描 PASS，不算功能完成。

## P0：必须重新证明功能闭环

### 1. 世界入口链

范围：

```text
screen_memory -> world/current.md
screen_memory -> world/days/<date>.md
world/current/day -> Recall
```

功能正确标准：

- `current.md` 和 `days/<date>.md` 是可读世界事实表面；
- 内容包含时间、窗口、进程、frame_id、OCR 原文、provenance；
- 模型可以用 `read` / `grep` / `glob` 找到证据；
- 不需要 SQLite 专用工具才能回答第一体验问题。

失败信号：

- 只有 `screen_memory:frame` / `screen_memory:range`；
- 只有 `frames=`, `ocr_chars=`, hourly bucket；
- 验证脚本要求“没有 OCR block”。

### 2. Recall 发现链

范围：

```text
context_bundle -> tool registry -> read/grep/glob -> evidence
```

功能正确标准：

- 默认上下文告诉模型可行动的文件入口；
- 数据库路径只作为 provenance，不作为主入口；
- 工具说明来自注册表或稳定生成入口，不手写漂移工具手册；
- 模型在 trace 中真的读取过世界文件。

失败信号：

- 上下文只列出不可解引用 ref；
- 模型重复读取空文件或错误路径；
- final answer 没有 evidence 引用。

### 3. 压缩 / Gold 链

范围：

```text
world/day -> packet/backlog -> compression/Gold -> Recall consumption
```

功能正确标准：

- Gold 输入来自可读世界事实，而不是不可解引用 ref；
- Gold 输出保留 source refs；
- Recall 后续真的读取 Gold；
- Gold 改变了回答质量，而不是只增加文件数量。

失败信号：

- job/chunk/health 都存在，但不知道压缩了什么；
- chunk 来源是旧 thin index 或巨型错误投影；
- `consumption.jsonl` 没有 round-trip 证据。

### 4. 向量链

范围：

```text
raw_world_vector / memory_vector / nearest neighbors
```

功能正确标准：

- 向量只能帮助候选范围、去重、聚类、噪音距离；
- 最终回答必须回到可读证据；
- Recall 不能把向量结果当最终语义依据。

失败信号：

- vector_search 成为 Recall 主入口；
- Curator 用向量分数决定记忆写入；
- 回答引用 vector hit 而不是原文证据。

## P1：降级为基础设施，等待 round-trip 证明

### World Workspace / model-owned memory

工具本身可以保留，但完成标准必须是：

```text
模型读文件 -> 模型写文件 -> 写入有审计 -> 下一轮模型再读到并改变行为
```

只创建 `user.md/world.md/workflow.md` 不能算飞轮。

### Context compressor

压缩发生不等于体验变好。必须验证：

- 用户不需要重复解释；
- 关键约束没有丢；
- 工具结果和证据没有被压坏；
- handoff 被后续模型读取。

### World liveness / health

health 是诊断，不是产品能力。它只能证明“活着”，不能证明“世界可读、可用、可召回”。

### Subagent / skill / profile

没有真实 trace、用户确认、后续复用，就只能算外壳或工具面，不算 skill flywheel。

## 验证升级规则

旧验证：

```text
exists
fresh
size bound
contains ref
no forbidden field
```

新验证：

```text
content matches contract
generic tools can read it
sample facts can be found
agent trace uses it
answer cites it
```

所有进入 Stage 1 主线的验证脚本，都必须说明它验证的是：

- `static_guard`
- `runtime_liveness`
- `content_contract`
- `agent_behavior`
- `round_trip_consumption`

其中 `runtime_liveness` 不能单独代表功能通过。

## 当前必须修正的旧口径

- `verify_world_projection_indexes_screen_memory.ps1`：旧脚本要求 screen_memory refs 且无 OCR block，已与产品方向相反，应降级为 legacy probe。
- `verify_world_projection_readability.ps1`：必须从“ref readability”改为“内容契约可读性”。
- `feature_list.json` / `claude-progress.txt`：Plan 18/19 的零 OCR、bounded index、screen_memory refs 完成描述必须降级。

## 当前主线判断

在内容契约和 Recall 行为未通过前，Stage 1 后半段不能继续按功能完成推进。

真正通过的最低标准：

```text
用户问：你还记得我刚才看过什么吗？
模型用 read/grep/glob 找到 world/current.md 或 days/<date>.md；
模型引用时间、窗口、frame_id、OCR 原文回答；
找不到时说明缺少哪段证据。
```
