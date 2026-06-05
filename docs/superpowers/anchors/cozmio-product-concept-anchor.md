# Cozmio 产品概念锚

> 日期：2026-06-04
> 作用：防止不断变化的概念直接变成漂移的实现。
> 状态：活文档。产品命题变化时更新这里。

## 一句话

Cozmio 让 AI 和用户处在同一个任务现场，而不是站在现场外回答问题。

## 当前阶段锚点

Stage 1 不是完整 Agent OS，不是主动助理，也不是通用长期记忆库。

Stage 1 是：

> 用户可以问 Recall 刚才发生了什么，模型能用现有通用工具找到真实屏幕/世界证据，并带引用回答。

这是当前第一体验。其他概念只有在改善这个体验时，才进入当前主线。

## 当前运行边界

截至 2026-06-04，Stage 1.19 的静态投影方向已被回炉修正：

- 运行时世界真相验证器已建立。
- 原 `project_current_index_md` / `project_day_index_md` ref-only 投影被判定为产品错误：模型当前通用工具不能解引用 `screen_memory:frame/range`，因此文件虽然能通过静态验证，但不能完成第一体验。
- `world/current.md` 和 `world/days/<date>.md` 的目标形态是模型可直接 `read/grep` 的可读世界事实表面：时间、窗口、进程、frame_id、OCR 原文和 provenance。
- 数据库仍是 Bronze 存储；投影文件不是数据库索引装饰，而是模型进入世界的文本界面。
- UI 需要披露 `screen_memory`、`fact_stream`、`world_projector` 从 `main.rs` 无条件启动，不受 Running/Stopped 控制。
- `vector_search` 被门控，直到运行时世界投影稳定并通过验证。
- 不新增数据库专用 Recall 工具；世界投影必须能被现有 read/grep/glob 直接消费。

M3 仍待用户重启 `cozmio.exe` 验证。重启后，不能只看文件 mtime 和大小，必须检查文件内容是否符合 `docs/superpowers/anchors/cozmio-file-content-contract-anchor.md`。

## 概念地图

这些概念有关联，但不是同一个产品：

| 概念 | 产品形态 | Stage 1 位置 |
|---|---|---|
| AI 进入世界 | Agent OS / 交互层 | 北极星，不是 Stage 1 范围 |
| 世界 | 由证据构成的用户可感知任务现场 | Stage 1 表面 |
| 屏幕记忆 | 截图/OCR/视频事实 | Bronze 证据，不是产品方向 |
| Recall | 用户询问过去/当前现场 | Stage 1 产品入口 |
| 长期记忆 | 持久化用户/项目知识 | 次级入口，文件化，按需读取 |
| 用户画像 | 稳定用户偏好和协作方式 | `memory/USER.md`，不是屏幕历史 |
| 模型自有文件 | Agent 自己写、后续自己读的笔记 | 后续飞轮；必须用通用 write/read |
| Curator | 真实使用后的反思/压缩 | 后续；等待 Recall 证据链跑通 |
| Skill 飞轮 | 重复成功流程沉淀成可复用技能 | 后续；需要 trace 和用户反馈 |
| 向量 | 内容/时间范围的数学表示 | 基础设施；第一用途是去重/聚类/噪音距离，不是 Recall 语义搜索 |
| 投影 | 原始证据的机械文件表面 | Stage 1 世界入口 |
| 索引 | 默认可见且能被现有工具行动时才有价值 | 否则是噪音 |
| 文件内容契约 | 文件应该记录什么、禁止记录什么、如何证明有用 | Stage 1 防偏航锚点 |

## 不可动摇的第一体验

第一体验是一句话：

```text
你还记得我刚才看过什么 / 做过什么吗？
```

合格答案：

- 模型能找到世界入口。
- 模型使用现有工具，例如 read / grep / glob。
- 模型引用时间、来源、frame/range/file ref。
- 模型不知道时能说明缺少什么证据。
- 模型不会在空文件或无证据时假装记得。

## 当前产品边界

### 产品入口

主入口：

```text
Recall 询问世界。
```

当前还不是主入口：

- 主动通知；
- 任务建议卡片；
- 多 agent 路由；
- 自动执行下一步；
- 夜间反思；
- 向量语义搜索。

### 数据入口

模型默认可见的世界入口：

```text
world/current.md
world/days/<date>.md
```

原始事实源：

```text
screen_memory/screen_memory.db
```

模型默认不需要知道数据库格式。数据库是程序的 Bronze 存储，应该被投影成现有工具可读的 bounded 文件。

世界入口文件的内容契约见：

```text
docs/superpowers/anchors/cozmio-file-content-contract-anchor.md
```

### 记忆入口

默认加载的记忆入口：

```text
memory/MEMORY.md
```

按需读取的用户记忆：

```text
memory/USER.md
```

`MEMORY.md` 是索引，不是记忆正文。索引如果不是默认可见、不能被现有工具行动，就没有价值。

## 概念到设计的翻译规则

任何概念进入代码前，先回答：

| 问题 | 允许答案 |
|---|---|
| 它是否改变第一体验？ | 是 / 否 |
| 它改变哪一层？ | 入口 / 证据 / 投影 / 工具 / 模型行为 / 评估 |
| 现有工具是否已经能完成？ | 是 / 否 |
| 它是否要求代码推断语义？ | 是 / 否 |
| 什么运行证据证明它有效？ | 命令 / 文件 / 日志 / trace |

如果一个概念不改变第一体验，就不进入当前主线。

## 反偏航规则

- 不因为旧文件内容差就新建替代文件；先追写入源。
- 不因为原始存储对模型不方便就新增工具；先判断 bounded 文件投影 + read/grep/glob 是否足够。
- 不在稳定 source unit 形成前接入向量主线。
- 不把 `PASS_STATIC` 当成产品进展；运行产物缺失或 stale 就还没完成。
- 不把“文件存在 / 可读 / 可被消费”当成文件有用；文件内容必须符合它的内容契约。
- 不让代码判断用户意图、任务阶段、重要性、紧急性、注意力或工作流阶段。
- 不在模型证明自己能发现并读取证据前，把概念变成工作流。

## 当前主线测试

所有 Stage 1 设计都必须通过这句话：

> 这能帮助 Recall 基于真实证据回答“我刚才看过/做过什么”。

不通过，就写进 research 或 future-stage design，不进入当前实现。

## 概念文档放置规则

使用这些位置：

- `docs/superpowers/anchors/`：稳定产品锚点和设计不变量。
- `docs/superpowers/specs/`：已批准的具体变更设计。
- `docs/superpowers/plans/`：可执行实施计划。
- `docs/superpowers/research/`：探索笔记和外部对比。
- `docs/superpowers/decisions/`：明确接受/拒绝/延后的决定。

宽泛概念文档如果不是具体实现 spec，就从 `specs/` 移到 `anchors/` 或 `research/`。
