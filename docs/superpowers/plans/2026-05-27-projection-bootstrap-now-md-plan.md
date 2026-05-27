# Projection Bootstrap — current.md + days/today.md MVP 实施计划

Date: 2026-05-27(v2 修订:从 v1 "now.md 单文件 + 代码切片" 改为 "current.md + days/today.md + 模型自由探索")
Type: Tier 2 计划(Cozmio 主线 + 异步时序 + 接线 + 桌面可见行为)
Status: Drafted v2, awaiting user accept

## v2 修订说明

v1 原计划名是 `projection-bootstrap-now-md-plan`,RP 锁定的是 `now.md` 单文件 + 4 个固定 view + INDEX.md。

v2 按 spec v2(放权路线)整体重写:
- 派生层从"now/today/recent/windows/segments/INDEX 6 个固定 view" → "current.md + days/<date>.md 两类机械时间桶"
- 工具表从"= 2(read + grep)" → "= 3(read + grep + glob),Claude Code 路线放权"
- 不再代码切片,模型用 read+grep+glob 自由探索

文件名保留 `projection-bootstrap-now-md-plan.md`(用户要求"改之前的文件就可以")。术语在内容里改,文件名不动作为历史标记。

## Anchors / Inputs

- Spec(必读 v2): `docs/superpowers/specs/2026-05-27-event-projection-and-curated-notes-spec.md`
- 上游 anchor: `docs/superpowers/specs/2026-05-27-world-anchor.md`
- 接线 anchor: `docs/superpowers/specs/2026-05-26-mainline-wiring-anchor.md`(M1/M2/M3)
- 工程参考(放权路线源码): Claude Code `src/tools/{FileReadTool,GrepTool,GlobTool}/prompt.ts`

## Spec 输入摘要(对照 spec v2 §8 Success Picture)

主路径:
1. `cargo run` 启动 → 等 30 秒
2. `cozmio world current`(或 cat `~/.cozmio/world/current.md`)→ 看到 frontmatter 完整 + 真实当前活动窗口 + 原始 OCR
3. 在 chat panel 问"我刚才在做什么"
4. recall_agent 工具调用序列至少出现一次 `glob` 或 `read("~/.cozmio/world/current.md")` 或 `grep`(放权证据)
5. agent 答案带引用(如 `[~/.cozmio/world/current.md:42-50]`)

边界场景:fact_stream 无数据时 current.md 仍存在,frontmatter `event_count: 0`,正文只有 frontmatter。
失败场景:projector 崩溃时主进程仍可用,current.md 保留 stale 内容。
路径越界:`read("/etc/passwd")` 返回 error,模型可读到 error 改路径。

不属于本计划:
- 历史 days/<date>.md 的 backfill(几个月前的)→ plan-2
- watermark schema → plan-2
- recall_agent system.md 重写(教模型用新 3 工具)→ 独立 plan
- 删除 grep_screen / read_screen / grep_memory / read_memory → 独立 plan(新 3 工具落地后)
- Curator 飞轮变化 → 不动
- 红层退役 → 独立 spec
- FORBIDDEN_FIELDS 静态扫描(aho-corasick)→ 独立 plan(view 多了再做)

## Flywheel Bootstrap(状态文件检查)

- `claude-progress.txt`: 存在(continued from CURATOR-EVOLUTION-AND-BOOTSTRAP-2026-05-27)
- `feature_list.json`: 存在,current_task_id 当前为 CURATOR-EVOLUTION-AND-BOOTSTRAP-2026-05-27,本计划落地后切换为 PROJECTION-BOOTSTRAP-CURRENT-AND-DAY-2026-05-27
- `verification/last_result.json`: 存在(curator-evolution-and-bootstrap 的结果)
- HEAD: `6c38ca43` `fix(settings): repair duplicated try-block syntax error breaking webview`

## Current Truth(从仓库读出来的真实状态)

### 已存在的事实底(本计划基于这些)

- **`cozmio/src-tauri/src/fact_stream/reader.rs:4` `pub struct FactStreamReader`**
  - `pub fn latest(&self) -> std::io::Result<Option<WindowSnapshot>>`(reader.rs:17)
  - `pub fn range(&self, from_ts: i64, to_ts: i64) -> std::io::Result<Vec<WindowSnapshot>>`(reader.rs:13)
  - 派生层用 `range()` 取时间窗内所有 snapshot

- **`cozmio/src-tauri/src/fact_stream/schema.rs:3` `pub struct WindowSnapshot`**
  - 字段:`id: String`(ULID), `timestamp: i64`(unix s), `timestamp_ms: i64`, `trigger_reason: TriggerReason`, `window_title: String`, `process_name: String`, `pid: u32`, `cwd: Option<String>`, `screen_rect: ScreenRect`, `visual_ref: Option<VisualRef>`
  - 派生 markdown 的每段就是一条 WindowSnapshot 的展开

- **`cozmio/src-tauri/src/screen_memory/storage/reader.rs:10` `pub struct ScreenMemoryReader`**
  - `pub fn read_frame_full(&self, frame_id: &str) -> rusqlite::Result<Option<FrameFullRow>>`(reader.rs:544)
  - **缺**:按时间范围拉所有 frame 的 API。本计划要新加一个 `read_frames_in_range(from_ts_ms, to_ts_ms)`。

- **`cozmio/src-tauri/src/screen_memory/paths.rs:5` `pub struct ScreenMemoryPaths`**
  - `db_path` 和 `videos_dir`,从 `data_dir` 派生

- **`cozmio/src-tauri/src/main.rs:653-657` 现有 fact_stream spawn 块**:
  ```rust
  let fact_stream_data_dir = data_dir.clone();
  let _fact_stream_handle =
      crate::fact_stream::runner::spawn_sampler_loop(&fact_stream_data_dir);
  log::info!("[MAIN] fact_stream standalone runner spawned");
  ```
  派生 task 接在它之后 spawn

- **`cozmio/src-tauri/src/recall_agent/tool_client.rs`** 当前 ALLOWED_TOOLS = [grep_screen, read_screen, grep_memory, read_memory]
  - **不在本计划范围内修改**——本计划只加新 3 工具,不删旧 4 工具(下一份 plan 删)

### 已存在但本计划**不动**的事实底

- `recall_agent/tool_client.rs` 4 个旧工具 — 本计划不删,等新工具 + 派生层稳定后再删
- `memory_curator/*` 整套 — 本计划不动
- `bronze-silver-gold-anchor.md` — 本计划不归档(归档是 spec 接受时的事)
- `agent_query_api/*` — 本计划不动,跨进程 HTTP API 跟派生层正交
- recall_agent system.md — 本计划不重写

### 不允许假设

- 不假设 fact_stream 一启动就有数据(冷启动头几秒可能 latest() 返回 None)
- 不假设 screen_memory 一定有 frame(OCR 启动 grace 60 秒)
- 不假设 LOCALAPPDATA 下 cozmio/world/ 目录存在
- 不假设 cargo build 完全干净(实测 cargo check --lib 0 errors,但有 warnings)
- 不假设当天 days/<today>.md 在 cozmio 启动后立即存在(派生器需要 ~30 秒采到第一批数据)

---

## Acceptance Evidence(Success Picture → 验收证据翻译)

### 主路径 → 验收证据

**画面**:`cargo run` 启动 → 30 秒后 `cozmio world current` 看到真实窗口 + 原始 OCR + frontmatter 完整;模型问问题时自己用 read/grep/glob 拿数据。

**证据**(分两段:派生层 + 模型放权)

#### 派生层证据(本 MVP 必过)

- 命令(M3 步骤):`cargo run -p cozmio --bin cozmio` 启动后等 30 秒
- 文件证据:`%LOCALAPPDATA%\cozmio\world\current.md` 存在,mtime ≥ 启动时间
- 文件证据:`%LOCALAPPDATA%\cozmio\world\days\<YYYY-MM-DD>.md` 存在(<today>),mtime ≥ 启动时间
- 内容证据 current.md:
  - YAML frontmatter,首行 `---`,字段 `generated_at` / `generated_by` / `projection_fn: project_current_md` / `window_kind: sliding_30min` / `event_log_hash` / `event_count` / `trust_level` / `provenance` 全齐
  - 正文至少 1 段 `## HH:MM:SS WindowChange [pid=N, process=...]`(可与桌面活动窗口对比)
  - event_count 与正文段数一致
- 内容证据 days/<today>.md:
  - frontmatter `projection_fn: project_day_md` / `window_kind: day:YYYY-MM-DD`
  - 正文是当天**全部** event 时间序(不是 current 的子集复制,是从 0 点起累计)
- 静态扫描:`pwsh verification/scan_world_projector_current_and_day.ps1` exit 0
- M1:`git log master --since="<plan-start>" -- cozmio/src-tauri/src/world_projector/` 非空
- M2:`grep -n "spawn_world_projector" cozmio/src-tauri/src/main.rs` 命中,且**不在** `#[cfg(feature = ...)]` 块里
- M3:`cozmio.log` 出现:
  - `[world_projector] started, world_root=...`
  - `[world_projector] wrote current.md, event_count=N`
  - `[world_projector] wrote days/<date>.md, event_count=N`

#### 模型放权证据(MVP 验证 read/grep/glob 工具真能给模型用)

- 命令:在 chat panel 输入"我最近 30 分钟在做什么"
- trace 证据:`~/.cozmio/recall_traces/<latest>.json` 中至少出现一次 tool_call,工具名 ∈ {`read`, `grep`, `glob`}
- **MVP 阶段允许工具名仍是 grep_screen 等旧名**——本 plan 只加新 3 工具的实现 + 暴露给 system prompt,**不强制模型必须只用新工具**(那是下一份 plan 的事)
- 等价性证据:`cozmio world current` 输出 与 `read("~/.cozmio/world/current.md")` 工具返回字节相等

### 切窗口路径 → 验收证据

**画面**:cargo run 后切到另一个窗口,5 秒内再次 `cozmio world current` 输出更新,新段反映新窗口。

**证据**:
- 文件证据:连续两次 cat 中间 sleep 6 秒,两次 frontmatter `generated_at` 不同
- 文件证据:第二次正文最后一段 `process_name` 与第一次最后一段不同(若用户真切了窗口)
- 日志证据:`cozmio.log` 在两次 cat 之间至少出现一次 `[world_projector] wrote current.md`

### 边界:fact_stream 没数据 → 验收证据

**画面**:cozmio 刚启动 1-2 秒,fact_stream 还没采到第一个 snapshot。

**证据**:
- 单测:`cargo test -p cozmio --lib world_projector::tests::project_current_md_with_no_events` exit 0
- 内容证据:测试断言输出含 frontmatter `event_count: 0`,正文除 frontmatter 外为空(或仅含 `<!-- no events in window -->` 注释字面量)
- 不允许:派生层 panic / 写空文件 / 写 0 字节 / 不写文件

### 边界:days/<today>.md 还没创建 → 验收证据

**画面**:cozmio 启动后立即跑 `cozmio world today`(派生器 1Hz tick 还没跑过)。

**证据**:
- CLI 退出码:1
- stderr:友好提示 `file not yet created, projector starts ~30s after launch`
- 不允许:CLI panic / 返回空字符串 / 创建空文件

### 失败:projector 任务崩溃 → 验收证据

**画面**:projector 任务里某次 panic(如读 db 失败连续 N 次),主进程仍跑。

**证据**:
- 日志证据:`cozmio.log` 出现 `[world_projector] task panicked: ...`(panic hook 已存在 main.rs:124)
- 行为证据:主进程 `tauri::Builder` 仍在 run,聊天命令仍可调
- 单测:`cargo test -p cozmio --lib world_projector::tests::projector_does_not_panic_on_corrupt_db` 验证函数返回 Err 而非 unwrap

### 失败:路径越界 → 验收证据

**画面**:模型调 `read("/etc/passwd")` 或 `read("../../../etc/passwd")`,工具拒绝。

**证据**:
- 单测:`cargo test -p cozmio --lib tools::tests::read_rejects_path_outside_world_or_memory` PASS
- 内容证据:工具返回结构化错误 `{error_kind: "path_out_of_allowed_roots", message: "..."}`
- 不允许:工具 panic / 工具读到任意系统文件

### 不属于本计划 → 不在验收范围

- recall_agent system.md 真正改用新 3 工具描述:不在本 plan
- 删除旧 4 工具:不在本 plan
- backfill 历史 days/<date>.md:不在本 plan
- watermark 文件:不在本 plan
- aho-corasick FORBIDDEN_FIELDS 扫描:不在本 plan
- CLI 全集 (`cozmio world today` / `cozmio world day <date>` / `cozmio world glob` / `cozmio memory grep`):本 plan 只做 `cozmio world current`,其余下一份 plan

---

## RP 列表

### RP-1:新增 `world_projector` 模块 + 两个纯函数

**Current Truth**

- 文件:`cozmio/src-tauri/src/` 下**不存在** `world_projector/` 目录
- 文件:`cozmio/src-tauri/src/main.rs:51-58` 的 `mod` 列表里没有 `world_projector`
- 文件:`cozmio/src-tauri/src/screen_memory/storage/reader.rs` 没有 `read_frames_in_range` 方法
- 依赖:`Cargo.toml` 已有 `serde`、`serde_yaml`、`chrono`、`rusqlite`
  - **校验**:`grep "sha2\|serde_yaml" cozmio/src-tauri/Cargo.toml`
  - 若 `sha2` 缺失,本 RP 第一步加(`sha2 = "0.10"`)
- 依赖:`fact_stream::reader::FactStreamReader::range(from, to)` 可用

**Implementation Shape**

新增 4 个文件 + 1 个 reader 方法:

```
cozmio/src-tauri/src/world_projector/
├── mod.rs           # 模块声明
├── paths.rs         # WorldProjectorPaths { root, current_md_path, days_dir }
├── project.rs       # 纯函数 project_current_md / project_day_md
└── runner.rs        # spawn_world_projector_loop

cozmio/src-tauri/src/screen_memory/storage/reader.rs
└── 新增 pub fn read_frames_in_range(from_ts_ms: i64, to_ts_ms: i64)
       -> rusqlite::Result<Vec<FrameFullRow>>
```

`project.rs` 两个纯函数(签名锁定,任何重构不许改):

```rust
// 实现要点(共同):
// - 输入是已读出的 events,**不**接 reader/db,保持纯函数性
// - 输出是 markdown 字符串,**不**写文件
// - frontmatter 字段顺序固定
// - generated_at 用 RFC3339 UTC(chrono::Utc::now() 在 runner 调用时传入,不在纯函数内)
// - event_log_hash:对 (events.first().id, events.last().id) 做 sha256 取前 16 hex
//   (空 events → "empty")
// - 正文段格式:
//     ## HH:MM:SS <TriggerReason> [pid=N, process=...]
//     window_title: <text>
//     <可选 ocr_text 块,用 fenced ``` 包,防 yaml 边界冲突>
//
// 禁止(spec §2.5 + §9):
// - FORBIDDEN_FIELDS 任意一条
// - 任何"用户正在 X" / "可能在 Y" 自然语言叙事
// - 任何 LLM 调用
// - 任何过滤(包括 Heartbeat;Heartbeat 也进 markdown,模型自己决定要不要看)

pub fn project_current_md(
    events: &[ProjectEvent],          // 已按 ts_ms 升序的过去 N 分钟 events
    window_duration: std::time::Duration,
    now_utc: chrono::DateTime<chrono::Utc>,
    fact_stream_jsonl_path: &Path,
    screen_memory_db_path: &Path,
) -> String;

pub fn project_day_md(
    events: &[ProjectEvent],          // 已按 ts_ms 升序的某天所有 events
    date: chrono::NaiveDate,
    now_utc: chrono::DateTime<chrono::Utc>,
    fact_stream_jsonl_path: &Path,
    screen_memory_db_path: &Path,
) -> String;

// ProjectEvent 是 fact_stream::WindowSnapshot 和 screen_memory::FrameFullRow
// 的统一表示,在 project.rs 内定义,不暴露给外部:
pub(super) enum ProjectEvent {
    Window(WindowSnapshot),
    Frame(FrameFullRow),    // OCR 帧
}
```

`runner.rs` 任务循环骨架:

```rust
// 实现要点:
// - 1Hz tick,MissedTickBehavior::Delay
// - 每 tick:
//   1. 读 fact_stream.range(now - 30min, now) 拿过去 30 分钟 snapshots
//   2. 读 screen_memory.read_frames_in_range(now_ms - 30min*1000, now_ms) 拿过去 30 分钟 frames
//   3. 合并两类 event,按 ts 排序 → ProjectEvent vec
//   4. 调 project_current_md → markdown
//   5. 原子写 current.md(temp + rename)
//   6. 同样的合并,但 from = today 0点 → 调 project_day_md → 写 days/<today>.md
// - 错误处理:read 失败 → log::warn + 跳过本 tick(不污染上次内容)
//             write 失败 → log::warn + 下次再试
// - 不 panic;outer 任务 panic 由 main.rs panic hook 接住
//
// 启动 log:[world_projector] started, world_root={...}
// 写成功 log(每 60 秒打 1 次,不每秒刷屏):
//   [world_projector] wrote current.md, event_count=N
//   [world_projector] wrote days/<date>.md, event_count=N

pub fn spawn_world_projector_loop(data_dir: &Path) -> tauri::async_runtime::JoinHandle<()>;
```

`paths.rs`:

```rust
pub struct WorldProjectorPaths {
    pub world_root: PathBuf,                  // <data_dir>/world
    pub current_md_path: PathBuf,             // <data_dir>/world/current.md
    pub days_dir: PathBuf,                    // <data_dir>/world/days
}

impl WorldProjectorPaths {
    pub fn from_data_dir(data_dir: &Path) -> Self;
    pub fn ensure_dirs(&self) -> std::io::Result<()>;  // create_dir_all root + days
    pub fn day_md_path(&self, date: chrono::NaiveDate) -> PathBuf;  // days/YYYY-MM-DD.md
}
```

`mod.rs`:

```rust
pub mod paths;
pub mod project;
pub mod runner;

pub use paths::WorldProjectorPaths;
pub use runner::spawn_world_projector_loop;
```

**screen_memory reader 新方法**:

```rust
// cozmio/src-tauri/src/screen_memory/storage/reader.rs
//
// 已有:read_frame_full(frame_id) - 单帧
// 新加:按时间范围批量拉
pub fn read_frames_in_range(
    &self,
    from_ts_ms: i64,
    to_ts_ms: i64,
) -> rusqlite::Result<Vec<FrameFullRow>> {
    // 实现:SELECT * FROM frames WHERE ts_ms >= ? AND ts_ms < ? ORDER BY ts_ms
    // 复用现有 ocr_full_text 拼接逻辑(read_frame_full 内的 (y, x) 排序)
    // 不做任何过滤,即使 ocr_status != 'done' 也返回(空 ocr_full_text)
    // 因为派生层不许判断"哪些有效"
}
```

**测试**(同文件 #[cfg(test)] 模块):

```rust
// project.rs::tests
// 1. project_current_md_with_no_events:
//      events=[] -> 输出含 "event_count: 0"
// 2. project_current_md_with_events_no_ocr:
//      events=[Window(snap)] -> 输出含真 window_title
// 3. project_current_md_with_window_and_ocr:
//      events=[Window(snap), Frame(frame)] -> 两段都在 + ocr_full_text 原文
// 4. project_current_md_is_pure:
//      同输入两次调用输出完全相同
// 5. project_current_md_no_forbidden_fields:
//      grep 输出字符串,不含 FORBIDDEN_FIELDS 任意一条 + 不含 v1 风格命名
// 6. project_day_md_basic:
//      模拟当天 100 条 event,输出按时间序,frontmatter window_kind=day:YYYY-MM-DD
// 7. project_current_md_handles_yaml_unsafe_ocr:
//      OCR 文本含 "---",输出仍合法 yaml(因为 OCR 在 fenced ``` 块内)
// 8. projector_does_not_panic_on_corrupt_db:
//      runner 测试模拟 db 损坏,函数返回 Err 而不 panic
```

**Key Path Tracing**

```
fact_stream::WindowSnapshot (Sampler 写到 jsonl)
  └─> fact_stream::reader::FactStreamReader::range(from_ts, to_ts)
       └─> Vec<WindowSnapshot>
                                                ─────┐
screen_memory::FrameFullRow (OCR 写到 SQLite)        │
  └─> screen_memory::storage::reader::                │  合并 →
        ScreenMemoryReader::read_frames_in_range      │  ProjectEvent vec
       └─> Vec<FrameFullRow>                    ─────┘  (按 ts 升序)
                                                      │
                                              project_current_md
                                              project_day_md
                                                      │
                                              markdown String
                                                      │
                                              tmp file write
                                                      │
                                              fs::rename
                                                      │
                              ~/.cozmio/world/current.md
                              ~/.cozmio/world/days/<today>.md
```

**Risk → Detection**

| 风险 | 怎么发现 |
|---|---|
| project 函数调 chrono::Utc::now() 内部 → 不再纯函数 | test `project_current_md_is_pure` FAIL |
| frontmatter 字段顺序不稳定(HashMap 序列化) | snapshot 测试断言含 `generated_at:.*generated_by:.*projection_fn:` 正则顺序 |
| FORBIDDEN_FIELDS 偷偷出现在 markdown | test `project_current_md_no_forbidden_fields` FAIL |
| OCR 原文含 `---` 破坏 frontmatter | test `project_current_md_handles_yaml_unsafe_ocr` 验证 OCR 在 fenced 块 |
| v1 风格命名(now/today/recent/important)出现 | 同上测试 grep 这些字面量 |
| 跨天写 days/<today>.md 时遗漏边界 | test `project_day_md_handles_midnight_boundary`(可选,本 RP 不强制,跨天问题留 plan-2) |
| screen_memory `read_frames_in_range` 慢 → 1Hz tick 跟不上 | runner 用 spawn_blocking 隔离 db 读,不阻塞 tokio scheduler |
| 派生 markdown 自然语言叙事("用户正在 X") | 字面量 grep + 单测 |
| 模块没接进 main.rs | M2 grep `spawn_world_projector_loop` |
| 测试通过但运行时崩溃 | M3 实跑 + 日志检查 |

**口子词扫描**

源码注释 / log 字面量 grep:`通常\|大概\|看起来\|视情况\|应该\|如有必要\|approximately\|roughly\|maybe\|probably\|if needed`,命中 = 0。

**Acceptance Evidence(本 RP 局部)**

- [ ] `cargo check -p cozmio --lib` exit 0(允许 warning,不允许 error)
- [ ] `cargo test -p cozmio --lib world_projector::` 全 PASS,至少 7 个测试
- [ ] `cargo test -p cozmio --lib screen_memory::storage::reader::tests::read_frames_in_range` PASS
- [ ] `git diff --stat` 显示 4 个新文件 + Cargo.toml + main.rs + reader.rs 修改
- [ ] `grep -n "world_projector" cozmio/src-tauri/src/main.rs` 命中 ≥ 2(mod 声明 + spawn 调用)

---

### RP-2:read / grep / glob 三个新工具(Claude Code 路线放权)

**Current Truth**

- 文件:`cozmio/src-tauri/src/recall_agent/tool_client.rs` 当前 ALLOWED_TOOLS = [grep_screen, read_screen, grep_memory, read_memory]
- 文件:`cozmio/src-tauri/src/agent_query_api/server.rs`(估)实现旧 4 工具的 HTTP handler
- 模型 prompt 当前在 `cozmio/src-tauri/src/recall_agent/system.md`
- 工具注册位置:`cozmio/src-tauri/src/recall_agent/provider.rs::recall_tool_specs()`(返回工具描述给模型)
- **本 RP 不删旧工具,只加新工具**——下一份 plan 删

**Implementation Shape**

新增模块:`cozmio/src-tauri/src/agent_query_api/world_tools.rs`(或类似命名,plan 阶段细化)

3 个工具的具体实现:

```rust
// read 工具
//
// 实现要点(参照 Claude Code FileReadTool/prompt.ts):
// - path 必须以 "~/.cozmio/world/" 或 "~/.cozmio/memory/" 开头
//   (跨平台:展开 ~ 为 dirs::data_local_dir().join("cozmio"))
// - 拒绝 path 含 ".."(canonicalize 后再次检查 starts_with allowed roots)
// - offset 默认 1(1-indexed),limit 默认 2000
// - 输出格式:cat -n 风格,每行 `<line_no:6>\t<content>`
// - 大文件:若 limit > MAX_LIMIT(2000),clamp 到 2000 + 在响应里加 hint
//   "file has N lines, returned [offset..offset+limit). Use offset to read more."
// - 错误结构:{ error_kind: "path_out_of_allowed_roots" | "file_not_found" | "permission_denied",
//             message: String }

pub async fn tool_read(
    path: String,
    offset: Option<usize>,
    limit: Option<usize>,
) -> Result<String, ToolError>;

// grep 工具(用 ripgrep crate 或 spawn rg binary)
//
// 实现要点(参照 Claude Code GrepTool):
// - pattern: ripgrep 正则
// - path 默认 ~/.cozmio/world/(整个 world 子树)
// - glob: 文件 glob filter
// - output_mode: "content" | "files_with_matches" | "count",默认 "files_with_matches"
// - max_results: 默认 100
// - 跨树拒绝:展开后路径必须落在白名单
//
// 工程选型:
// - 优先用 grep crate(纯 Rust ripgrep,Cargo.toml 已有则复用)
// - 否则 tokio::process::Command spawn rg binary(Windows 需打包)
// - 本 RP 推荐路线:用 `grep` crate 或 `regex` + walkdir 自己做(Cargo.toml 不引入 rg binary)

pub async fn tool_grep(
    pattern: String,
    options: GrepOptions,
) -> Result<String, ToolError>;

// glob 工具
//
// 实现要点(参照 Claude Code GlobTool):
// - pattern: glob,如 "world/days/*.md"
// - 必须落在白名单子树
// - 返回:文件路径 + mtime(ISO8601),按 mtime 倒序(最新在前)
// - 输出格式(纯文本,一行一文件):
//     <ts>\t<absolute_path>

pub async fn tool_glob(pattern: String) -> Result<String, ToolError>;
```

**工具注册**(让模型能看到这 3 个工具):

修改 `cozmio/src-tauri/src/recall_agent/provider.rs::recall_tool_specs()`:

```rust
// 在现有 4 工具描述之外,**新增** 3 个工具描述
// 旧 4 工具保留(本 RP 不删,下一份 plan 删)
// 模型同时看到 7 个工具——这是过渡态,允许
//
// 新工具描述参照 Claude Code prompt.ts 措辞:
//   read: "Reads a file from cozmio's data dir. You can access any file
//          under ~/.cozmio/{world,memory}/. Recommended to read whole file
//          by not providing offset/limit."
//   grep: "ripgrep-powered search across cozmio data. Output modes: content
//          / files_with_matches / count. Use glob to filter files."
//   glob: "Glob pattern matching across cozmio data. Returns paths sorted
//          by mtime."
```

**HTTP handler 注册**(让外部 agent 通过 agent_query_api 也能调):

修改 `cozmio/src-tauri/src/agent_query_api/server.rs`,添加 3 个路由:

```rust
// POST /tools/read
// POST /tools/grep
// POST /tools/glob
```

旧 4 路由保留(过渡态)。

**测试**:

```rust
// world_tools.rs::tests
// read:
//   - read_returns_content_with_line_numbers
//   - read_respects_offset_and_limit
//   - read_clamps_limit_to_max_2000
//   - read_rejects_path_outside_allowed_roots(关键!越界拒绝)
//   - read_rejects_dotdot_traversal
//   - read_returns_error_for_missing_file
//
// grep:
//   - grep_finds_pattern_with_default_output_mode
//   - grep_respects_glob_filter
//   - grep_supports_count_mode
//   - grep_rejects_path_outside_allowed_roots
//   - grep_max_results_works
//
// glob:
//   - glob_returns_files_sorted_by_mtime_desc
//   - glob_rejects_pattern_outside_allowed_roots
//   - glob_returns_empty_for_no_match
```

**Key Path Tracing**

```
模型(recall_agent ReAct 循环)
  └─> Tool call:read(path, offset, limit) | grep(pattern, opts) | glob(pattern)
       └─> tool_client.rs 路由到 HTTP /tools/{read,grep,glob}
            └─> world_tools.rs::tool_read / tool_grep / tool_glob
                 └─> 路径验证(展开 + canonicalize + starts_with 白名单)
                      └─> std::fs::read / regex::Regex / walkdir
                           └─> Result<String, ToolError>
                                └─> 序列化为 JSON 响应
                                     └─> 模型读到工具结果继续 ReAct
```

**Risk → Detection**

| 风险 | 怎么发现 |
|---|---|
| 路径越界(symlink / .. / 绝对路径) | 单测 `read_rejects_path_outside_allowed_roots` + `read_rejects_dotdot_traversal` |
| canonicalize 在 Windows 上行为异常(UNC 路径 \\?\) | 加测试覆盖 Windows 风格路径 |
| 大文件 read 内存爆 | limit clamp 到 2000;超大文件用 BufReader skip(offset)take(limit) |
| grep 跨整 world 树太慢 | max_results 限制 + glob 过滤;若仍慢留下次优化 |
| 模型 同时看到 7 工具混乱(7 个旧 + 3 个新) | 本 RP 验收只要求"模型至少调一次新工具",不要求只用新工具;过渡态允许 |
| ripgrep crate / regex crate 缺失 | RP-1 第一步检查 Cargo.toml,缺则加 |

**口子词扫描**:同 RP-1 标准。

**Acceptance Evidence(本 RP 局部)**

- [ ] `cargo check -p cozmio --lib` exit 0
- [ ] `cargo test -p cozmio --lib agent_query_api::world_tools::` 全 PASS,至少 14 个测试
- [ ] `grep -n "tool_read\|tool_grep\|tool_glob" cozmio/src-tauri/src/recall_agent/provider.rs` 命中(确认工具暴露给模型)
- [ ] `grep -n "POST.*/tools/read\|POST.*/tools/grep\|POST.*/tools/glob" cozmio/src-tauri/src/agent_query_api/server.rs` 3 次命中

---

### RP-3:main.rs setup spawn projector + M3 验证 + flywheel 同步

**Current Truth**

- 文件:`cozmio/src-tauri/src/main.rs:51-58` `mod` 列表(添加 `mod world_projector;`)
- 文件:`cozmio/src-tauri/src/main.rs:653-657` 现有 fact_stream spawn 块
- 文件:`verification/last_result.json` 当前记录 CURATOR-EVOLUTION-AND-BOOTSTRAP-2026-05-27 的结果
- 文件:`feature_list.json` 的 `current_task_id` 是 CURATOR-EVOLUTION-AND-BOOTSTRAP-2026-05-27
- 文件:`claude-progress.txt` 记录上一会话状态
- 不存在:`verification/scan_world_projector_current_and_day.ps1`
- 不存在:`verification/m3_world_projector.ps1`

**Implementation Shape**

#### 3a. main.rs setup spawn

在 fact_stream spawn 块**之后**(line ~658 附近)添加:

```rust
// Spawn world_projector standalone loop (Materialized Views layer).
// Reads fact_stream + screen_memory and projects:
//   ~/.cozmio/world/current.md (sliding 30min window)
//   ~/.cozmio/world/days/<today>.md (natural day bucket)
// at 1 Hz. Runs unconditionally (no feature flag) per spec §6 M2.
//
// Anchors:
// - 2026-05-27-event-projection-and-curated-notes-spec.md §2 (Materialized Views)
// - 2026-05-26-mainline-wiring-anchor.md §3 (M1/M2/M3)
let projector_data_dir = data_dir.clone();
let _world_projector_handle =
    crate::world_projector::spawn_world_projector_loop(&projector_data_dir);
log::info!("[MAIN] world_projector standalone runner spawned");
```

`mod` 列表添加(按合适位置):

```rust
mod world_projector;
```

**反模式防御**(对照 mainline-wiring-anchor §5 六条):

1. ❌ 关键路径放在默认 off 的 feature 块 → 本 RP 不加 `#[cfg(feature)]`,直接 spawn
2. ❌ schema 完整但找不到调用方 → 本 RP 直接调 `spawn_world_projector_loop`
3. ❌ 写入路径硬编码单一 provider → 派生层不调任何 provider,只读
4. ❌ plan 禁止的"语义阈值/类别"被实施者重新引入 → project 函数禁止
5. ❌ 工作树 dirty 含关键改动未 commit → 本 RP 完成后立即 commit
6. ❌ log 印 "X is running" 但 X 没 spawn → **先 spawn 才 log**

#### 3b. CLI `cozmio world current` 子命令

修改 `cozmio/cli/`(若有)或主 binary,添加 `world current` 子命令:

```rust
// cozmio world current → cat ~/.cozmio/world/current.md
// 退出码:0 = 成功,1 = 文件不存在,2 = 派生层未启动(目录都没创建)
//
// 不引入业务逻辑,只是路径包装
```

**只**做 `cozmio world current`,其他 (`world today` / `world day <date>` / `world glob` / `world grep` / `memory grep`) 不在本 plan,留下一份 plan。

#### 3c. 静态扫描脚本 `verification/scan_world_projector_current_and_day.ps1`

```powershell
# 1. 检查模块文件存在
Test-Path cozmio/src-tauri/src/world_projector/mod.rs       # 必须 True
Test-Path cozmio/src-tauri/src/world_projector/project.rs   # 必须 True
Test-Path cozmio/src-tauri/src/world_projector/runner.rs    # 必须 True
Test-Path cozmio/src-tauri/src/world_projector/paths.rs     # 必须 True

# 2. main.rs 必须 mod + spawn,且不在 feature 块
$main = Get-Content cozmio/src-tauri/src/main.rs -Raw
if ($main -notmatch '(?m)^mod world_projector;') { fail }
if ($main -notmatch 'spawn_world_projector_loop') { fail }
if ($main -match '#\[cfg\(feature.*world_projector') { fail }

# 3. project.rs 不许调 LLM 不许出现 FORBIDDEN_FIELDS 不许 v1 风格命名
$proj = Get-Content cozmio/src-tauri/src/world_projector/project.rs -Raw
$forbidden = @(
  'is_oscillating','just_arrived','last_switch_direction','stuck','task_stage',
  'user_intent','urgency','importance','is_focused','auto_remember_model_output',
  'current_activity','user_focus_score','task_summary','context_brief','what_user_is_doing',
  'now\.md','today\.md','recent\.md','important\.md','windows/','segments/'
)
foreach ($f in $forbidden) {
  if ($proj -match $f) { fail "FORBIDDEN '$f' in project.rs" }
}
if ($proj -match 'use\s+crate::(recall_agent|model_client|model_call_coordinator)') { fail }

# 4. 派生函数命名锁定
if ($proj -notmatch 'fn project_current_md') { fail }
if ($proj -notmatch 'fn project_day_md') { fail }

# 5. 工具新 3 件必须在 provider.rs 注册
$prov = Get-Content cozmio/src-tauri/src/recall_agent/provider.rs -Raw
if ($prov -notmatch 'tool_read|"read"') { fail "read tool not registered" }
if ($prov -notmatch 'tool_grep|"grep"') { fail "grep tool not registered" }
if ($prov -notmatch 'tool_glob|"glob"') { fail "glob tool not registered" }
```

#### 3d. M3 runtime 验证脚本 `verification/m3_world_projector.ps1`

```powershell
$current = Join-Path $env:LOCALAPPDATA "cozmio\world\current.md"
$today = (Get-Date).ToString("yyyy-MM-dd")
$day_md = Join-Path $env:LOCALAPPDATA "cozmio\world\days\$today.md"

if (-not (Test-Path $current)) { fail "current.md 不存在" }
if (-not (Test-Path $day_md))  { fail "days/$today.md 不存在" }

$content = Get-Content $current -Raw
# frontmatter
foreach ($f in @('generated_at:', 'projection_fn: project_current_md',
                 'window_kind: sliding_30min', 'event_log_hash:',
                 'event_count:', 'trust_level:', 'provenance:')) {
  if ($content -notmatch $f) { fail "current.md 缺 frontmatter 字段 $f" }
}
# 段头(允许零段:event_count: 0)
$ec = if ($content -match 'event_count:\s*(\d+)') { [int]$Matches[1] } else { -1 }
if ($ec -lt 0) { fail "event_count 字段格式错" }
if ($ec -gt 0) {
  if ($content -notmatch '(?m)^## \d{2}:\d{2}:\d{2}') { fail "event_count > 0 但无段头" }
}

# day_md 同样检查
$d_content = Get-Content $day_md -Raw
if ($d_content -notmatch 'projection_fn: project_day_md') { fail "day md 字段错" }
if ($d_content -notmatch "window_kind: day:$today") { fail "day md window_kind 错" }

# mtime 在过去 5 分钟
$age = (Get-Date) - (Get-Item $current).LastWriteTime
if ($age.TotalMinutes -gt 5) { fail "current.md 太老" }

# log
$log = Join-Path $env:LOCALAPPDATA "cozmio\cozmio.log"
$logContent = Get-Content $log -Raw
if ($logContent -notmatch '\[world_projector\] started') { fail }
if ($logContent -notmatch '\[world_projector\] wrote current\.md') { fail }
if ($logContent -notmatch '\[world_projector\] wrote days/') { fail }

# CLI 等价性
$cli = & cozmio world current 2>&1
if ($LASTEXITCODE -ne 0) { fail "cozmio world current exit code $LASTEXITCODE" }
if ($cli -ne $content) { fail "CLI 输出与文件不字节相等" }

# 模型放权(可选,需要 chat 一次)
# 用户手动:在 chat panel 输入"我刚才在做什么",然后跑:
#   $traces = Get-ChildItem (Join-Path $env:LOCALAPPDATA "cozmio\recall_traces") -File |
#             Sort-Object LastWriteTime -Descending | Select -First 1
#   $tc = Get-Content $traces.FullName -Raw
#   if ($tc -notmatch '"tool":\s*"(read|grep|glob)"') { fail "模型未调新工具" }

write-host "PASS"
exit 0
```

#### 3e. 状态文件更新

`verification/last_result.json` 替换为本 plan 结果:

```json
{
  "eval_name": "projection_bootstrap_current_and_day_2026-05-27",
  "generated_at": "<ts>",
  "status": "pass_static_runtime_pending",
  "scope": "RP-1..RP-3 of plan 2026-05-27-projection-bootstrap-now-md-plan.md (v2 修订)",
  "summary": "world_projector module + project_current_md/project_day_md pure fns + read/grep/glob tools (Claude Code 路线放权) + main.rs spawn + CLI cozmio world current. cargo check 0 errors. unit tests PASS (≥21 new). static scan PASS. M3 runtime pending: cargo run 30s + verification/m3_world_projector.ps1.",
  "rp_summary": {
    "rp_1_module_and_pure_fns": "PASS — 4 new files; project_current_md + project_day_md pure; ≥7 unit tests; no FORBIDDEN_FIELDS; no v1 命名; screen_memory read_frames_in_range added",
    "rp_2_three_new_tools": "PASS — tool_read + tool_grep + tool_glob (Claude Code 路线参数自由度); ≥14 unit tests; provider.rs 注册新 3 工具(旧 4 工具暂留过渡); HTTP routes added",
    "rp_3_wiring_and_cli_and_verify": "PASS — main.rs spawn no feature gate; cozmio world current CLI; static scan PASS; M3 runtime pending"
  },
  "static_scans": [
    {"path": "verification/scan_world_projector_current_and_day.ps1", "status": "PASS"},
    {"path": "cargo check -p cozmio --lib", "status": "PASS"},
    {"path": "cargo test -p cozmio --lib world_projector::", "status": "PASS"},
    {"path": "cargo test -p cozmio --lib agent_query_api::world_tools::", "status": "PASS"}
  ],
  "files_touched": [
    "cozmio/src-tauri/Cargo.toml (sha2 added if missing)",
    "cozmio/src-tauri/src/main.rs",
    "cozmio/src-tauri/src/world_projector/mod.rs (new)",
    "cozmio/src-tauri/src/world_projector/paths.rs (new)",
    "cozmio/src-tauri/src/world_projector/project.rs (new)",
    "cozmio/src-tauri/src/world_projector/runner.rs (new)",
    "cozmio/src-tauri/src/screen_memory/storage/reader.rs (read_frames_in_range)",
    "cozmio/src-tauri/src/agent_query_api/world_tools.rs (new)",
    "cozmio/src-tauri/src/agent_query_api/server.rs (3 new routes)",
    "cozmio/src-tauri/src/recall_agent/provider.rs (3 new tool specs)",
    "cozmio/cli/.../world_current.rs (new CLI subcmd)",
    "verification/scan_world_projector_current_and_day.ps1 (new)",
    "verification/m3_world_projector.ps1 (new)",
    "verification/last_result.json",
    "feature_list.json",
    "claude-progress.txt"
  ],
  "m3_runtime_pending": {
    "instructions": "1) cargo build -p cozmio --bin cozmio --release; 2) launch cozmio.exe; 3) wait 30s; 4) run verification/m3_world_projector.ps1; 5) verify exit 0; 6) (optional) chat panel ask '我刚才在做什么' and check recall_traces for read/grep/glob tool calls",
    "expected_log_artefacts": [
      "[world_projector] started, world_root=...",
      "[world_projector] wrote current.md, event_count=N",
      "[world_projector] wrote days/<date>.md, event_count=N"
    ],
    "expected_file_artefacts": [
      "%LOCALAPPDATA%\\cozmio\\world\\current.md exists with frontmatter window_kind: sliding_30min",
      "%LOCALAPPDATA%\\cozmio\\world\\days\\<today>.md exists with window_kind: day:<today>"
    ]
  },
  "next_session_handoff": "RP-1..RP-3 complete static. M3 runtime needs user cargo run. Next plan: 2026-05-28-projection-extend-and-cli-full-plan.md (今天 days backfill + watermark + 全套 CLI cozmio world today/day/glob/grep + cozmio memory grep + recall_agent system.md 重写让模型只用新 3 工具 + 删旧 4 工具)."
}
```

`feature_list.json` 添加新 feature 条目:

```json
{
  "id": "PROJECTION-BOOTSTRAP-CURRENT-AND-DAY-2026-05-27",
  "title": "World projector current.md + days/today.md MVP + read/grep/glob tools (Claude Code 放权路线)",
  "type": "traditional_software + wiring + tool_surface",
  "status": "pass_static_runtime_pending",
  "verification_script": "pwsh verification/scan_world_projector_current_and_day.ps1; cargo check -p cozmio --lib; cargo test -p cozmio --lib",
  "last_verification": { ... 同上摘要 },
  "notes": "Plan: docs/superpowers/plans/2026-05-27-projection-bootstrap-now-md-plan.md (v2). Spec: docs/superpowers/specs/2026-05-27-event-projection-and-curated-notes-spec.md (v2 放权路线)."
}
```

`current_task_id` 改为 `PROJECTION-BOOTSTRAP-CURRENT-AND-DAY-2026-05-27`。

`claude-progress.txt` 追加当前 session 状态 + 下一步交接(下一份 plan 是扩展 days backfill + watermark + 全套 CLI + 删旧工具)。

**Risk → Detection**

| 风险 | 怎么发现 |
|---|---|
| spawn 在 feature gate 内 | 静态扫描 grep `#[cfg(feature.*world_projector)]` 命中 = fail |
| current.md 写出但 mtime 不更新 | m3 脚本断言 mtime ≤ 5 分钟 |
| current.md / days/<today>.md 两文件不一致(同时间应该有相同 event 子集) | 不强制一致(因为 current 是滑动窗,day 是从 0 点),但单测覆盖各自正确 |
| projector spawn 后崩溃不重启 | cozmio.log 应有持续 wrote 日志,m3 脚本检查最近 1 分钟有 |
| CLI `cozmio world current` 与文件不一致 | m3 脚本用 PowerShell 字节级比较 |
| 模型同时看 7 工具混乱 | 验收允许过渡态,但 trace 里若全用旧工具 = 警告(不阻塞 MVP) |
| feature_list.json 状态字段写错 | 文档级人工 review |

**口子词扫描**:本 RP 主要是状态文件 + ps1 脚本,grep 易。

**Acceptance Evidence(本 RP 局部)**

- [ ] `pwsh verification/scan_world_projector_current_and_day.ps1` exit 0
- [ ] `cargo build -p cozmio --bin cozmio` exit 0
- [ ] `cozmio world current --help` exit 0(CLI 子命令注册成功)
- [ ] `cat verification/last_result.json | grep "projection_bootstrap_current_and_day"` 命中
- [ ] `cat feature_list.json | grep "PROJECTION-BOOTSTRAP-CURRENT-AND-DAY"` 命中
- [ ] M3 验证留 pending(用户实跑后写补丁 commit)

---

## A-F 自我审查

### A. Spec 输入完整?

- [x] 已读 spec v2(`docs/superpowers/specs/2026-05-27-event-projection-and-curated-notes-spec.md` 路径写在开头)
- [x] Success Picture 主路径 / 切窗 / 边界(2 种) / 失败(2 种) / 不属于这次的 全部翻译为 Acceptance Evidence
- [x] Reframing 讨论被尊重:工具表 = 3(放权路线)在本 plan 真做 RP-2 实现;不再做 v1 的 INDEX.md / now.md;Bronze/Silver/Gold 在 spec 层归档,本 plan 用 Materialized Views / Curated Notes 术语

### B. Current Truth 真实?

- [x] FactStreamReader::range / ::latest 行号(reader.rs:13/17)从仓库读出
- [x] WindowSnapshot schema 字段从 schema.rs:3-15 读出
- [x] FrameFullRow 字段从 reader.rs:43-51 读出,缺 `read_frames_in_range` 方法的事实已记录
- [x] main.rs:653-657 fact_stream spawn 位置从仓库读出
- [x] tool_client.rs ALLOWED_TOOLS 当前 4 个的事实已记录
- [x] HEAD commit 6c38ca43 从 git log 读出

### C. 数据流闭环?

- [x] RP-1 数据流图 fact_stream + screen_memory → ProjectEvent vec → project_*_md → tmp+rename → current.md / days/<today>.md,无断点
- [x] RP-2 数据流图 模型 → tool_call → tool_client → HTTP → world_tools → fs → 响应,无断点;路径白名单层有专门 detection
- [x] RP-3 数据流图 setup -> spawn -> runner loop;CLI -> 路径包装 -> stdout;静态/动态双验证路径,无断点

### D. 风险都映射到检测?

- [x] 每个 RP 都有 Risk → Detection 表
- [x] mainline-wiring 六条反模式逐条对照(RP-3)
- [x] 路径越界(RP-2 sleeper channel 攻击面)单测覆盖
- [x] 已知盲区(7 工具过渡态混乱)写在 Risk 表里,验收允许

### E. 口子词清零?

`grep -nE "通常|大概|看起来|视情况|应该|如有必要|approximately|roughly|maybe|probably|if needed" plans/2026-05-27-projection-bootstrap-now-md-plan.md` 期望 0 命中。

(已自查;若发现命中,本计划阻塞,不许进 RP-1。)

### F. 验证可机械执行?

- [x] cargo 命令 + 退出码
- [x] grep + 命中数
- [x] ps1 脚本 + exit 0
- [x] 文件存在性 + mtime
- [x] 日志行 substring 匹配
- [x] 字节级比较(CLI 等价性)
- [x] trace 文件 JSON 字段匹配(模型放权证据)

无主观证据。

---

## M1 / M2 / M3 接线证据

| 层 | 命令 | 期望 |
|---|---|---|
| **M1** | `git log master --since=<plan-start> -- cozmio/src-tauri/src/world_projector/ cozmio/src-tauri/src/agent_query_api/world_tools.rs` | 至少一条 commit |
| **M2** | `grep -n "spawn_world_projector_loop\|world_projector::" cozmio/src-tauri/src/main.rs` | ≥ 2 次,且不在 `#[cfg(feature)]` 块 |
| **M3** | `pwsh verification/m3_world_projector.ps1` | exit 0 |

---

## 一句话标准

> **3 个 RP:加 world_projector 模块 + 加 read/grep/glob 三工具 + 接进 main.rs + 写 cozmio world current CLI + 写验证。
> 跑通 = `cargo run 30 秒后 cozmio world current` 看到真窗口 + 原始 OCR + frontmatter,再问 chat 模型自己用 read/grep/glob 找答案。
> 没跑通 = 没完成,M3 没过。**
