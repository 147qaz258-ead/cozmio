# Phase 1 — Bugs & Diagnostics Implementation Plan

Date: 2026-05-28
Type: Implementation Plan(decision-complete,执行者拿到就能干)
Owner: 主 agent
Plan ID: PHASE1-BUGS-AND-DIAGNOSTICS-2026-05-28

## 上游依据

- `docs/superpowers/specs/2026-05-28-cozmio-product-bugs-problem-definition.md` — 5 个问题(§1 §2 §3 §4 §5)+ 4 个关联观察。本 plan 处理 §1 §2 §3 §4。
- `.agents/skills/systematic-debugging/SKILL.md` — **NO FIXES WITHOUT RELIABLE FEEDBACK LOOP FIRST**。§2 §3 反馈不足 → 本 plan 只造反馈,不修产品逻辑;§1 §4 反馈充足 → 直接修。
- `AGENTS.md` — M1 / M2 / M3 接线证据;不许引入 FORBIDDEN_FIELDS;commit 飞轮三件套同步。
- `docs/superpowers/specs/2026-05-26-mainline-wiring-anchor.md` — M1 commit / M2 spawn / M3 fresh artefact。

## 目标

让下次实测产生足够证据,使 §2 OCR 链路 + §3 模型不说话能在 Phase 2 被精确定位到具体一层。同时把已经有充足反馈的 §1 §4 直接修好。

**Phase 1 完成 ≠ §2 §3 修好**。Phase 1 完成 = 用户重启 cozmio.exe + chat 一次后,日志里出现以下证据,Phase 2 才能开始:

- `[ScreenMemoryWriter] flushed frames=X ocr_hits=Y window_events=Z segments=W` 一行/次
- `[OcrRunner] hits empty for frame Z` 或 `[OcrRunner] AppendOcrHits send failed: ...`
- `[Startup] db=X bytes db-wal=Y bytes frames=N ocr_text=M ocr_done=K`
- `[RecallStreamSink] step=N finish=stop completion_tokens=0 content_chunks=0 thinking_chunks=0` 或类似数据

## 验收口径(每条都必须达到)

- 所有改动在 master 上,不在 worktree / stash / 分支
- `cargo build -p cozmio --bin cozmio` 0 errors
- `cargo test -p cozmio --lib --no-run` 编译通过
- 新增 / 改动单测全过
- §1 修复有新增 ≥ 2 个单测覆盖 tilde 展开
- §4 修复在 Windows 路径下编译通过(添加了 `#[cfg(windows)]` 守卫)
- M3 待用户实跑(本计划不替用户跑)

## 不属于本计划(防止 RP 爆炸)

以下条目**明确剔除**,留 Phase 2 / Phase 3 处理:

- §2 OCR 链路根因修复(候选 A WAL bloat / 候选 B channel 丢消息 / 候选 C schema rollback / 候选 D 时间窗错位)。Phase 1 只造反馈,Phase 2 基于 Phase 1 数据决策。
- §3 模型不说话根因修复(prompt vs sink vs 模型行为)。Phase 1 只加 raw chunk 日志,Phase 2 决策。
- system.md 加"工具调用完总结一句"(Claude Code `getOutputEfficiencySection` 同款) → 留 Phase 3。
- §5 云端 IPv6 → 用户网络问题,不处理。
- §8.4 旧 session_episode / shadow / decisions 死产物目录清理 → 留另一份 spec。
- 把 `world/days/<date>/ocr/<frame_id>.txt` 这类"OCR 走文件,db 退后端"的设计 → 留另一份 spec。
- writer 改返回值(增加 per-table 细分接口)、reader.rs 增加诊断 query API。诊断只走 log,不动 API surface。
- 把 `let _ = ...` 全局清扫 → 只清 `ocr_runner.rs::1550` 这一处和 `ocr_runner.rs::969` `::990` `::1549` 共 4 处直接相关的;其它留下次。

## RP-1 — §1 致命修:`tool_glob` 加 `expand_tilde_to_data_dir`

### 文件
`cozmio/src-tauri/src/agent_query_api/tools/glob/mod.rs`

### 现状(已读源码,line 16-26)

```rust
pub fn tool_glob(ctx: &ToolContext, pattern: &str) -> Result<String, ToolError> {
    if pattern.is_empty() { ... }

    let pattern_path = Path::new(pattern);
    let absolute_pattern: PathBuf = if pattern_path.is_absolute() {
        pattern_path.to_path_buf()
    } else {
        ctx.data_dir.join(pattern)   // ← 模型传 "~/.cozmio/world/*" 时,
                                     //   此处拼成 <data_dir>\~\.cozmio\world\*
                                     //   canonicalize 必败
    };
    ...
}
```

`expand_tilde_to_data_dir` 在 `cozmio/src-tauri/src/agent_query_api/tools/shared/path_validation.rs:42`:

```rust
pub fn expand_tilde_to_data_dir(ctx: &ToolContext, raw: &str) -> PathBuf {
    if let Some(rest) = raw.strip_prefix("~/.cozmio/") {
        return ctx.data_dir.join(rest);
    }
    if let Some(rest) = raw.strip_prefix("~\\.cozmio\\") {
        return ctx.data_dir.join(rest);
    }
    PathBuf::from(raw)
}
```

read / grep 都通过 `canonicalize_under_roots → expand_tilde_to_data_dir` 链路展开;glob 漏。

### 改动

#### 1.1 文件顶部 import

```rust
use super::shared::path_validation::{
    ensure_under_allowed_roots, expand_tilde_to_data_dir, longest_non_glob_prefix,
};
```

(现有 import 是 `ensure_under_allowed_roots, longest_non_glob_prefix`,加 `expand_tilde_to_data_dir`。)

#### 1.2 `tool_glob` 内 absolute_pattern 计算逻辑

旧:

```rust
let pattern_path = Path::new(pattern);
let absolute_pattern: PathBuf = if pattern_path.is_absolute() {
    pattern_path.to_path_buf()
} else {
    ctx.data_dir.join(pattern)
};
```

新:

```rust
// Expand "~/.cozmio/..." or "~\.cozmio\..." to <data_dir>/... so the glob
// behavior is consistent with read / grep (which both canonicalize via
// expand_tilde_to_data_dir → canonicalize_under_roots). Without this,
// the model paste-following the system prompt's tilde convention causes
// every glob call to fail with "file_not_found: glob prefix
// <data_dir>\~\.cozmio\world".
let expanded = expand_tilde_to_data_dir(ctx, pattern);
let absolute_pattern: PathBuf = if expanded.is_absolute() {
    expanded
} else {
    ctx.data_dir.join(expanded)
};
```

注意:`expand_tilde_to_data_dir` 对 tilde 输入返回绝对路径(`ctx.data_dir.join(rest)`),对非 tilde 输入返回 `PathBuf::from(raw)` 即相对路径。`is_absolute()` 检查正确分流两种情况。

### 测试(新增 2 个)

加在 `mod.rs` 的 `mod tests` 内:

```rust
#[test]
fn glob_expands_tilde_unix_form_to_data_dir() {
    let (_tmp, ctx) = make_ctx();
    let target = ctx.data_dir.join("world").join("days").join("2026-05-28.md");
    write(&target, "stub");
    let out = tool_glob(&ctx, "~/.cozmio/world/days/*.md").unwrap();
    assert!(out.contains("matches=\"1\""), "got: {}", out);
    assert!(out.contains("2026-05-28.md"), "got: {}", out);
}

#[test]
fn glob_expands_tilde_windows_form_to_data_dir() {
    let (_tmp, ctx) = make_ctx();
    let target = ctx.data_dir.join("world").join("days").join("2026-05-28.md");
    write(&target, "stub");
    let out = tool_glob(&ctx, "~\\.cozmio\\world\\days\\*.md").unwrap();
    assert!(out.contains("matches=\"1\""), "got: {}", out);
}
```

### 验证

```cmd
cd cozmio
cargo test -p cozmio --lib agent_query_api::tools::glob
```

预期:旧 4 个测试全过 + 新 2 个测试全过。

## RP-2 — §4 设计错修:ffmpeg `CREATE_NO_WINDOW`

### 文件
`cozmio/src-tauri/src/screen_memory/capture/video_recorder.rs`

### 现状

`Command::new("ffmpeg")` 出现 2 次:
- line 148 `check_ffmpeg()` —— 启动时探测 ffmpeg 可用性,`.status()` 同步等待
- line 203 `start_mp4_recording()` —— 长驻子进程,`.spawn()` 异步

两处都没有 `creation_flags(CREATE_NO_WINDOW)`。Windows 下默认会显示 console window;每次 segment 滚动(start + 终结)= 闪 2 次,与用户感受的"固定频率闪 2 下"对齐。`segment_duration_secs = 300`(5 分钟),今日 17 段 = 17 × 2 = 34 次闪 ≈ 用户体感节奏。

`CREATE_NO_WINDOW = 0x08000000`(Windows API 常量)。

### 改动

#### 2.1 文件顶部加 import(在 `use std::process::{Child, Command, Stdio};` 之后)

```rust
#[cfg(windows)]
use std::os::windows::process::CommandExt;

/// Windows `CREATE_NO_WINDOW` flag — suppresses the console window that
/// `Command::spawn` otherwise pops for child processes that don't have
/// their own UI. ffmpeg flashes a console for ~100ms on start and on
/// graceful exit, which fires at every 5-minute segment rotation
/// (≈17 segments/day = 34 flashes). Setting this flag silences both
/// without affecting recording behavior.
#[cfg(windows)]
const CREATE_NO_WINDOW: u32 = 0x08000000;
```

#### 2.2 line 148 `check_ffmpeg()`:加 `creation_flags`

旧:

```rust
pub fn check_ffmpeg() -> bool {
    Command::new("ffmpeg")
        .arg("-version")
        .stdout(Stdio::null())
        .stderr(Stdio::null())
        .status()
        .is_ok()
}
```

新:

```rust
pub fn check_ffmpeg() -> bool {
    let mut cmd = Command::new("ffmpeg");
    cmd.arg("-version")
        .stdout(Stdio::null())
        .stderr(Stdio::null());
    #[cfg(windows)]
    cmd.creation_flags(CREATE_NO_WINDOW);
    cmd.status().is_ok()
}
```

#### 2.3 line 203 `start_mp4_recording()`:加 `creation_flags`

旧:

```rust
match Command::new("ffmpeg")
    .args([ ... ])
    .stdin(Stdio::piped())
    .stdout(Stdio::null())
    .stderr(Stdio::null())
    .spawn()
{
    Ok(child) => { ... }
    Err(e) => { ... }
}
```

新:

```rust
let mut ffmpeg_cmd = Command::new("ffmpeg");
ffmpeg_cmd
    .args([ /* ... 完全保持原样 ... */ ])
    .stdin(Stdio::piped())
    .stdout(Stdio::null())
    .stderr(Stdio::null());
#[cfg(windows)]
ffmpeg_cmd.creation_flags(CREATE_NO_WINDOW);
match ffmpeg_cmd.spawn() {
    Ok(child) => { ... }
    Err(e) => { ... }
}
```

`args` 数组完整保留:`-y`、`-f gdigrab`、`-framerate 1`、`-i desktop`、`-c:v libx264`、`-preset veryfast`、`-crf 28`、`-r 1`、`-t {segment_duration}`、`-f mp4`、`-movflags frag_keyframe+empty_moov+default_base_moof`、`tmp_path`。

### 测试

无新增功能测试(测"窗口闪不闪"需 GUI 抓帧,本计划不做)。但要保证 cfg(windows) 不破坏:

#### 2.4 现有测试维持

- `check_ffmpeg_returns_bool` —— 平台无关,继续过
- `jpeg_fallback_creates_expected_dir_structure` —— 与 ffmpeg 无关,继续过
- 其余 5 个测试 —— 与本改动无关

### 验证

```cmd
cd cozmio
cargo build -p cozmio --bin cozmio
cargo test -p cozmio --lib screen_memory::capture::video_recorder
```

预期:0 errors;7 个 video_recorder 单测继续过。

## RP-3 — §2 诊断:OCR 链路写入计数 log

### 目标
让用户重启后,每次 writer 1 秒 flush 周期都打一行 `flushed frames=X ocr_hits=Y ...`,且 ocr_runner 把"hits 为空"和"send 失败"两种情况显式记账。这样 Phase 2 能判断:
- 如果 `ocr_hits=0` 持续每秒 → 写入侧根本没收到 hits → 候选 B
- 如果 `ocr_hits>0` 但 db 里 `ocr_text` 行数不增 → flush rollback 失败 → 候选 C
- 如果两者都正常但 reader 看不到 → WAL bloat → 候选 A

### 文件 1:`cozmio/src-tauri/src/screen_memory/storage/writer.rs`

#### 3.1 改 `flush_pending` 方法(line 36-101)

`flush_pending` 当前用单一 `count: usize` 累计所有 row 数。改成保留外部签名(返回总 count)+ 内部按 table 分桶 + flush 后打一行 log。

```rust
pub fn flush_pending(&mut self) -> rusqlite::Result<usize> {
    let mut requests: Vec<WriteRequest> = Vec::new();
    while let Ok(req) = self.rx.try_recv() {
        requests.push(req);
    }

    if requests.is_empty() {
        return Ok(0);
    }

    let tx = self.conn.transaction()?;

    // Per-table counters for Phase 1 diagnostics (specs/§2 OCR-chain
    // visibility). External return type stays `usize` total count so
    // call-sites are unaffected.
    let mut frames_n = 0usize;
    let mut ocr_hits_n = 0usize;
    let mut window_events_n = 0usize;
    let mut segments_n = 0usize;
    let mut url_visits_n = 0usize;

    for req in requests {
        match req {
            WriteRequest::AppendFrames(frames) => {
                for f in &frames {
                    tx.execute( /* 不动 */ )?;
                }
                frames_n += frames.len();
            }
            WriteRequest::AppendOcrHits(hits) => {
                for h in &hits {
                    tx.execute( /* 不动 */ )?;
                }
                ocr_hits_n += hits.len();
            }
            WriteRequest::AppendWindowEvents(events) => {
                for e in &events {
                    tx.execute( /* 不动 */ )?;
                }
                window_events_n += events.len();
            }
            WriteRequest::UpsertSegment(seg) => {
                tx.execute( /* 不动 */ )?;
                segments_n += 1;
            }
            WriteRequest::AppendUrlVisits(visits) => {
                for v in &visits {
                    tx.execute( /* 不动 */ )?;
                }
                url_visits_n += visits.len();
            }
        }
    }

    tx.commit()?;

    let total = frames_n + ocr_hits_n + window_events_n + segments_n + url_visits_n;
    log::info!(
        "[ScreenMemoryWriter] flushed frames={} ocr_hits={} window_events={} segments={} url_visits={}",
        frames_n, ocr_hits_n, window_events_n, segments_n, url_visits_n
    );
    Ok(total)
}
```

注意:
- 返回值仍是 `usize` 总数 = 5 个分桶之和。所有 6 个使用 `flush_pending` 返回值的现有单测(`insert_1000_frames_and_count` 等)签名不变,断言 `assert_eq!(flushed, 1000)` 仍成立。
- `tx.commit()?` 失败时函数提前 `?` 抛错,**不打 log** —— 避免误以为成功。这是 Phase 1 想要的语义:**只有 commit 成功才记账**。

#### 3.2 测试

无新增。原 6 个测试全部保留,因为返回 total count 行为不变。

### 文件 2:`cozmio/src-tauri/src/screen_memory/capture/ocr_runner.rs`

#### 3.3 改 line ~1545-1555 OCR worker 成功路径

旧(line 1545-1555):

```rust
Ok(hits) => {
    core.prev_frame_hash = current_hash;
    let mut done_frame = frame;
    done_frame.ocr_status = "done".to_string();
    let _ = core
        .writer_tx
        .send(WriteRequest::AppendFrames(vec![done_frame]));
    if !hits.is_empty() {
        let _ = core.writer_tx.send(WriteRequest::AppendOcrHits(hits));
    }
    if let Ok(mut s) = status.lock() {
        s.completed += 1;
        s.last_success_at_ms = Some(now_ms());
    }
}
```

新:

```rust
Ok(hits) => {
    core.prev_frame_hash = current_hash;
    let frame_id_for_log = frame.frame_id.clone();
    let hits_count = hits.len();
    let mut done_frame = frame;
    done_frame.ocr_status = "done".to_string();
    if let Err(e) = core
        .writer_tx
        .send(WriteRequest::AppendFrames(vec![done_frame]))
    {
        log::warn!(
            "[OcrRunner] AppendFrames(done) send failed for {}: {}",
            frame_id_for_log, e
        );
    }
    if hits_count == 0 {
        log::info!(
            "[OcrRunner] hits empty for frame {} (OCR returned 0 boxes)",
            frame_id_for_log
        );
    } else if let Err(e) = core
        .writer_tx
        .send(WriteRequest::AppendOcrHits(hits))
    {
        log::warn!(
            "[OcrRunner] AppendOcrHits send failed for frame {} ({} hits dropped): {}",
            frame_id_for_log, hits_count, e
        );
    } else {
        log::debug!(
            "[OcrRunner] AppendOcrHits sent for frame {} ({} hits)",
            frame_id_for_log, hits_count
        );
    }
    if let Ok(mut s) = status.lock() {
        s.completed += 1;
        s.last_success_at_ms = Some(now_ms());
    }
}
```

为什么用 `log::info!` 记 "hits empty":这是高频事件(每个 OCR 完成的帧都会触发其中一条 info log),但 §2 反馈缺口要求**直接看到这个比例**。Phase 2 修完后改回 debug 或挂 feature flag。

为什么 send err 用 `log::warn!`:channel 满 / 关闭 在生产环境**不该发生**,出现就是真问题。

#### 3.4 测试

`ocr_runner.rs` 现有测试不依赖 send 路径的内部 log,无破坏。本计划**不增加** ocr_runner 单测(诊断 log 不属于行为契约)。

### 文件 3:`cozmio/src-tauri/src/main.rs` —— 启动时打印 db 状态

#### 3.5 在 `ensure_schema` 之后、writer thread 之前(line ~589 附近)加诊断块

旧(line ~580-595):

```rust
if let Err(e) = crate::screen_memory::storage::schema::ensure_schema(&sm_paths.db_path) {
    log::error!("Failed to ensure screen_memory schema: {}", e);
    return;
}
crate::screen_memory::storage::migrations::run_migrations(&sm_paths.db_path);
let (tx, rx) = crate::screen_memory::storage::writer::create_writer_channel();
```

新:

```rust
if let Err(e) = crate::screen_memory::storage::schema::ensure_schema(&sm_paths.db_path) {
    log::error!("Failed to ensure screen_memory schema: {}", e);
    return;
}
crate::screen_memory::storage::migrations::run_migrations(&sm_paths.db_path);

// Phase 1 diagnostic: surface db / WAL size + key table row counts at
// startup so the user's reboot-and-test cycle produces a baseline for
// Phase 2 root-cause analysis on §2 (99.66% Frame segments lacking OCR).
log_screen_memory_startup_stats(&sm_paths.db_path);

let (tx, rx) = crate::screen_memory::storage::writer::create_writer_channel();
```

#### 3.6 在 `main.rs` 末尾(或紧跟该 setup block 同一文件)加 helper 函数

```rust
fn log_screen_memory_startup_stats(db_path: &std::path::Path) {
    use std::fs;

    let db_size = fs::metadata(db_path)
        .map(|m| m.len() as i64)
        .unwrap_or(-1);
    let wal_path = db_path.with_extension("db-wal");
    let wal_size = fs::metadata(&wal_path)
        .map(|m| m.len() as i64)
        .unwrap_or(-1);

    let conn = match rusqlite::Connection::open_with_flags(
        db_path,
        rusqlite::OpenFlags::SQLITE_OPEN_READ_ONLY,
    ) {
        Ok(c) => c,
        Err(e) => {
            log::warn!(
                "[Startup] db_size={} wal_size={} (read-only open failed: {})",
                db_size, wal_size, e
            );
            return;
        }
    };

    let frames_n: i64 = conn
        .query_row("SELECT COUNT(*) FROM frames", [], |r| r.get(0))
        .unwrap_or(-1);
    let ocr_text_n: i64 = conn
        .query_row("SELECT COUNT(*) FROM ocr_text", [], |r| r.get(0))
        .unwrap_or(-1);
    let ocr_done_n: i64 = conn
        .query_row(
            "SELECT COUNT(*) FROM frames WHERE ocr_status='done'",
            [],
            |r| r.get(0),
        )
        .unwrap_or(-1);

    log::info!(
        "[Startup] db_size={} wal_size={} frames={} ocr_text={} ocr_done={}",
        db_size, wal_size, frames_n, ocr_text_n, ocr_done_n
    );
}
```

### 验证(全部走 cargo)

```cmd
cd cozmio
cargo build -p cozmio --bin cozmio
cargo test -p cozmio --lib screen_memory::storage::writer
cargo test -p cozmio --lib screen_memory::capture::ocr_runner
```

预期:
- 0 errors
- writer 6 个单测全过(返回值语义未变)
- ocr_runner 现有单测全过

## RP-4 — §3 诊断:reactor `RecallStreamSink` raw chunk 计数

### 目标
让 trace 之外多一份运行时反馈:每个 step 结束时(finish_reason=stop / tool_calls / 其它),log 一行 `step=N finish=X completion_tokens=N content_chunks=N thinking_chunks=N raw_lines=N`。

这样 §3 候选能直接被排除/坐实:
- `completion_tokens=0 AND content_chunks=0` → provider 真没发(候选 C 模型行为正常,或候选 A 数据没到 sink)
- `completion_tokens=0 AND content_chunks>0` → sink 收到 delta 但 stream 末端被吞 → 候选 A 部分坐实
- `completion_tokens>0 AND content_chunks=0` → 反向异常,sink 没收到 stream → 候选 A 坐实

### 文件
`cozmio/src-tauri/src/recall_agent/reactor.rs`

### 改动

#### 4.1 给 `RecallStreamSink` 加 3 个计数字段(line 107-118)

旧:

```rust
struct RecallStreamSink<'a> {
    progress: &'a dyn ProgressSink,
    step: u32,
    chunks: &'a mut Vec<RawChunk>,
    last_raw_line: String,
}
```

新:

```rust
struct RecallStreamSink<'a> {
    progress: &'a dyn ProgressSink,
    step: u32,
    chunks: &'a mut Vec<RawChunk>,
    last_raw_line: String,
    /// Phase 1 diagnostic counters (specs §3 reliable-feedback gap).
    /// Reset implicitly per turn because the sink is rebuilt on each
    /// step in `run_react`. These let `on_provider_ended` cross-check
    /// completion_tokens against actual deltas the sink received from
    /// the streaming provider — the smoking gun for whether the model
    /// stayed silent or our pipeline dropped the final chunk.
    content_chunk_count: u32,
    thinking_chunk_count: u32,
    raw_line_count: u32,
}
```

#### 4.2 `on_chunk` 增加计数(line 120-149)

在现有 emit / push 之后,根据 `chunk.kind` 累加对应计数器:

```rust
fn on_chunk(&mut self, chunk: ChatChunk<'_>) {
    let kind_str = match chunk.kind {
        ChatChunkKind::Thinking => "thinking",
        ChatChunkKind::Content => "content",
    };
    self.progress.emit(&RecallProgressEvent { /* 不动 */ });
    let rc = match chunk.kind {
        ChatChunkKind::Thinking => RawChunk::ThinkingDelta { raw: chunk.text.to_string() },
        ChatChunkKind::Content => RawChunk::ContentDelta { raw: chunk.text.to_string() },
    };
    self.progress.emit_chunks(std::slice::from_ref(&rc));
    self.chunks.push(rc);
    match chunk.kind {
        ChatChunkKind::Thinking => self.thinking_chunk_count += 1,
        ChatChunkKind::Content => self.content_chunk_count += 1,
    }
}
```

#### 4.3 `on_raw_line` 增加 raw_line_count(line ~151)

在现有 emit_chunks / push 之后:

```rust
fn on_raw_line(&mut self, raw: &str) {
    self.last_raw_line.clear();
    self.last_raw_line.push_str(raw);
    let rc = RawChunk::ProviderRawLine { raw: clip_8kb(raw) };
    self.progress.emit_chunks(std::slice::from_ref(&rc));
    self.chunks.push(rc);
    self.raw_line_count += 1;
}
```

#### 4.4 `on_provider_ended` 加 log

旧:

```rust
fn on_provider_ended(
    &mut self,
    finish_reason: &str,
    prompt_tokens: u32,
    completion_tokens: u32,
) {
    let rc = RawChunk::ProviderEnded {
        finish_reason: finish_reason.to_string(),
        prompt_tokens,
        completion_tokens,
    };
    self.progress.emit_chunks(std::slice::from_ref(&rc));
    self.chunks.push(rc);
}
```

新:

```rust
fn on_provider_ended(
    &mut self,
    finish_reason: &str,
    prompt_tokens: u32,
    completion_tokens: u32,
) {
    let rc = RawChunk::ProviderEnded {
        finish_reason: finish_reason.to_string(),
        prompt_tokens,
        completion_tokens,
    };
    self.progress.emit_chunks(std::slice::from_ref(&rc));
    self.chunks.push(rc);
    log::info!(
        "[RecallStreamSink] step={} finish={} prompt_tokens={} completion_tokens={} content_chunks={} thinking_chunks={} raw_lines={}",
        self.step,
        finish_reason,
        prompt_tokens,
        completion_tokens,
        self.content_chunk_count,
        self.thinking_chunk_count,
        self.raw_line_count
    );
}
```

#### 4.5 修复构造点

每个 `RecallStreamSink { ... }` 字面量构造点都要加 3 个新字段。已知有 2 处:
- line ~365 `let mut sink = RecallStreamSink { progress, step, chunks: &mut sink_chunks, last_raw_line: String::new() };` → 末尾加 `content_chunk_count: 0, thinking_chunk_count: 0, raw_line_count: 0,`
- line ~909 测试 `recall_stream_sink_emits_model_chunk_with_kind_and_delta` → 同样补 3 个字段

### 测试

#### 4.6 已有测试 `recall_stream_sink_emits_model_chunk_with_kind_and_delta`

补 3 个字段后必须继续过(它只检查 model_chunk + raw_chunks event,不检查计数 log)。

#### 4.7 新增测试 `recall_stream_sink_counts_content_and_thinking_chunks`

```rust
#[test]
fn recall_stream_sink_counts_content_and_thinking_chunks() {
    let progress = CapturingSink::default();
    let mut chunks: Vec<RawChunk> = Vec::new();
    let mut sink = RecallStreamSink {
        progress: &progress,
        step: 1,
        chunks: &mut chunks,
        last_raw_line: String::new(),
        content_chunk_count: 0,
        thinking_chunk_count: 0,
        raw_line_count: 0,
    };
    sink.on_chunk(ChatChunk { kind: ChatChunkKind::Thinking, text: "think a" });
    sink.on_chunk(ChatChunk { kind: ChatChunkKind::Thinking, text: "think b" });
    sink.on_chunk(ChatChunk { kind: ChatChunkKind::Content, text: "content x" });
    sink.on_raw_line("provider raw 1");

    assert_eq!(sink.thinking_chunk_count, 2);
    assert_eq!(sink.content_chunk_count, 1);
    assert_eq!(sink.raw_line_count, 1);
}
```

(`CapturingSink` 是 reactor.rs 测试模块里现成的 sink,与 line ~901 同款。`ChatChunk` / `ChatChunkKind` / `RawChunk` 都已在测试模块作用域内可用,不需要额外 use。)

### 验证

```cmd
cd cozmio
cargo build -p cozmio --bin cozmio
cargo test -p cozmio --lib recall_agent::reactor
```

预期:0 errors;原有 reactor 测试 + 新 1 个测试全过。

## 验证总表

| RP | 文件 | 改动类型 | 单测 | M1 | M2 | M3 |
|---|---|---|---|---|---|---|
| 1 | tools/glob/mod.rs | 修复 + 新单测 | 旧 4 + 新 2 | commit on master | 已 spawn(无变化) | 用户实跑 chat,trace 里 glob `~/...` 不再 file_not_found |
| 2 | screen_memory/capture/video_recorder.rs | 修复 | 现有 7 不变 | commit on master | 已 spawn(无变化) | 用户实跑 cozmio.exe,5 分钟内观察是否还有 console 闪窗 |
| 3 | screen_memory/storage/writer.rs + capture/ocr_runner.rs + main.rs | 加 log + 启动诊断 | 现有不变 | commit on master | main.rs 已 spawn writer thread + 新 helper 在 setup 同一块 | cozmio.log 出现 `[Startup] db_size=... ocr_text=...` 一行 + `[ScreenMemoryWriter] flushed ocr_hits=...` 周期性多行 |
| 4 | recall_agent/reactor.rs | 加计数字段 + log + 新单测 | 现有 + 新 1 | commit on master | 已 spawn(无变化) | 用户实跑 chat,cozmio.log 出现 `[RecallStreamSink] step=N finish=...` 至少一行/turn |

## 反馈循环说明(本 plan 的核心)

Phase 1 完成后,用户重启 cozmio.exe + chat 一次。日志会出现以下证据组合,Phase 2 就有了 reliable feedback loop:

### §2 OCR 链路诊断决策树

| 启动 log 看到 | flush log 看到 | OCR runner log 看到 | 结论 → Phase 2 修哪一层 |
|---|---|---|---|
| `ocr_text=N(N 与累计帧数比例 ~30%)` | 持续 `ocr_hits>0` | 几乎无 hits empty | 候选 A WAL bloat → 修 reader,不修写入 |
| `ocr_text=N(N 远小于 frames)` | 持续 `ocr_hits=0` | 大量 `hits empty` | OCR daemon 真没识别出文字 → 修 daemon / GPU init / OCR 模型 |
| `ocr_text=N(N 远小于 frames)` | 偶发 `ocr_hits>0` | 大量 `AppendOcrHits send failed` | 候选 B channel 丢消息 → 修 buffer 大小 / 改 unbounded |
| flush 前后 `ocr_text` 计数没增 | `ocr_hits>0` 但下次启动 `ocr_text` 没涨 | 无 send err | 候选 C transaction rollback → 检查 ocr_text 表约束 |

### §3 模型不说话诊断决策树

| trace 看到 | RecallStreamSink log 看到 | 结论 → Phase 2 修哪一层 |
|---|---|---|
| `completion_tokens=0` | `content_chunks=0 thinking_chunks=0 raw_lines>0` | 候选 C 正常,gemini tool_call 后停 → 修 prompt(Phase 3) |
| `completion_tokens=0` | `content_chunks>0` | 候选 A 部分坐实,sink 收到 delta 但 trace 没记 → 修 trace writer |
| `completion_tokens>0` | `content_chunks=0` | 候选 A 完全坐实,provider 报有 token 但 sink 没收到 → 修 provider stream parser |

## 飞轮 commits 规划

按 commit 主题分组,执行顺序:

1. **commit A**(RP-1):`fix(glob): expand ~/.cozmio tilde to data_dir like read+grep`
   - tools/glob/mod.rs 单文件改动 + 新 2 测
2. **commit B**(RP-2):`fix(video_recorder): suppress ffmpeg console window on Windows`
   - video_recorder.rs 单文件改动
3. **commit C**(RP-3):`feat(diagnostics): per-table flush counts + OCR send-failure log + startup stats`
   - 三文件:writer.rs / ocr_runner.rs / main.rs
4. **commit D**(RP-4):`feat(diagnostics): RecallStreamSink chunk counters and on_provider_ended log`
   - reactor.rs 单文件
5. **commit E**(飞轮三件套):`chore: phase1 verification artefacts and progress`
   - `verification/last_result.json` 切到 `phase1_bugs_and_diagnostics_2026-05-28`
   - `feature_list.json` 加 feature 条目,current_task_id 切到 PHASE1-BUGS-AND-DIAGNOSTICS-2026-05-28
   - `claude-progress.txt` 顶部追加 session 状态 + 下一 session 交接(等用户重启实测后才能写完整;先写"待实测填 §2 §3 数据" 占位)

每个 commit 独立编译通过(用 `cargo build -p cozmio --bin cozmio` 验)。

## 风险 / 假设

- **假设 1**:`expand_tilde_to_data_dir` 对 `~\.cozmio\...`(双反斜杠)的 strip_prefix 在 Rust source code 字面量中等价于 `~\\.cozmio\\`。已读源码确认(line 47-48)。
- **假设 2**:`Command::creation_flags` 在 stable Rust 上的 `std::os::windows::process::CommandExt`。已确认是 std crate 一部分。
- **假设 3**:`log::info!` / `log::warn!` 在 cozmio 进程内被 env_logger 或类似 logger 路由到 cozmio.log。已读 main.rs `setup_file_logging()` 确认 file logger 处于活跃。
- **风险 1**:RP-3 的 `[OcrRunner] hits empty for frame X` 是 **per-frame log**,会膨胀 cozmio.log。预计每秒 ~1 条(OCR 完成节奏)。1 小时 ~3600 条,1 行 ~120 字节 ~430 KB/小时。一份 24 小时 ~10 MB —— 可接受(对照,screen_memory.db 23 MB 数小时增长)。Phase 2 完成后改 `log::debug!`。
- **风险 2**:RP-4 的 `[RecallStreamSink]` log 与 chat 频率挂钩,10 turn/天 ~80 行/天。无膨胀风险。
- **风险 3**:RP-3 main.rs 启动诊断在 `ensure_schema` 之后跑 read-only query;若 db 此刻被另一进程独占写,可能报错 → 已用 `unwrap_or(-1)` + warn 日志兜底,不阻塞启动。

## 文件清单

新建:无

修改:
- `cozmio/src-tauri/src/agent_query_api/tools/glob/mod.rs`
- `cozmio/src-tauri/src/screen_memory/capture/video_recorder.rs`
- `cozmio/src-tauri/src/screen_memory/storage/writer.rs`
- `cozmio/src-tauri/src/screen_memory/capture/ocr_runner.rs`
- `cozmio/src-tauri/src/main.rs`
- `cozmio/src-tauri/src/recall_agent/reactor.rs`
- `verification/last_result.json`
- `feature_list.json`
- `claude-progress.txt`

## 维护历史

| 日期 | 改动 | 作者 |
|---|---|---|
| 2026-05-28 | 初版 plan,4 RP 全部 decision-complete,等待执行 | 主 agent |
