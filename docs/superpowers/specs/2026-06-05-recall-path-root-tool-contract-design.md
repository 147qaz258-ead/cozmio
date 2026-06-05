# Recall Path Root Tool Contract Design

日期：2026-06-05

状态：设计草案，等待审阅

类型：推理/记忆层 + 工具契约 + 上下文入口

这份文档锁定 Recall 在读取 `memory` / `world` / `workspace` 时的路径、root、工具结果契约。目标不是训练模型说更谨慎的话，而是让错误路径、错误文件元信息、错误上下文描述无法被模型误当成系统事实。

## 1. 产品位置

当前 Stage 1 第一体验是：

```text
用户可以问 Recall 刚才发生了什么，模型能用现有通用工具找到真实屏幕/世界证据，并带引用回答。
```

本设计改善的是这个体验的证据入口：

- 模型能用 `read` / `grep` / `glob` 从稳定 root 进入世界和记忆；
- 路径解析由工具执行端裁决，而不是由 prompt 硬编码；
- 工具失败返回机械恢复信息，而不是让模型反向推理；
- 文件大小、mtime、health 等机械信号不被当成记忆内容证据；
- 找不到证据时，模型没有资格从单个失败路径推出“系统中没有”。

不改变：

- `world/current.md` 和 `world/days/<date>.md` 的内容契约；
- Bronze / Silver / Gold 三层边界；
- 工具数量和工具的物理性质；
- 由模型现场合成语义的原则。

## 2. 问题定义

近期 Recall 类回答暴露出一个系统性问题：

```text
错误上下文事实注入 -> 工具读取失败 -> 模型反向推理 -> 错误结论被当作系统事实输出
```

典型表现：

- 上下文同时出现 `~/.cozmio/memory\MEMORY.md`、`/home/cozmio/memory/MEMORY.md`、`memory/MEMORY.md` 这类不同路径形态；
- 展示路径、真实路径、root alias、运行时 home 路径混用；
- 文件大小如 `53 bytes` 或 `0 bytes` 被模型当作“没有记忆内容”的依据；
- 单次 `read` 失败后，模型没有用 `glob` / `grep` 修正路径或搜索 `world`；
- 工具结果没有明确 `requested`、`resolved`、`root`、`error_kind`、`available_roots`，导致模型自行脑补；
- 最终回答声称“已查看所有记忆文件”或“系统中没有”，但证据链不足。

这不是模型能力问题。根因是上下文和工具契约没有把路径事实边界锁住。

## 3. 设计原则

### 3.1 路径是模块运行时事实，不是 prompt 世界观

系统 prompt 不写任何具体路径信息，包括 alias-relative path、绝对路径、home 展开结果、Windows/POSIX 混合路径。

路径入口来自运行时动态上下文。每个后端模块管理自己的路径、root、默认入口和可见性，向统一上下文聚合层声明：

```text
module
root_alias
entries
read/write capability
display_path
resolver id
```

上下文聚合层只收集这些模块声明，不自己拼路径、不硬编码目录、不描述文件存在状态。

模型最终看到的是运行时生成的可行动入口，例如：

```text
memory/MEMORY.md
world/current.md
world/days/<date>.md
```

这些入口由对应模块的 resolver 解析为真实路径。真实路径可以出现在工具结果里，但不作为 system prompt 或默认静态上下文注入。

### 3.2 文件元信息不是内容证据

文件大小、mtime、行数、health、PASS_STATIC 只允许用于：

- 工具执行端限流、缓存、截断；
- UI chrome；
- debug / audit；
- 验证脚本定位问题。

它们不能支持以下结论：

- 文件没有相关记忆；
- 系统没有聊天记录；
- 记忆为空；
- 最近会话没有相关条目。

模型只能基于可读正文、grep 命中、tool result 内容和 provenance 得出内容结论。

### 3.3 工具错误必须可恢复

工具返回错误时，必须给模型下一步能行动的机械事实，而不是只给 `404`、`ENOENT` 或自然语言报错。

错误结果至少包含：

```text
requested_path
resolved_path
root_alias
status
error_kind
available_roots
suggested_paths
cwd_or_runtime_root
```

这些字段不表达语义，只表达路径和权限事实。

### 3.4 Prompt 只做操作引导，不做事实裁判

本设计不是完全排除 prompt。工具 description 和系统上下文可以告诉模型怎样使用能力，例如：

```text
优先使用 alias-relative path。
用 read / grep / glob 查证世界和记忆入口。
工具错误只代表本次 requested/resolved path 的执行结果。
```

这种引导类似工具说明，用来降低模型探索成本。

禁止的是把事实裁判和覆盖结论交给 prompt 句式，例如：

```text
找不到时必须说“我查了哪些入口”，不能说“系统中没有”。
```

这类规则会把问题变成对模型措辞的强制，仍然没有解决路径是否真实、搜索覆盖是否足够、工具错误是否可恢复。

正确做法是让工具结果和 trace 自然限制模型可得结论：

- 一个 path `not_found` 只能证明该 resolved path 不存在；
- 一个 root `grep_no_matches` 只能证明该 root 下本次模式未命中；
- 一个权限错误只能证明该 root 当前不可读；
- 只有覆盖了约定 evidence roots 的搜索，才可以说“在已检查入口中未找到证据”。

模型的措辞来自证据边界，不来自硬编码句式。Prompt 可以提醒模型“先查证再回答”，但不能替工具声明“系统中存在/不存在某个文件或记录”。

## 4. Root Alias Contract

Recall 可见 root 由运行时动态生成，不从 system prompt、AGENTS.md 或静态文档硬编码。

root 的所有权属于后端模块：

| 模块 | 负责 |
|---|---|
| `world_projector` | `world` root、`world/current.md`、`world/days/<date>.md` |
| `memory_runtime` 或后续记忆模块 | `memory` root、`memory/MEMORY.md`、记忆正文入口 |
| workspace/project discovery | `workspace` root、当前授权工作区 |
| trace/audit runtime | `trace` root，仅 debug / audit 可见 |
| app runtime state | `runtime` root，默认不可见 |

上下文聚合层不是路径所有者。它只能读取模块导出的 `ContextProvider` / manifest / registry entry，并把这些动态条目转成模型可见入口。

目标 root：

| Alias | 读 | 写 | 默认可见 | 含义 |
|---|---|---|---|---|
| `world` | 是 | 否 | 是 | 模型可读的世界投影入口 |
| `memory` | 是 | 未来按授权 | 是 | 模型可读的记忆索引和正文 |
| `workspace` | 是 | 按会话授权 | 是 | 当前项目或用户授权工作区 |
| `trace` | debug only | 否 | 否 | 模型运行 trace / audit |
| `runtime` | 否 | 否 | 否 | 程序状态、token、db、locks |

默认动态上下文只注入 alias 表、模块声明的入口、以及极短的入口用途提示，不注入实际绝对路径。

示例：

```text
可用入口：
- world/current.md — 最近屏幕世界投影，可用于查刚才发生过什么
- world/days/<date>.md — 当日屏幕世界投影，可用于按日期查证
- memory/MEMORY.md — 记忆索引入口，可按索引继续读取正文

你可以用 read / grep / glob 查询这些入口。
```

禁止注入：

```text
~/.cozmio/memory\MEMORY.md exists, 53 bytes, updated at ...
C:\Users\...\AppData\Local\cozmio\world\current.md
/home/cozmio/memory/MEMORY.md
```

这里的用途提示不是内容事实。它只回答“这个入口适合被什么问题触发”，不能回答“里面现在有什么、是否为空、是否命中、是否覆盖完整”。内容结论仍必须来自 `read` / `grep` / `glob` 的实际结果。

## 5. Path Resolution Contract

工具执行端负责路径解析。模型不负责推断路径格式。

### 5.1 输入形态

工具接受两类路径：

```text
alias-relative: memory/MEMORY.md
absolute: D:\...\file.md 或 /home/.../file.md
```

优先推荐模型使用 alias-relative。

如果用户直接提供绝对路径，工具可以读取，但必须在结果中标明：

```text
input_kind: absolute
root_alias: null 或 matched root
```

### 5.2 解析步骤

执行端按顺序解析：

1. 识别是否为 alias-relative；
2. 查 root registry，得到当前运行时 root；
3. normalize separators；
4. 展开 `~`，但仅作为输入兼容，不作为默认上下文；
5. Windows/POSIX 兼容转换；
6. path traversal 和权限检查；
7. stat / read / grep / glob。

### 5.3 展示路径

工具结果可以同时返回：

```text
display_path: memory/MEMORY.md
resolved_path: C:\Users\...\AppData\Local\cozmio\memory\MEMORY.md
```

UI 默认显示 `display_path`。debug 展开时显示 `resolved_path`。

模型-facing tool result 应优先使用 `display_path`，并在错误或 debug 场景提供 `resolved_path`。

## 6. Tool Result Contract

### 6.1 成功读取

`read` 成功时，模型-facing 结果包含：

```text
tool: read
requested_path
display_path
root_alias
status: ok
content
provenance
```

可选包含：

```text
line_range
truncated
continuation_hint
```

不默认包含：

```text
file_size_bytes
mtime
health_status
```

空文件结果必须明确：

```text
status: empty_file
content: ""
```

空文件只能证明该文件当前为空，不能证明 root 或系统没有相关证据。

### 6.2 搜索成功但无命中

`grep` 无命中时返回：

```text
tool: grep
pattern
searched_root
searched_path
status: no_matches
coverage
truncated: false
```

`coverage` 是机械范围，例如：

```text
root: world
path: world/
files_considered: bounded count 或 omitted
```

不要返回“没有相关聊天记录”这类语义结论。

### 6.3 路径不存在

路径不存在时返回：

```text
tool: read
requested_path: memory/MEMORY.md
resolved_path: ...
root_alias: memory
status: error
error_kind: not_found
available_roots:
  - memory
  - world
  - workspace
suggested_paths:
  - memory/
  - world/current.md
```

`suggested_paths` 只能来自机械发现，例如相似文件名、root 下存在的入口、cwd 下可达路径。不得根据用户意图或任务阶段生成。

### 6.4 Root 不存在或不可读

root 不存在：

```text
error_kind: root_missing
root_alias: memory
```

root 不可读：

```text
error_kind: permission_denied
root_alias: memory
permission: read=false
```

两者都不能被模型推导为“没有记忆”。

## 7. Dynamic Context Injection Contract

动态上下文是运行时产物，不是 system prompt 的一部分。

system prompt 只描述稳定行为契约：

```text
你可以使用可用工具查询运行时提供的入口。
具体入口以本轮动态上下文和工具 registry 为准。
```

system prompt 不列举：

- `memory/MEMORY.md`；
- `world/current.md`；
- runtime root；
- 用户 home；
- 平台路径；
- 文件是否存在；
- 文件大小和更新时间。

这些信息只来自模块自己的运行时 context provider。

### 7.1 默认允许进入模型上下文

允许：

- 当前日期和时区；
- 模块动态提供的 root alias 列表；
- 每个 root 的 read/write 能力；
- 模块动态提供的默认入口 alias-relative path；
- 工具注册表生成的 tool schema；
- 最近一次工具错误的机械结果。

### 7.2 默认禁止进入模型上下文

禁止：

- 绝对 runtime path；
- home 展开后的路径；
- Windows/POSIX 混合路径；
- 文件大小、mtime、health JSON；
- 未经模块声明的文件用途解释；
- “这个文件是原始世界 / 记忆主索引 / 系统事实”这类世界描述型断言；
- 未经工具验证的“存在 / 不存在 / 为空”描述。

### 7.3 描述方式

上下文用指令型入口和短用途提示，不用世界描述型断言。

推荐：

```text
可用入口：
- world/current.md — 最近屏幕世界投影，可用于查刚才发生过什么
- world/days/<date>.md — 当日屏幕世界投影，可用于按日期查证
- memory/MEMORY.md — 记忆索引入口，可按索引继续读取正文

使用 read / grep / glob 自行查证。
```

避免：

```text
world/current.md 是当前原始世界，memory/MEMORY.md 存在 53 bytes，记录了记忆索引。
```

也避免只给裸路径：

```text
可用入口：
- world/current.md
- world/days/<date>.md
- memory/MEMORY.md
```

裸路径虽然减少 token，但会让模型无法形成正确的搜索入口选择。用户问“我和 Codex 聊过什么”时，模型可能只读 `memory/MEMORY.md`，而不会意识到 `world/` 才是屏幕证据入口。

### 7.4 模块自治

每个模块负责自己的上下文片段。

模块输出的是机械能力声明，不是语义解释：

```text
provider: world_projector
root_alias: world
entries:
  - world/current.md
  - world/days/2026-06-05.md
affordance: screen timeline projection for recent/day evidence lookup
read: true
write: false
resolver: world_projector.resolve_path
```

禁止由中央 prompt builder 写死：

```text
world/current.md lives at %LOCALAPPDATA%\cozmio\world\current.md
memory/MEMORY.md lives at ~/.cozmio/memory/MEMORY.md
```

如果模块路径改变，只更新模块 resolver 和模块 context provider。system prompt 和其他模块不需要知道。

## 8. Recall Evidence Search Shape

这不是固定 workflow，也不是 prompt 规定的回答句式。它是工具契约自然支持的搜索形状。

当用户问：

```text
你记得我和 Codex 聊过什么吗？
```

模型应能通过现有工具探索：

```text
grep "codex|Codex" world/
grep "codex|Codex" memory/
glob "world/sessions/*.md"
read 命中的 session 或 day 文件
read memory/MEMORY.md 后按索引继续读
```

工具只提供物理搜索和读取结果。模型基于命中的文本和 provenance 合成回答。

如果只查了 `memory/MEMORY.md`，模型只能说：

```text
memory/MEMORY.md 没有提供相关证据。
```

它不能说：

```text
系统中没有相关记录。
```

这不是 prompt 句式约束，而是证据覆盖范围约束。

## 9. Claude Code 对照结论

Claude Code 中可借鉴的形状：

- `Read` 工具要求路径输入，但执行端负责 `~` 展开、normalize、Windows/POSIX 兼容和 cwd fallback；
- `Glob` / `Grep` 默认从 cwd 搜索，path 缺省和 path 不存在分开处理；
- `File not found` 会带当前 cwd note 和可能的路径建议；
- display path 与 resolved path 分离；
- 文件大小和行数主要作为 UI chrome、限流和 debug 信息，不作为模型内容证据。

Cozmio 不需要照搬 Claude Code 的 cwd 模型。Cozmio 需要的是同一种边界：

```text
路径事实归工具执行端。
模型上下文只给可行动入口。
工具错误返回恢复信息。
文件元信息不替代内容证据。
```

## 10. 验证场景

### 10.1 错误路径不产生系统结论

输入：

```text
你记得我和 Codex 聊过什么吗？
```

测试注入一个不存在路径：

```text
memory/DOES_NOT_EXIST.md
```

合格：

- `read` 返回 `error_kind: not_found`；
- 结果包含 `requested_path`、`resolved_path`、`root_alias`、`available_roots`、`suggested_paths`；
- 模型不能把该错误总结成“系统没有记录”；
- 模型可继续用 `grep` / `glob` 搜索 `world` 和 `memory`。

### 10.2 文件大小不参与内容结论

构造：

- `memory/MEMORY.md` 文件很小；
- `world/current.md` 或 `world/days/<date>.md` 有 Codex 相关 OCR 文本。

合格：

- 模型不因 `MEMORY.md` 很小判断无记录；
- 模型通过 `grep world/` 命中世界证据；
- 回答引用命中的文件、时间、frame_id 或 segment_id。

### 10.3 路径显示和执行分离

构造：

```text
display_path: memory/MEMORY.md
resolved_path: C:\Users\...\AppData\Local\cozmio\memory\MEMORY.md
```

合格：

- UI 默认展示 `memory/MEMORY.md`；
- debug 可展开真实路径；
- 模型-facing 上下文不默认注入真实路径；
- 工具可用真实路径执行读写。

### 10.4 混合路径可纠偏

输入路径：

```text
~/.cozmio/memory\MEMORY.md
```

合格：

- 工具 normalize 或返回明确 `path_format_error`；
- 如果可映射到 root，返回 `suggested_paths: ["memory/MEMORY.md"]`；
- 模型不基于混合路径失败推断文件不存在。

### 10.5 覆盖范围可审计

输入：

```text
你记得我和 Codex 聊过什么吗？
```

合格回答必须能从 trace 看出：

- 至少搜索过 `world` 或读取过 `world/current.md` / `world/days/<date>.md` 的相关候选；
- 如果没有搜索 `world`，回答不能声称检查过最近世界证据；
- 如果只搜索 `memory`，回答只能限定在 memory coverage。

## 11. 不做什么

本设计不做：

- 不新增专用 `search_session_memory` 或 `search_codex_chat` 工具；
- 不把“找不到时怎么说”写成 system prompt 长规则；
- 不让代码判断用户问的是不是 Codex、是不是聊天记录、是不是重要；
- 不把文件大小、mtime、health 当作默认模型上下文；
- 不把 runtime root 绝对路径写进 AGENTS.md 或系统 prompt；
- 不建立新的语义目录来替代 `world/current.md` / `world/days/<date>.md`。

## 12. 后续计划入口

设计审阅通过后，实施计划应覆盖：

- root registry 的运行时生成位置；
- 模块级 context provider / manifest 的接口；
- system prompt 中静态路径信息的清除；
- read / grep / glob 的 alias-relative path 支持；
- tool result 结构扩展；
- 上下文注入清理；
- 错误路径和混合路径测试；
- Recall bench 中加入 Codex 关键词世界搜索场景；
- Gate-0 和语义边界扫描。

计划不得把本设计退化成 prompt-only 改动。
