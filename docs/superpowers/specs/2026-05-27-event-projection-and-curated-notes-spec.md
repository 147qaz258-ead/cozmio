# Event Projection + Curated Notes Spec — 世界结构与工具表的最终锁

Date: 2026-05-27
Type: 顶级架构 spec(位于 world-anchor 之下,其他所有 anchor 之上)
Status: Drafted v2(放权路线), awaiting user accept

## v2 修订说明(2026-05-27 同日)

v1 草案锁的是"代码切片 + 模型只能读固定 view",v2 改为 **"代码按自然时间分桶 + 模型自己用 read/grep/glob 探索"**(借鉴 Claude Code 路线)。

修订原因:v1 的"5 个固定 view + INDEX.md"实际上让代码替模型决定了"什么是 now / 什么是 recent / 什么是今天",这违反 AGENTS.md 第一硬约束(代码不传意图,代码不合成语义)。v2 把决定权交回模型:派生层只做时间分桶(自然日 + 滑动窗口),内容是原始 event 按时间排,模型用 read+grep+glob 自由探索。

证据:Claude Code 源码 `src/tools/{FileReadTool,GrepTool,GlobTool}/prompt.ts` 的核心句"You can access any file directly...recommended to read the whole file by not providing these parameters"——工具不替模型做选择。

## Anchors / Inputs

上游(精神来源,本 spec 不修改):
- `docs/superpowers/specs/2026-05-27-world-anchor.md` — 存在层(为什么要有世界)

被本 spec **覆盖 / 修订** 的下游 anchor:
- `docs/superpowers/specs/2026-05-25-bronze-silver-gold-anchor.md` → **Superseded**(Bronze/Silver/Gold 三层叙事被替换为 Event Log + Materialized Views + Curated Notes 的 2+1 结构)
- `docs/superpowers/specs/2026-05-26-recall-agent-loop-tool-fault-anchor.md` → **Amended**("≤ 7 工具" 条款降级为 "= 3 工具:read + grep + glob,带 offset/limit/output_mode 参数"。其他条款保留)

被本 spec **升级** 的讨论稿:
- `docs/superpowers/specs/2026-05-27-silver-as-markdown-discussion.md` → **Adopted**(其方向被本 spec 形式化锁定)

被本 spec **召回** 的 plan:
- `docs/superpowers/plans/2026-05-27-curator-evolution-and-bootstrap-plan.md` 的 RP-3(Silver 派生相关)被召回,等本 spec 实施完成后重写

工程依据:
- Claude Code 源码 `src/tools/FileReadTool/prompt.ts`(放权路线 prompt 模板)
- Claude Code 源码 `src/tools/GrepTool/prompt.ts`(ripgrep + glob filter + output_mode)
- Claude Code 源码 `src/tools/GlobTool/prompt.ts`(mtime 排序,代码不替模型判断"哪个最新")
- InfiAgent: Infinite-Horizon Framework (2601.03204, 2026-01)
- Memory as Action (2510.12635, 2026-05)
- Folder Structure as Agent Architecture (2603.16021, 2026)
- Sleeper Channels and Provenance Gates (2605.13471, 2026-05) — 安全防御依据,保留路径白名单

---

## 0. 这份 spec 是什么

**一次性把世界结构、派生策略、工具表、CLI、消费形态全部锁死,后续 PR / spec / plan 不许再讨论这些问题。**

锁定后,任何与本 spec 冲突的提议:
- 走 amend 流程修订本 spec(成本高,需要新证据)
- 不走 amend = 直接拒绝,review 一票否决

特别强锁的部分:
- **工具表 = 3**(read + grep + glob),参数自由度参照 Claude Code 同款
- **派生层禁止做语义切片**——只做"按自然日分桶"和"滑动时间窗",不做 30 分钟 / 6 小时 / today 这类语义命名

---

## 1. 世界的真实结构(替代 Bronze/Silver/Gold)

### 1.1 锁定:2+1 结构

```
┌──────────────────────────────────────────────────────┐
│  EVENT LOG  (append-only,真事实)                     │  ← 必有
│  • OS event / OCR / fact_stream / window track       │
│  • 实现:SQLite + JSONL 维持现状                     │
│  • 不是给模型读的,给派生层读的                       │
└────────────────┬─────────────────────────────────────┘
                 │ projections (纯函数,机械,代码做)
                 ▼
┌──────────────────────────────────────────────────────┐
│  MATERIALIZED VIEWS  (派生现态,markdown)              │  ← 必有
│  • current.md                ← 滑动窗口(默认 30 min) │
│  • days/YYYY-MM-DD.md        ← 自然日分桶            │
│  • 删了能重建,纯函数 f(event_log) → md               │
│  • 这是模型 / agent / 外部消费者的统一入口           │
│  • 模型用 read + grep + glob 自由探索                │
└──────────────────────────────────────────────────────┘
                 ⊥
                 ⊥  完全不在派生管道里
                 ⊥
┌──────────────────────────────────────────────────────┐
│  CURATED NOTES  (模型反思笔记,markdown)              │  ← 独立模块
│  • memory/decisions/*.md                             │
│  • memory/facts/*.md                                 │
│  • memory/lessons/*.md                               │
│  • memory/open_questions/*.md                        │
│  • memory/preferences/*.md                           │
│  • memory/procedures/*.md                            │
│  • 由 Curator agent 写,不从 Event Log 派生           │
│  • 删了不能重建,这是模型的判断结果                   │
└──────────────────────────────────────────────────────┘
```

### 1.2 为什么不再叫 Bronze/Silver/Gold

| 原 anchor | 实际是什么 | 为什么名字误导 |
|---|---|---|
| Bronze(原始世界) | Event Log | 本身没问题,但和 Silver/Gold 同管道叙事错 |
| Silver(机械派生) | Materialized Views | 旧 anchor 留作"未实施口子",造成 Gold 长不出来 |
| Gold(模型消费) | 把 Materialized Views + Curated Notes 混在一层 | 同一层里既有派生 view 又有模型笔记,触发条件 / 节奏 / 数据流不同,混在一起就死锁 |

**根本错误**:旧 anchor 把"机械派生"和"模型反思"放在同一管道的不同台阶。它们不是同一管道。

**修正**:
- Materialized Views 是 Event Log 的纯函数投影,代码做,实时
- Curated Notes 是模型读完世界后写的笔记,模型做,触发由 Curator 自己决定

### 1.3 工程语言对照(用 30 年成熟术语)

| 本 spec 用 | 学术家族 | 工业实现参考 |
|---|---|---|
| Event Log | Event Sourcing(Greg Young 2010) | Datomic / EventStoreDB / Kafka log |
| Materialized Views | CQRS Read Models / IVM | Materialize / TimescaleDB cont. agg / Salsa |
| Projections | 纯函数 f(events) → view | DCQRS / Differential Dataflow |
| Curated Notes | Application memory / agent reflection | Generative Agents reflections / A-MEM / ByteRover |

**采用学术家族术语的理由**:Bronze/Silver/Gold 是 Databricks 市场词,不是技术词,语义上多义。Event Sourcing / Projections / Curated Notes 在学术与工业界已锁定 30 年。本 spec 之后,代码、文档、PR、commit message **统一使用学术家族术语**。

---

## 2. Materialized Views(派生层)的工程契约

### 2.1 路径锁

**唯一**派生输出根目录:

```
%LOCALAPPDATA%\cozmio\world\        (Windows)
~/.cozmio/world/                    (跨平台抽象路径,本 spec 后续以此为准)
```

**子树锁(本 spec 一旦 Active,后续 spec 不许再加同级目录,不许再加 INDEX.md / now.md / recent.md / windows/ / segments/ 这些 v1 风格命名)**:

```
~/.cozmio/world/
├── current.md                    # 滑动窗口:过去 N 分钟原始 event(默认 30 min)
└── days/
    └── YYYY-MM-DD.md             # 自然日分桶,当天所有 event 按时间序

(没有 INDEX.md,模型用 glob 自己看目录)
(没有 now.md / recent.md / today.md,这些是语义命名,违反派生层"机械分桶"原则)
```

**已知未决**:
- current.md 的窗口默认 30 分钟,可能改成 60 / 6h,跑通后看真数据决定。这是**唯一允许调整**的语义参数,且必须是"按时间长度",不许按窗口数量 / 事件数量
- 是否加 days/<date>/segments/<id>.md(每段单独文件)留到第二轮 plan 决定;但**绝对不**加 now.md / today.md / recent.md / windows/ 这些 v1 命名

### 2.2 派生函数契约

派生层**只**做 2 件事,各对应一个纯函数:

```rust
// 概念签名,非最终 API,plan 阶段细化

// 滑动窗口:过去 N 分钟所有 event 按时间序
fn project_current_md(
    events: &[Event],              // 时间过滤后的子集
    window_duration: Duration,
    now: SystemTime,
) -> String;

// 自然日分桶:某天所有 event 按时间序
fn project_day_md(
    events: &[Event],              // 该日的子集
    date: NaiveDate,
) -> String;
```

**Event 包括**:
- fact_stream WindowSnapshot(窗口切换 / 心跳)
- screen_memory FrameFullRow(OCR 帧)
- screen_memory Segment 边界事件

**纯函数 = **:
- 同输入同输出(给定 events + 时间,任何时候跑都输出相同 markdown)
- 没有副作用(除了写文件,且写文件由 runner 做不在 project 函数内)
- 不调用 LLM(机械派生不许语义合成)
- 不读其他 .md(view 之间不互相依赖)
- **不过滤**(任何 event 都进 markdown,代码不许判断"哪些重要")

**重建保证**:删除 `~/.cozmio/world/` 整个目录,启动 cozmio,5 分钟内必须从 Event Log 重建出 current.md + 当天的 days/<today>.md。历史 days 的 backfill 留下次 plan(本 spec §10 已知未决)。

### 2.3 派生触发

**current.md**:
- 1Hz polling fact_stream + screen_memory,有新 event 就重派
- 简单时间窗滑动

**days/<today>.md**:
- 1Hz append 新 event(原子 tmp+rename 整文件 / 或 append-only 写,plan 决定)
- 跨天时(00:00:00)关闭旧 days/<yesterday>.md,开新文件

**历史 days/<date>.md(backfill)**:
- 启动时检查 days/ 目录是否有空缺(基于 event log 时间范围 vs 已存在文件)
- 有空缺就后台 backfill,**不阻塞** current.md 的 1Hz tick
- 用 watermark 文件 `~/.cozmio/world/_watermark.json` 记录 backfill 进度,断电重启可继续

### 2.4 派生 markdown 必须包含的 frontmatter

**强制锁,每份派生 .md 顶部必须有**:

```markdown
---
generated_at: 2026-05-27T14:23:11Z
generated_by: world_projector v0.1
projection_fn: project_current_md   # 或 project_day_md
window_kind: sliding_30min          # 或 day:2026-05-27
event_log_hash: <sha256 first 16 hex of (event_id_first..event_id_last)>
event_count: 4523
trust_level:
  hard_facts: [window_title, process_name, pid, ts_ms]
  ocr_text: untrusted
provenance:
  fact_stream_jsonl: <path>
  screen_memory_db: <path + range>
---
```

**为什么强制 frontmatter**:
- `generated_at` / `event_log_hash`:重建可验证(同输入同输出)
- `event_count`:模型一眼看到这文件大小,自己决定要不要 offset/limit
- `window_kind`:模型一眼看到 view 是什么粒度
- `trust_level`:**Sleeper Channels 论文(2026-05)** 攻击面防御。OCR text 是攻击面(屏幕上恶意文本可被 OCR 进入派生 view → 后续被 agent 读到 → 触发动作)
- `provenance`:满足 AGENTS.md 第一硬约束"事实必须可从 OS 复现"

### 2.5 禁止内容

派生层**禁止**:
- 出现 AGENTS.md FORBIDDEN_FIELDS(`is_oscillating` / `just_arrived` / `last_switch_direction` / `stuck` / `task_stage` / `user_intent` / `workspace_hint` / `urgency` / `importance` / `is_focused` / `auto_remember_model_output`)
- 调用 LLM
- 写"用户正在做 X" / "用户在编码" 这类自然语言叙事(代码合成的语义)
- **任何过滤**(OCR 看到 "×" 是关闭按钮还是数据,代码不知道,留给模型)
- 跨 view 依赖(view A 读 view B 内容)
- 缓存(view 是函数输出,不是缓存层。要快就让函数变快)
- 切片智能(没有"30 分钟 / 6 小时 / today"这类语义命名;唯一允许的时间粒度是**自然日**和**单一滑动窗口**)
- 维护 INDEX.md(模型用 glob 自己看目录)
- 排序非时间字段(只允许按 timestamp 升序;按"重要性 / 频率"排序 = 语义判断,禁止)

### 2.6 派生层的代码权限边界(回应"代码决定语义"质疑)

派生层是"代码搬运,不是代码合成"。但搬运本身需要回答 3 个问题,这 3 个问题的答案决定派生层是否违反 AGENTS.md 第一硬约束。

#### 代码可以决定的(机械边界,允许)

| 决定 | 例子 | 为什么允许 |
|---|---|---|
| 时间粒度 | days 是自然日,current 是过去 N 分钟 | 时间是 OS 事实,不是语义 |
| 数量上限 | 无(events 全进 markdown) | 不做数量过滤 |
| 来源选择 | current.md / days/.md 都来自 fact_stream + screen_memory | 来源是物理 schema,不是语义 |
| 物理形状 | frontmatter / `## HH:MM:SS <Reason>` 段头 | 形状是排版,不是判断 |
| 路径白名单 | 模型只能 read ~/.cozmio/{world,memory}/ | 安全沙箱,不是判断 |
| 时间排序 | 按 ts_ms 升序 | 时间是物理量 |

#### 代码不许决定的(语义判断,禁止)

| 禁止 | 例子 | 为什么禁止 |
|---|---|---|
| 重要性 / 优先级 | "把高重要事件放前面" | 重要性是语义,要让模型看完后自己判 |
| 相关性 | "把跟当前任务相关的放进来" | 任务是语义概念 |
| 类别 / 标签 | "工作 / 休息 / 编码" | 类别是模型工作 |
| 总结 / 摘要 | "用户最近在做 X" | 这是合成,不是搬运 |
| 过滤 | "去掉无效 OCR" / "去掉 Heartbeat" | 有效无效是模型判 |
| 命名暗示语义 | now.md / recent.md / today.md / important.md | 命名也是合成 |

#### 自检准则:"这个决定是不是看着钟表 / 数字就能做?"

- 看时间(过去 30 分钟)→ ✅ 允许(钟表)
- 数 event(没数量限制)→ ✅ 允许(无判断)
- 看路径(read 子树外拒绝)→ ✅ 允许(沙箱)
- 看内容判断(看 OCR 内容决定是否进来)→ ❌ 禁止
- 看模式判断("用户在切窗口")→ ❌ 禁止

如果一个决定无法只看时间 / 数量 / 路径就完成,它就是语义判断,不许进派生层。

---

## 3. Curated Notes(独立模块)的工程契约

### 3.1 路径锁

```
~/.cozmio/memory/
├── decisions/
├── facts/
├── lessons/
├── open_questions/
├── preferences/
└── procedures/
```

每个子目录下任意数量 .md 文件,文件名格式 `YYYY-MM-DD-<slug>.md`。

### 3.2 写入主体

**只有 Curator agent 写。** 任何其他代码路径写 `~/.cozmio/memory/` = bug。

派生层(world projector)**禁止**写 memory/。Memory 不是从 Event Log 投影出来的。

### 3.3 frontmatter 契约(继承 memory-curator-design)

```markdown
---
created_at: 2026-05-27T14:23:11Z
created_by: curator-agent v0.x
category: lessons | decisions | facts | open_questions | preferences | procedures
evidence_refs:
  - frame_id: <id>
  - segment_id: <id>
  - trace_id: <id>
trust_level: model_synthesized
---
```

**evidence_refs 必填**。没有 evidence_ref 的 memory 文件 = bug,自动检测可拒绝。

### 3.4 触发(继承现有 Curator 设计,本 spec 不重写)

Curator 的触发条件(trace tokens 累积 / thumbs_down / md size 等)由 Curator 自己 spec 锁,本 spec 不重复。

**唯一加锁**:Curator 写文件时**必须**写在 `~/.cozmio/memory/<category>/`,**不许**写在 `~/.cozmio/world/`。

---

## 4. 工具表 — 强锁(后续不许讨论)

### 4.1 工具签名(参照 Claude Code 路线)

**整个 cozmio 系统对外暴露的工具表 = 3 个**:

```
read(path: string, offset?: int, limit?: int) -> string
  - path: 必须以 "~/.cozmio/world/" 或 "~/.cozmio/memory/" 开头
  - offset: 起始行(1-indexed),可选,默认 1
  - limit: 读多少行,可选,默认 2000(同 Claude Code)
  - 返回:cat -n 格式的文本(line numbers + content)
  - 推荐:对小文件不传 offset/limit,直接读全文
  - 错误:超出 path 白名单 → 返回 error,模型可读到 error 信息

grep(pattern: string, options?: GrepOptions) -> string
  GrepOptions:
    - path?: string                         # 过滤路径,默认 ~/.cozmio/world/ 全树
    - glob?: string                         # 文件 glob filter,如 "days/*.md"
    - output_mode?: "content" | "files_with_matches" | "count"  # 默认 files_with_matches
    - case_sensitive?: bool                 # 默认 false
    - multiline?: bool                      # 默认 false
    - max_results?: int                     # 默认 100
  - pattern: ripgrep 正则
  - 返回:依 output_mode 决定格式

glob(pattern: string) -> string
  - pattern: glob 模式,如 "world/days/*.md" / "memory/**/*.md"
  - 必须落在 ~/.cozmio/{world,memory}/ 子树内
  - 返回:文件路径列表 + mtime,按 mtime 倒序(最新在前)
```

**Curator 单独有 write 工具**(只对 curator-agent 暴露,recall_agent 不可用):

```
write(path: string, content: string) -> ()
  - path: 必须以 "~/.cozmio/memory/" 开头
  - 不可写 world/(派生层禁区)
  - 写入策略由 Curator 自己 spec 锁
```

### 4.2 删除当前 4 工具

下列工具**必须删除**(在派生层 + 新工具落地后):

- `grep_screen` → 用 `grep(pattern, {path: "~/.cozmio/world/"})` 代替
- `read_screen` → 用 `read("~/.cozmio/world/<path>")` 代替
- `grep_memory` → 用 `grep(pattern, {path: "~/.cozmio/memory/"})` 代替
- `read_memory` → 用 `read("~/.cozmio/memory/<path>")` 代替

**删除时机**:派生层 MVP(current.md + days/today.md)跑通 + 新 read/grep/glob 工具落地后立即删,不等所有 view 完成。

### 4.3 为什么是 3 不是 2 不是 4 不是 7

**v1 锁的"= 2"(read + grep)被 v2 改为"= 3"(read + grep + glob)**。

修订理由(借鉴 Claude Code 源码,2026-05 实测):

| 候选数量 | 问题 |
|---|---|
| 1(只 read) | 没法 explore,模型必须先 ls 才能 read,但 ls 也是 read 的一种,合并不自然 |
| 2(read + grep) | grep 在不传 pattern 时勉强可以当 ls 用,但语义不清。Claude Code 实测保留 glob 是有原因的:**glob 返回 mtime 排序**,这是模型决定"哪个最新"的关键信号 |
| **3(read + grep + glob)** | **Claude Code 同款。覆盖"知道路径就读" + "找内容" + "找文件"三场景。三者职责不重叠** |
| 4+(加 ls / find / cat / less) | 工具描述膨胀,system prompt 长,模型选错率上升 |

**关键洞见(从 Claude Code 源码读出)**:
- `read` 默认推荐"读全文"——`"recommended to read the whole file by not providing these parameters"`
- `glob` 返回**按 mtime 倒序排列**——这件事 Claude Code 不让代码替模型做"哪个最新",而是**给原始 mtime 让模型看**
- `grep` 提供 3 种 output_mode——**模型自己选**输出形态
- 路径在工具签名上**不限制**(Claude Code 是开放整个文件系统),cozmio 因为 Sleeper Channels 攻击面**保留** `~/.cozmio/{world,memory}/` 沙箱,但**子树内完全自由**

### 4.4 借鉴 Claude Code 路线的依据(放权,不收紧)

源码摘录(`src/tools/FileReadTool/prompt.ts`):

> "Reads a file from the local filesystem. **You can access any file directly by using this tool.** Assume this tool is able to read all files on the machine. ...**recommended to read the whole file by not providing these parameters**"

`src/tools/GrepTool/prompt.ts`:

> "Output modes: `content` shows matching lines, `files_with_matches` shows only file paths (default), `count` shows match counts"

`src/tools/GlobTool/prompt.ts`:

> "Returns matching file paths sorted by modification time"

**这三段共同建立了 Claude Code 的工具哲学**:

1. **代码不替模型选**——offset/limit 默认全读、output_mode 模型选、mtime 给原始
2. **路径透明**——模型一眼看到文件全路径,可以基于路径决定下一步
3. **多工具职责正交**——read 看内容、grep 找内容、glob 找文件,三者不重叠

cozmio 路线 v2 全套借鉴这三条,**唯一改动**:子树白名单(因 Sleeper Channels 必要)。

### 4.5 加新功能的法定路径

后续任何"我想让 agent 知道 X" / "我想让 agent 能查 Y" 类需求:

| ❌ 不许做 | ✅ 必须做 |
|---|---|
| 加新工具 | 加新派生 markdown 路径(在 world/ 子树) |
| 改工具签名 | 改派生函数 |
| 给工具加领域参数(如 `since_minutes`) | 让模型用 grep 时间戳实现 |
| 写专用 RPC(如 `get_now_situation`) | 写 CLI 子命令(也只是文件薄包装) |
| 维护 INDEX.md / catalog.md | 模型用 glob 自己看 |

**唯一例外**:Curator 的 write 工具(已在 §4.1 列)。recall_agent 永远只读。

### 4.6 Amend `recall-agent-loop-tool-fault-anchor.md`

本 spec Active 后,`recall-agent-loop-tool-fault-anchor.md` 第三章"工具 ≤ 7,grep + read 双工具模型"修订为:

> **工具 = 3(read + grep + glob),参数自由度参照 Claude Code 同款。Curator 额外有 write,但 recall 不用。**

其他章节(ChatResponseStatus 四态 / 五层异常透传 / reactor 不替模型说话)**保留不动**。

---

## 5. CLI(跨项目消费入口)— 强锁

### 5.1 命令清单

```bash
cozmio world current                   # cat ~/.cozmio/world/current.md
cozmio world day <YYYY-MM-DD>          # cat ~/.cozmio/world/days/<date>.md
cozmio world today                     # = cozmio world day $(today)
cozmio world glob <pattern>            # 列 world/ 下匹配文件 + mtime
cozmio world grep <pattern> [--path P] [--glob G] [--mode M]
                                       # 在 world/ 跑 ripgrep

cozmio memory glob <pattern>           # 列 memory/ 下匹配文件 + mtime
cozmio memory read <category>/<file>   # cat ~/.cozmio/memory/<category>/<file>
cozmio memory grep <pattern>           # 在 memory/ 跑 ripgrep

cozmio events tail [--since DUR]       # 直接看 Event Log(给开发者调试,不是给 agent 的入口)
```

### 5.2 强锁原则

- CLI **只是**文件系统薄包装。不引入任何业务逻辑。
- CLI 输出**永远是文本**(markdown / 纯文本),不是 JSON 不是 protobuf
- 退出码:0 = 成功;1 = 文件不存在;2 = 派生层未启动;3 = 路径越界
- 任何外部 agent(Claude Code / Hermes / 任意 Linux 工具)用 stdin/stdout 都能消费

### 5.3 跨项目消费等价性

cozmio **自己的** recall_agent 调 `read("~/.cozmio/world/current.md")` 和**外部** Claude Code 跑 `cozmio world current` **必须**返回相同字节内容。

这条等价性是 spec 硬约束。任何一方多加 / 少加 / 转换格式 = bug。

---

## 6. 接线 / mainline-wiring(M1 / M2 / M3 锁)

继承 `2026-05-26-mainline-wiring-anchor.md` 的 M1 / M2 / M3 三层证据。本 spec MVP 实施完成的判定:

| 层 | 具体证据 |
|---|---|
| **M1** | master 上有 commit,包含 `cozmio_world_projector` 模块(或类似命名,plan 阶段决定) |
| **M2** | `cozmio/src-tauri/src/main.rs` setup 中真 spawn projector(默认 ON,不依赖 feature flag) |
| **M3** | `cargo run` 后 30 秒内 `cat ~/.cozmio/world/current.md` 返回非空 markdown,frontmatter 完整,event_count > 0,正文有 `## HH:MM:SS WindowChange` 段。**且** recall_agent 在 chat 里被问"我刚才在做什么"时,工具调用序列至少出现一次 `glob` 或 `read("~/.cozmio/world/current.md")` |

任何一层没过 = 本 spec 没实施完。

---

## 7. 现有产物的退役 / 整理

按批判报告 §4-§5 指出的"地层剖面"问题,本 spec Active 后立即启动**清场**:

### 7.1 立即归档(本 spec 实施第一个 commit)

- `docs/superpowers/specs/2026-05-25-bronze-silver-gold-anchor.md` → 加 `Status: Superseded by 2026-05-27-event-projection-and-curated-notes-spec.md` 头,移到 `docs/archive/`
- `docs/superpowers/specs/2026-05-27-silver-as-markdown-discussion.md` → 加 `Status: Adopted by 2026-05-27-event-projection-and-curated-notes-spec.md` 头,留在原位

### 7.2 召回 / 重写

- `docs/superpowers/plans/2026-05-27-curator-evolution-and-bootstrap-plan.md` 的 RP-3 召回。RP-1 / RP-2 保留(Curator bootstrap 逻辑独立)。

### 7.3 红层退役(独立任务,不在本 spec 范围,但本 spec 阻塞之前不要做)

红层 (`shadow-mode` / `decisions` / `recovery` / `event-log`) 的退役不在本 spec 范围。本 spec 只锁 `world/` 和 `memory/` 子树。红层退役另起 spec。

### 7.4 测试脏数据清理

`shadow-proposals.jsonl` 中的测试数据(批判报告 §5.2)在本 spec 实施时**不**清理,留作"地层证据"。任何"清掉"动作要单独走 spec,本 spec 不混入。

---

## 8. Success Picture(用户视角的可观察行为)

### 8.1 主路径(MVP 跑通的样子)

1. 开发者执行 `cargo run` 启动 cozmio
2. 等待 30 秒(让 fact_stream 采几次 snapshot,screen_memory 出几个 frame)
3. 开发者另开终端执行 `cozmio world current`(或 `cat ~/.cozmio/world/current.md`)
4. 终端输出一份 markdown:
   - frontmatter 完整(generated_at / event_log_hash / event_count / window_kind / trust_level / provenance)
   - 正文是 `## HH:MM:SS <TriggerReason>` 段头串联,每段含 process / window_title / 可选 ocr_text
   - 至少 1 段反映**真实当前活动窗口**(可与桌面观察对比)
5. 在 chat panel 输入"我刚才在做什么"
6. recall_agent 工具调用序列**至少**包括以下之一:
   - `glob("world/days/*.md")` 看有哪些天
   - `read("~/.cozmio/world/current.md")` 读最近 30 分钟
   - `grep("<process_name>", {path: "~/.cozmio/world/"})` 搜内容
7. agent 给出答案,**带引用**(如 `[~/.cozmio/world/current.md:42-50]`)
8. 切换到另一个窗口,等 5 秒,再次 `cozmio world current`,frontmatter 的 generated_at 不同,正文有新段

### 8.2 边界场景

- **fact_stream 没数据时**:current.md 仍存在,frontmatter `event_count: 0`,正文只有 frontmatter,不是空文件不是报错文件
- **Event Log 损坏时**:projector 在 stderr 写错误,current.md 保留上次成功内容(stale),frontmatter `generated_at` 不更新
- **磁盘满时**:projector 在日志写错误,不崩溃,不污染已有 markdown
- **当天 days/<today>.md 还没创建**:`cozmio world today` 返回 exit 1 + 友好提示"file not yet created, projector starts ~30s after launch"
- **模型问"昨天我看了什么"但 days/<yesterday>.md 不存在(backfill 还没完)**:agent 用 `glob("world/days/*.md")` 看见空缺,自己说"昨天的视图正在生成中"

### 8.3 失败场景

- **projector 崩溃**:cozmio 主进程仍在,聊天面板可用,但 cat current.md 返回 stale 内容,日志可见崩溃栈
- **重建失败**:删除 `~/.cozmio/world/` 整目录后,启动 cozmio,5 分钟内未重建 current.md = 失败,日志必须可见原因
- **路径越界**:模型调 `read("/etc/passwd")` 时,工具返回 `{error: "path out of allowed roots"}`,模型读到 error 后能自己改路径

### 8.4 不属于本次的(后续 spec / plan 处理)

- Backfill 历史 days/<date>.md(几个月前的日子)→ MVP 只做当天 + 滑动窗口,backfill 留 plan-2
- recall_agent system.md 重写(教模型用 read+grep+glob,移除"被召回"措辞)→ 独立 plan,基于本 spec
- Curator 飞轮的具体写规则 → 独立 plan,继承现有 curator-evolution
- 入口层"现场卡片"UI → 独立 spec
- 红层退役 → 独立 spec
- Salsa 引入 / fs watcher 替换 polling → 性能瓶颈出现后再讨论
- 跨设备同步 / 多用户 → 不在 cozmio 当前路线
- 视频 / mp4 派生进 markdown → 视频内容不进 markdown(成本不对),markdown 只引用 segment_id,需要看视频的人用 cozmio events tail 或直接打开 mp4

---

## 9. FORBIDDEN_FIELDS(继承 + 加严)

派生 markdown / Curated Notes / system prompt **任何字符串**禁止出现:

继承 AGENTS.md:
- `is_oscillating` / `just_arrived` / `last_switch_direction` / `stuck` / `task_stage`
- `user_intent` / `workspace_hint` / `urgency` / `importance`
- `is_focused` / `auto_remember_model_output`

本 spec 新增禁止(派生层不许产生):
- `current_activity` / `user_focus_score` / `task_summary` / `context_brief`
- `what_user_is_doing` / `summary`(代码合成的概括)
- "用户正在 X" / "用户切到 X 可能想 Y" 这类自然语言叙事
- `recent.md` / `now.md` / `today.md` / `important.md` 这类 v1 风格文件名(语义命名违反 §2.6)

CI 静态扫描扫所有 `.md` 文件 + 所有 Rust 字符串字面量,命中 = build fail。扫描器实现 = `aho-corasick` crate(几千禁词 × 整仓库一次扫描的标准做法)。扫描范围由后续 plan 锁。

---

## 10. 已知未决项(留作未来 spec)

| 项 | 留待 |
|---|---|
| current.md 滑动窗口长度(30/60/360 min) | MVP 跑通后看真数据 |
| read 默认 limit(2000 行 Claude Code 同款 vs 别的) | MVP 用 2000,不够再调 |
| Backfill 历史 days/(几个月前的) | plan-2 实现 |
| Watermark 文件 schema(`_watermark.json` 字段) | plan-2 |
| Event Log 是否最终去掉 SQLite,改纯 JSONL | 4 周后看派生层是否够用 |
| Salsa 引入 | 出现性能瓶颈后再讨论 |
| 派生层独立 crate vs 嵌入 fact_stream | plan 阶段决定 |
| 视频帧的派生策略(关键帧抽取 → md) | 远期 |
| memory/ 6 类目录是否合并 / 拆分 | Curator 跑通后看真使用模式 |
| 安全:provenance gate 实际拦截策略 | Sleeper Channels 论文跟踪进展后决定 |
| 加 segments/<id>.md(单段单独文件)| 跑通 MVP 看模型是否用 grep 自己定位段就够,不够再加 |
| FORBIDDEN_FIELDS 静态扫描的具体实施(aho-corasick crate)| 派生层稳定后单独 plan |

---

## 11. 维护规则

### 11.1 必须 amend 本 spec 的情况(罕见)

- 工具表数量改动(从 3 改成别的)— 必须有 2026 后新 evidence 证伪 Claude Code 路线
- 路径根改动(`~/.cozmio/world/` 改名)
- 2+1 结构改动(改成 3+0 或 1+2)
- frontmatter 必填字段增删
- 派生层加 v1 风格"语义命名 view"(如 important.md / recent.md / today.md)
- 工具表加 path 限制以外的领域参数(违反 Claude Code 路线)

### 11.2 不需要 amend 本 spec 的情况

- 加新派生 view 路径(只要在 `~/.cozmio/world/` 子树下 + 命名是机械时间分桶)
- 加新 memory category(只要在 `~/.cozmio/memory/` 子树下)
- 改派生函数实现(性能优化等)
- 改 CLI 子命令文本输出格式(只要等价性 §5.3 保持)
- 加 FORBIDDEN_FIELDS 条目
- 调整 read/grep/glob 默认参数值(2000 行→1000 行等)

### 11.3 本 spec 与 world-anchor 的关系

world-anchor 是 why 层(为什么要有世界)。本 spec 是 how 层(世界长什么形状,怎么派生,工具表是什么)。

冲突时:**world-anchor 胜**。本 spec 任何条款若被发现违反 world-anchor §6(元设计禁律),立即修订本 spec。

---

## 12. 状态机

| 状态 | 触发 |
|---|---|
| Draft v2(当前) | 主 agent 修订,等用户首读 |
| Active | 用户接受全文,AGENTS.md 引用更新,bronze-silver-gold-anchor 归档,recall-agent-loop-tool-fault-anchor amend |
| Amended | 按 §11.1 修订,旧版本归档 |
| Superseded | 由更高级别 spec 替代(极不可能) |

---

## 13. 一句话标准

> **世界 = Event Log + Materialized Views(代码做,只按时间分桶,不切语义片)+ Curated Notes(模型做)。
> 消费 = markdown 文件,3 个工具(read + grep + glob),Claude Code 路线放权。
> 路径 = current.md + days/YYYY-MM-DD.md,不许加 now/recent/today/important 这种语义命名。
> 模型自己用 read/grep/glob 决定怎么探索,代码不替它选。
> 加新能力 = 加 markdown 路径(机械时间桶),不是加工具不是加切片。**
