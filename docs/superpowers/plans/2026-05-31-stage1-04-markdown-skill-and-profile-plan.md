# Stage 1 Plan 04：Runtime Markdown Skill 与单文件个人画像

日期：2026-05-31

输入 spec：
- `docs/superpowers/specs/2026-05-31-stage1-context-compression-and-world-agent-design.md`
- `cozmio_stage1_targets.md`

Tier：2

## Current Truth

- 真实运行时数据根目录是 `%LOCALAPPDATA%\cozmio`，当前机器对应 `C:\Users\29913\AppData\Local\cozmio`。
- 当前 `read/grep/glob` 工具的 allowlist 只包含 `<data_dir>/world` 和 `<data_dir>/memory`。
- 当前运行时已存在 `<data_dir>/memory/{facts,lessons,open_questions,preferences,procedures,recall_traces}`、`<data_dir>/world/current.md`、`<data_dir>/world/days/*.md`、`<data_dir>/human_context.md`。
- 旧计划写 `skills/` 和 `profile/` 根目录，这会脱离现有工具 allowlist，不能作为 Stage 1 落地点。
- 个人画像不需要拆成多个 topic 文件；Stage 1 只保留一个用户可读、可编辑、可删除的 Markdown 文件。

## OpenHuman 借鉴边界

- 借鉴：本机长期记忆以文件树形式存在，像 Memory Tree / Markdown vault 一样可读、可编辑、可迁移。
- 借鉴：大量世界内容进入主模型前先压缩，长期文件只保存能被后续上下文重新读到的文本。
- 不借鉴：大量 connector、专用业务工具、数据库语义树、自动把模型判断写入长期画像。

## Runtime Layout

```text
%LOCALAPPDATA%\cozmio\
  world\
    current.md
    days\YYYY-MM-DD.md
  memory\
    profile.md
    skills\<slug>.md
    compact\...
    recall_traces\...
```

规则：
- `memory/profile.md` 是唯一个人画像文件。
- `memory/skills/*.md` 是可复用 Markdown 能力文件。
- `human_context.md` 是现有遗留/过渡文件；Stage 1 不把它作为新的写入源。
- 所有 Recall 可读长期文本必须落在 `world/` 或 `memory/` 下。

## Acceptance Evidence

- Gate-0 exit 0。
- `read/grep/glob` 能读取 `%LOCALAPPDATA%\cozmio\memory\profile.md`。
- 用户确认后生成 `%LOCALAPPDATA%\cozmio\memory\skills\<slug>.md`。
- 用户确认、编辑或删除后更新 `%LOCALAPPDATA%\cozmio\memory\profile.md`。
- 后续 chat 通过 `glob/grep/read` 读到 `memory/skills/*.md` 或 `memory/profile.md`。
- Bench trace 证明 skill/profile 文本影响最终自然语言回答。

## RP-1：Runtime Skill Store

**Current Truth**
- 当前工具只允许读取 `<data_dir>/world` 和 `<data_dir>/memory`。
- 因此 Skill 不能落在仓库目录，也不能落在 `<data_dir>/skills`。

**Implementation Shape**
- 新建 `<data_dir>/memory/skills/`。
- 保存动作只写普通 Markdown。
- 文件名使用 slug，内容由模型自然语言生成，用户确认后写入。
- 代码只校验路径、扩展名、大小、写入权限。
- 代码不解析 Markdown 标题、段落、列表的业务含义。

**Key Path Tracing**

```text
assistant suggests reusable markdown
  -> user confirms save
  -> write <data_dir>/memory/skills/<slug>.md
  -> future glob/grep/read under memory/
  -> model uses text naturally
```

**Risk -> Detection**

| 风险 | 检测 |
|---|---|
| Skill 落到仓库目录或 data root 外 | command test checks canonical path starts with `<data_dir>/memory/skills` |
| Skill 变成 JSON schema | file extension/content test |
| 未确认自动保存 | UI/command test requires explicit confirmation token |
| 代码解析 Skill 段落 | scan for SkillDraft/schema parser; not allowed |

**Acceptance Evidence**
- `%LOCALAPPDATA%\cozmio\memory\skills\*.md` fresh after user confirmation。

## RP-2：Repeated Pattern To Skill Proposal

**Current Truth**
- “长时间重复经验沉淀成 skill”的目标成立。
- “自动按次数阈值生成 skill”的实现不成立，因为代码会决定语义。

**Implementation Shape**
- 压缩器和主 Agent 只把可读事实、会话摘要、工具结果放进上下文。
- 模型可以在最终回答中自然提出：

```text
我看到这类流程多次出现。你要不要把我刚整理出的做法保存成一个 Markdown skill？
```

- 用户确认前不写入 `memory/skills/`。
- 如果未来需要后台候选，只能写普通 Markdown 草稿到 `<data_dir>/memory/inbox/`，并标记为待用户确认；Recall 不把它当已生效 skill。
- Stage 1 不实现代码阈值、重复计数语义、候选评分。

**Key Path Tracing**

```text
world sessions + compact summaries
  -> model reads via tools
  -> model proposes markdown skill in final answer
  -> user confirms
  -> write memory/skills/<slug>.md
```

**Risk -> Detection**

| 风险 | 检测 |
|---|---|
| 代码按次数阈值判断重复 | semantic scan |
| prompt 强制固定输出段落 | prompt scan |
| 未确认候选被当成正式 skill | bench checks `memory/inbox` is not listed as skill root |

**Acceptance Evidence**
- Fixture 中模型可提出 Markdown skill，但无 fixed schema。
- 未确认时 `memory/skills/` 没有新增文件。
- 确认后 `memory/skills/<slug>.md` fresh。

## RP-3：Single Profile Markdown

**Current Truth**
- 当前已有 `<data_dir>/human_context.md`，内容说明路径问题和用户长期关注点。
- Stage 1 需要一个个人画像文件，不需要 `profile/work-style.md`、`profile/projects.md`、`profile/preferences.md` 多文件拆分。

**Implementation Shape**
- 新建或迁移到 `<data_dir>/memory/profile.md`。
- `memory/profile.md` 是普通 Markdown。
- 写入必须来自用户确认，或用户明确要求“记住/更新我的画像/删除画像”。
- 用户可以编辑整个文件，也可以删除整个文件。
- 如需兼容现有 `human_context.md`，只做一次性迁移或只读导入，不继续双写。
- 代码不解析画像内容，不提取 preference_score，不把画像拆成字段。

**Key Path Tracing**

```text
user confirms profile update
  -> write <data_dir>/memory/profile.md
  -> future context bundle lists memory/profile.md path
  -> model may read via read/grep/glob
```

**Risk -> Detection**

| 风险 | 检测 |
|---|---|
| 自动画像无用户确认 | write path test |
| 画像被拆成多个业务文件 | path test rejects `<data_dir>/profile/*.md` creation |
| profile 内容进 Bronze/Silver | path scan |
| 用户无法删除 | command test |

**Acceptance Evidence**
- 创建、编辑、删除 `memory/profile.md` 的 command tests。
- `read("~/.cozmio/memory/profile.md")` 成功。

## RP-4：Skill/Profile Recall

**Current Truth**
- 不新增 `skill_search` 或 `profile_search`；this business tool is not allowed.
- 现有通用工具已经允许读取 `<data_dir>/memory`。

**Implementation Shape**
- context bundle 告诉模型：

```text
长期 Markdown 在 ~/.cozmio/memory/profile.md 和 ~/.cozmio/memory/skills/ 下。需要时用 glob/grep/read。
```

- No special tools.
- `grep` 默认仍搜 `world/`；需要查长期记忆时由模型显式传 `path="~/.cozmio/memory"`。

**Key Path Tracing**

```text
chat question
  -> model sees available memory paths
  -> glob/grep/read ~/.cozmio/memory/profile.md or ~/.cozmio/memory/skills
  -> final answer references text
```

**Risk -> Detection**

| 风险 | 检测 |
|---|---|
| 新增 skill_search | Gate-0 fail; not allowed |
| 模型不知道 memory 路径 | context bundle snapshot test |
| 模型不读文件 | bench tool use fail |

**Acceptance Evidence**
- bench case `markdown_skill_recall` PASS。
- bench case `profile_recall` PASS。
- trace includes `read` or `grep` path under `<data_dir>/memory`。

## M1/M2/M3

- M1：master includes store/commands/UI.
- M2：save commands reachable; `read/grep/glob` can read `<data_dir>/memory/profile.md` and `<data_dir>/memory/skills/*.md`.
- M3：fresh `memory/profile.md` or `memory/skills/*.md` and later tool read trace.

## A-F 自审

- A-F satisfied by runtime data root, direct file outputs, and bench cases.
