# 屏幕记忆主线修复 + GPU 利用率统筹计划

Date: 2026-05-25
Status: Locked (Tier 2)
Type: Bug fixes + Performance optimization (no new features)
Owner: 接手者（不是计划作者）
Time budget: 1.5–2 days wall clock
Source incidents:
- 实机日志 `cozmio.log` 2026-05-25 01:38:29–01:49:10
- 桌面端聊天截图：`ollama chat request failed: error sending request for url (http://localhost:11434/api/chat)`
- nvidia-smi: RTX 3060 6 GiB / VRAM 5717/6144 MiB / GPU-Util 95%
- ollama `/api/ps`: qwen3-vl:4b context_length=4096

---

## 0. 这个计划是什么

把 4 个**已被实机日志直接证明**的真问题打到 decision-complete 可执行规格。

锁完后唯一出路是执行 + 验证。本计划被派给 1–3 个子 agent；执行者**不允许**自行扩范围、不允许动 v0 popup 链路（已熔断 by `legacy_popup_loop` feature, off）、不允许做"完整 archive 14 个 A 类模块"那种结构调整。

---

## 1. 主线问题（不是猜，是日志证据）

> **屏幕记忆主线没做完。** 飞轮基础设施都建好了，但没有任何一次链路真闭合过。
>
> 原因不是设计错，是 **4 个独立 bug 互相挡着不让对方真跑通**：
>
> 1. **Recall agent /api/chat 100% 失败** — `OllamaChatRequest.options` 没传 `num_ctx`。ollama 服务端默认 context_length = 4096，recall agent 的 system prompt + tool specs + 用户消息一发就超 4k，ollama 拒绝。前端报 `error sending request for url`。
> 2. **OCR runner 每次启动都报 MP4 file not found** — `ocr_runner.rs:1251` 在 mp4 还没写完之前就尝试读，video_recorder 5 分钟一次 segment rotation 才 finalize 一次 mp4。OCR 永远在追不到的目标上。
> 3. **VideoRecorder 每 5 分钟 force-killing ffmpeg** — `video_recorder.rs:337` overran its -t budget。说明 segment 切换逻辑跟 ffmpeg 退出竞争。
> 4. **memory_curator 飞轮触发了 3 次但 reactor 调 ollama 全失败** — 同一个 num_ctx 问题。consumption.jsonl 11KB 写了 trigger 记录，**0 字节 md 产出**。
>
> 这 4 件事一个不修，屏幕记忆主线都没法收尾。

**严格不要做的事**：
- 不做新 feature
- 不动 v0 popup 链路（已熔断，feature off）
- 不动 fact_stream / window_monitor（信息获取层在转，别碰）
- 不改 cozmio.db schema、6 类 md 协议、recall agent system prompt 主文案
- 不引入新 OCR backend（PaddleOCR 当前已经 GPU 跑得动，换 backend 是另一条线）
- 不引入新依赖（DeepEval / Promptfoo 等评测框架不是本计划范围）
- 不写新的 spec / design 文档（纯修 bug + tuning）

---

## 2. 必读文件（按顺序）

1. `AGENTS.md` — 项目铁律 + 系统本质 vs 产品入口元设计原则 + 维护规则
2. `claude-progress.txt` — 当前焦点（特别是 OCR + GPU 那两段）
3. `feature_list.json` — 看 SCREEN-MEMORY-* / MEMORY-CURATOR-V2-* / GPU-* 条目
4. `verification/last_result.json` — 最近一次 OCR runtime fix 结果
5. `docs/superpowers/audits/2026-05-25-b-class-disposition-final-report.md` — 死代码处置报告（解释为什么有些代码看着像 bug 但其实已经 archive 了）
6. `docs/superpowers/specs/2026-05-21-screen-memory-design.md` — 屏幕记忆 spec
7. `docs/superpowers/specs/2026-05-21-recall-agent-design.md` — recall agent spec（特别 §0 工具列表 + system prompt 章节）
8. `docs/superpowers/plans/2026-05-24-memory-curator-v2-flywheel-hardening-plan.md` — Curator v2 hardening 已 done 但飞轮闭环未真触发
9. `docs/superpowers/plans/2026-05-24-gpu-acceleration-and-bench-tool-failure-rootcause-plan.md` — GPU 接通历史
10. `cozmio/src-tauri/src/recall_agent/provider.rs` — RP-1 主修
11. `cozmio/src-tauri/src/screen_memory/capture/ocr_runner.rs` — RP-2 主诊
12. `cozmio/src-tauri/src/screen_memory/capture/video_recorder.rs` — RP-3 主诊
13. `cozmio/src-tauri/src/memory_curator/reactor.rs` — RP-4 关联

---

## 3. Flywheel Bootstrap

flywheel 完整：
- `claude-progress.txt` ≥ 1700 行 ✓
- `feature_list.json` ✓
- `verification/last_result.json` ✓
- `AGENTS.md` ✓
- 上游 spec / plan ✓

---

## 4. Current Truth（实机证据 + grep 实证）

### 4.1 RP-1 Current Truth — num_ctx 字段缺失

读 `cozmio/src-tauri/src/recall_agent/provider.rs` 第 47-51 行：

```rust
#[derive(Serialize)]
struct OllamaChatOptions {
    temperature: f32,
    top_p: f32,
    num_predict: u32,
}
```

**没有 `num_ctx` 字段**。grep 全仓 `num_ctx` 命中 0 次（也就是说 `model_call_coordinator` / `model_client` / 各处调 ollama 都没传）。

ollama `/api/ps` 实测：
```json
{"model":"qwen3-vl:4b","context_length":4096,...}
```

ollama 的默认 `OLLAMA_CONTEXT_LENGTH` 是 4096。每个请求的 options.num_ctx 才能覆盖该模型的运行 context。recall agent system prompt（含 7 工具 spec + INDEX.md 注入）+ 多轮对话历史很容易超 4k → ollama server 端拒绝/截断 → 前端报 `error sending request`。

**用户日志直接证据**（实机截图）：
```
模型调用失败: ollama chat request failed: error sending request for url (http://localhost:11434/api/chat)
```

注意是 "error sending request"，不是 "error 500"——意味着请求**根本没成功送达 ollama**或 ollama 中途断流。

### 4.2 RP-2 Current Truth — OCR 找不到 mp4

读 `cozmio/src-tauri/src/screen_memory/capture/ocr_runner.rs` 第 1242-1253 行：

```rust
// (估计)
let mp4_path = ...;
let resolved = if mp4_path.exists() {
    mp4_path
} else if let Some(tmp_path) = mp4_tmp_fallback() {
    tmp_path
} else {
    return Err(format!("MP4 file not found: {}", mp4_path.display()));
};
```

实机日志（capture 启动后立即）：
```
01:38:29 [INFO] Screen memory capture started (mode=mp4)
01:38:29 [WARN] [OcrRunner] image resolve failed for 01KSDH27XVS7BQ5R0696VDVTC3:
                MP4 file not found: ...\videos\2026-05-25\013829.mp4
01:38:30 [WARN] [OcrRunner] image resolve failed for 01KSDH28XM5WEBQ80CGD0DH5FB:
                MP4 file not found: ...\videos\2026-05-25\013829.mp4
```

也就是 **capture 启动后同一秒**，OCR 就要读还没写完的 mp4。这是时序问题，不是路径问题。

### 4.3 RP-3 Current Truth — ffmpeg overran -t budget

读 `cozmio/src-tauri/src/screen_memory/capture/video_recorder.rs` 第 313-345 行：

```rust
Some(RecordingMode::Mp4) => {
    if let Some(ref mut child) = self.ffmpeg_child {
        match child.try_wait() {
            Ok(Some(_)) => { /* already exited; tick_mp4 will finalize */ }
            _ => {
                log::warn!("[VideoRecorder] ffmpeg overran its -t budget; force-killing");
                let _ = child.kill();
                let _ = child.wait();
            }
        }
    }
    self.finalize_mp4();
    self.start_mp4_recording();
}
```

实机：每 5 分钟一次（01:43:30 / 01:48:30）报这条 warn。说明 ffmpeg 的 `-t <segment_duration>` 没让它自己退，而是被 cozmio 这边的"segment rotation tick"先到达 → kill。结果是：mp4 trailer 不完整，OCR 读到的也可能是被 kill 的脏数据。

### 4.4 RP-4 Current Truth — Curator 触发 3 次 0 产出

实机：
```
01:39:05 [INFO] [memory_curator] trigger fired: TraceHardLimit { tokens: 61304 }
01:44:09 [INFO] [memory_curator] trigger fired: TraceHardLimit { tokens: 63549 }
01:49:10 [INFO] [memory_curator] trigger fired: TraceHardLimit { tokens: 63608 }
```

三次触发但 `memory_curator/` 目录只有 `consumption.jsonl` 11KB（=trigger 流水），**没有任何 md 写入**。

`reactor.rs` 调的也是 ollama `/api/chat`（同一 OllamaChatProvider），所以**RP-1 num_ctx 修了之后 RP-4 自动好**。本 RP 不直接修代码，只验证 RP-1 修完后 Curator 真产出 md。

### 4.5 GPU 利用率 Current Truth

**用户机器 GPU 已经在用**。nvidia-smi 实测：
- RTX 3060 Laptop, 6 GiB VRAM
- VRAM 用了 5717 MiB（94%）
- GPU-Util 95%

ollama `/api/ps`:
- qwen3-vl:4b 占了 4960 MB VRAM
- size_vram == size，表示**全部在 GPU**

所以"GPU 没利用"的体感**不是 GPU 闲置**，而是：

1. **context 太小** → 每次推理被截断 → 用户感觉"模型没在思考" → "GPU 没用上"
2. **OCR 走 GPU 但每张图还要 0.5–2s** → 跟 chat 推理共享 GPU → contention
3. **chat 100% fail** → 用户根本看不到 GPU 是否在帮自己

修 RP-1 之后，用户会**真实感受到** GPU 在用了。

### 4.6 git 状态

```
6ac95d09 (HEAD -> master) feat(ocr-runtime): bundle PaddleOCR daemon as Tauri resource
c5f50eed feat(circuit-breaker): gate v0 popup main_loop behind legacy_popup_loop feature
3113b473 chore: inline memory_layers constants into memory_consolidation/types
```

工作树干净。`legacy_popup_loop` feature 默认 off — main_loop 已熔断，不再背着抢 ollama。

---

## 5. RP 列表

| RP | 名称 | 文件触及 | 估时 | 依赖 |
|---|---|---|---|---|
| RP-1 | recall agent + curator 加 num_ctx 选项（修 chat 100% fail） | `recall_agent/provider.rs` | 1.5h | 无 |
| RP-2 | OCR 启动 grace period（修 MP4 file not found 噪音） | `screen_memory/capture/ocr_runner.rs` 或 `supervisor.rs` | 2h | 无 |
| RP-3 | ffmpeg segment rotation 时序修复（修 force-killing） | `screen_memory/capture/video_recorder.rs` | 3h | 无 |
| RP-4 | Curator 飞轮真闭合 — 实机验证 | 仅日志读取 + 落盘对账 | 1h | RP-1 |
| RP-5 | 验证 + flywheel 同步 + commit | `verification/last_result.json` + `claude-progress.txt` + `feature_list.json` | 1h | RP-1+2+3+4 |

**RP-1 / RP-2 / RP-3 可与彼此并行**（不同文件）。RP-4 / RP-5 必须最后串行。

---

## RP-1: recall agent + curator 加 num_ctx 选项

### 目标

把 `OllamaChatOptions` 加 `num_ctx` 字段，所有调用方设 16384（足够 qwen3-vl:4b 主流场景，6GB VRAM 也撑得住）。

修完后 chat 不再报 `error sending request for url`，Curator reactor 不再静默失败。

### Current Truth

见 §4.1。

### Implementation Shape

#### Step 1: 加字段 + 默认值

修改 `cozmio/src-tauri/src/recall_agent/provider.rs` 第 47-51 行：

```rust
#[derive(Serialize)]
struct OllamaChatOptions {
    temperature: f32,
    top_p: f32,
    num_predict: u32,
    /// Context window override. Without this, ollama defaults to 4096 which is
    /// too small for our system prompt + 7 tool specs + multi-turn history,
    /// causing /api/chat to fail with truncation or transport errors.
    /// 16384 is the sweet spot for qwen3-vl:4b on a 6 GiB VRAM single GPU:
    /// it fits the prompt + ~10 turns of history without OOM.
    num_ctx: u32,
}
```

#### Step 2: 设值

找到 `OllamaChatOptions { ... }` 的构造点（约 line 163-167）：

```rust
options: OllamaChatOptions {
    temperature: 0.2,
    top_p: 0.8,
    num_predict: NUM_PREDICT_DEFAULT, // 或硬编码值
},
```

改为：

```rust
options: OllamaChatOptions {
    temperature: 0.2,
    top_p: 0.8,
    num_predict: NUM_PREDICT_DEFAULT,
    num_ctx: 16384,
},
```

**要点**：硬编码 16384，**不要**加 config.json 字段（避免 schema 改动 / 迁移逻辑），**不要**加 const（一行硬编码就够，注释解释清楚）。

#### Step 3: grep 确认没有遗漏调用点

```powershell
cd D:\C_Projects\Agent\cozmio
Get-ChildItem cozmio/src-tauri/src -Recurse -Include *.rs |
    Select-String -Pattern 'OllamaChatOptions\s*\{' -SimpleMatch:$false
```

**预期**：唯一命中点是 `recall_agent/provider.rs`。如果命中其他文件（说明有第二个调用方），那个调用方也要补 `num_ctx: 16384,`。

`memory_curator` 走的是同一个 `OllamaChatProvider::new_with_source(...)`，由 `provider.rs` 内部统一构造，所以 reactor 端**不用改**。验证：

```powershell
Get-ChildItem cozmio/src-tauri/src/memory_curator -Recurse -Include *.rs |
    Select-String -Pattern 'OllamaChatProvider|chat_with_tools' -SimpleMatch:$false
```

#### Step 4: 单元测试

`cozmio/src-tauri/src/recall_agent/provider.rs` 末尾的 `#[cfg(test)] mod tests` 加：

```rust
#[test]
fn ollama_chat_request_includes_num_ctx() {
    let opts = OllamaChatOptions {
        temperature: 0.2,
        top_p: 0.8,
        num_predict: 1024,
        num_ctx: 16384,
    };
    let json = serde_json::to_value(&opts).expect("serialize");
    assert_eq!(json["num_ctx"], serde_json::json!(16384));
}
```

#### Step 5: 编译验证

```powershell
cd D:\C_Projects\Agent\cozmio\cozmio\src-tauri
cargo check -p cozmio --bin cozmio --message-format=short 2>&1 | Select-Object -Last 5
cargo test -p cozmio --lib --no-run --message-format=short 2>&1 | Select-Object -Last 5
```

两者都 `Finished` 即通过。**不要**跑 `cargo test`（Windows DLL 问题，pre-existing）。

### 完成标志

- [ ] `provider.rs::OllamaChatOptions` 含 `num_ctx: u32` 字段
- [ ] 唯一构造点已设 `num_ctx: 16384`
- [ ] grep 确认无遗漏调用方
- [ ] 新加单元测试 `ollama_chat_request_includes_num_ctx` 编译通过
- [ ] `cargo check` 通过

### 自我审查（A-F）

- A. 改动数量：1 个文件 ~3 行 + 1 个测试函数
- B. 决策已锁：值 16384、字段名 `num_ctx`、不加 config 字段
- C. 不破坏现有：所有现有调用方走唯一构造点，不会漏
- D. 不引入语义字段
- E. 测试覆盖：序列化测试 + cargo check
- F. 用户体验：chat 不再报 error sending request；Curator reactor 不再静默失败

### 失败兜底

如果 16384 在 6GB VRAM 上让 ollama OOM（`/api/ps` 看 size_vram > 5800 MB 持续），降到 8192。绝对不要降到 4096——那等于没修。

---

## RP-2: OCR 启动 grace period

### 目标

修 `[OcrRunner] image resolve failed: MP4 file not found` 这条 warn 在每次 capture 启动后立即喷出来的问题。

不是把 OCR 关了，而是**让 OCR 在 mp4 第一个 segment 写完之前不抢着读**。

### Current Truth

见 §4.2。capture 启动 → 同一秒 OCR 就开始尝试读 → mp4 还没写完 → resolve failed。

实机时序：
```
01:38:29 capture started (mode=mp4)
01:38:29 [WARN] OcrRunner image resolve failed: MP4 file not found
01:38:30 [WARN] OcrRunner image resolve failed: MP4 file not found
... (此后每秒一条 warn)
01:43:30 [WARN] VideoRecorder ffmpeg overran -t budget; force-killing
... (segment rotated; mp4 finally finalized)
```

理论上这一秒应该没有 frame_id 待 OCR——但实机有，说明 frame catalog 写入比 mp4 finalize 早，OCR 拿到 frame_id 就要去找 mp4。

### Implementation Shape

#### Step 1: 定位

```powershell
cd D:\C_Projects\Agent\cozmio\cozmio\src-tauri\src\screen_memory\capture
Get-ChildItem -Recurse -Include *.rs | Select-String -Pattern 'fn run|spawn.*ocr|Self::start_ocr|OcrRunner::new' -SimpleMatch:$false
```

找出 OCR 启动循环的入口。

#### Step 2: 选择实现策略（二选一，子 agent 自选）

**策略 A — segment-aware skip**（推荐）

OCR runner 在尝试读取一个 frame 之前，**先看它属于的 segment 是否已经 finalized**。如果 segment 还在录制中（mp4 还没生成 moov），跳过这个 frame 并 5 秒后重试，**不报 warn，只报 trace**。

具体：在 `ocr_runner.rs` 的 `resolve_image_for_frame()` 之前加一道闸：

```rust
// New helper: check if the segment owning this frame has been finalized.
// A segment is finalized iff its mp4 file exists and is non-empty AND
// its segments table row has an end_ts != NULL.
fn segment_finalized(reader: &Reader, frame: &FrameRow) -> bool {
    // ... 查 segments 表 + 检查 mp4 文件 size > 0
}

// In the OCR run loop:
if !segment_finalized(&reader, &frame) {
    log::trace!(
        "[OcrRunner] segment for frame {} not yet finalized, retry later",
        frame.frame_id
    );
    continue; // skip this frame, try next tick
}
```

**策略 B — startup grace window**（备选）

OCR runner 启动时记一个 `started_at` 时间戳。前 60 秒内遇到 MP4 file not found 不报 warn 只报 trace。60 秒后正常报 warn。

#### Step 3: 实现策略 A 的细节

如果选 A：

1. 在 `ocr_runner.rs` 加 helper（约 30 行）：
   ```rust
   fn segment_finalized_for_frame(
       reader: &Reader,
       frame_id: &FrameId,
       data_root: &Path,
   ) -> bool {
       let Some(seg) = reader.get_segment_by_frame(frame_id) else { return false };
       let Some(end_ts) = seg.end_ts else { return false };
       let Some(mp4_path) = seg.mp4_path else { return false };
       let abs_path = data_root.join(&mp4_path);
       abs_path.exists() && abs_path.metadata().map(|m| m.len() > 1024).unwrap_or(false)
       // 1024 bytes filter: an empty/header-only mp4 won't decode anyway
   }
   ```

2. 主循环（`pub fn run` 或类似）的每次 frame 拉取后加一道 check：
   ```rust
   for frame in frames_to_ocr {
       if !segment_finalized_for_frame(&reader, &frame.frame_id, &data_root) {
           log::trace!(
               "[OcrRunner] segment for frame {} not yet finalized, will retry",
               frame.frame_id
           );
           continue;
       }
       // ... existing OCR logic
   }
   ```

3. **不要**在 frames table 里加新字段、**不要**改 schema、**不要**改 segment_builder。只在 OCR 这一侧加 gate。

4. 单元测试（`ocr_runner.rs` 测试段）：
   ```rust
   #[test]
   fn segment_finalized_returns_false_when_mp4_missing() { /* ... */ }
   #[test]
   fn segment_finalized_returns_true_when_mp4_exists_and_end_ts_set() { /* ... */ }
   #[test]
   fn segment_finalized_returns_false_when_end_ts_is_null() { /* ... */ }
   ```

#### Step 4: 编译验证

```powershell
cd D:\C_Projects\Agent\cozmio\cozmio\src-tauri
cargo check -p cozmio --bin cozmio --message-format=short 2>&1 | Select-Object -Last 5
```

### 完成标志

- [ ] `ocr_runner.rs` 加 `segment_finalized_for_frame` helper
- [ ] 主循环 frame 处理前 gate 判断
- [ ] 3 个新单元测试编译通过
- [ ] `cargo check` 通过
- [ ] **不修改** schema、segment_builder、video_recorder

### 自我审查（A-F）

- A. 改动数量：1 个文件 ~50 行 + 3 个测试
- B. 决策已锁：策略 A vs B，A 优先；mp4 size 阈值 1024 bytes
- C. 不破坏现有：跳过未 finalized segment 不影响最终成功率，只是延迟
- D. 不引入语义字段
- E. 测试覆盖：3 个布尔结果用例
- F. 用户体验：cozmio.log 启动后 60 秒内不再报 MP4 file not found warn

### 失败兜底

如果策略 A 实现起来需要改 reader 接口（如 `get_segment_by_frame` 不存在），改用策略 B（grace window）。grace window 实现简单（一个 `Instant` 字段 + 60 秒比较），但**不要回退到完全删 warn**——那是把症状盖住而不是修。

---

## RP-3: ffmpeg segment rotation 时序修复

### 目标

修 `[VideoRecorder] ffmpeg overran its -t budget; force-killing` 这条每 5 分钟一次的 warn。

ffmpeg 应该在 `-t` 时间到了之后**自己退出**，不是被 cozmio 这边 kill。

### Current Truth

见 §4.3。每 5 分钟一次 force-killing。

### Implementation Shape

#### Step 1: 找 ffmpeg 命令构造点

```powershell
cd D:\C_Projects\Agent\cozmio\cozmio\src-tauri\src\screen_memory\capture
Get-ChildItem video_recorder.rs | Select-String -Pattern 'ffmpeg|-t |Command::new|args\(' -SimpleMatch:$false
```

找出 `start_mp4_recording()` 函数。它会用 `Command::new("ffmpeg").args(&["-t", &segment_duration_str, ...])` 类似形式构造。

#### Step 2: 诊断（不要直接改）

子 agent **必须先报告**以下事实，再决定怎么改：

1. 当前 `-t` 传的是多少秒？（比如 `-t 300`）
2. cozmio 这边的 `tick_mp4` 触发 segment rotation 的判定条件是什么？是按时钟（每 300 秒触发）还是按 frame count？
3. `tick_mp4` 调用 `child.try_wait()` 的间隔是多少？

如果 cozmio tick 间隔 = 300 秒 + ffmpeg `-t 300`，那就会出现：
- 第 300 秒：ffmpeg 还在 finalize 最后一帧（IO/编码 buffer flush 大约需要 1-3 秒）
- 第 300 秒：cozmio tick 到达，看 try_wait()=None，触发 force-kill
- 结果：ffmpeg 没机会写 moov

**修复方向**：cozmio tick 比 ffmpeg `-t` 多等 5-10 秒。

#### Step 3: 修复策略

如果上面诊断成立，最小改动是：

**方案 A**：把 cozmio segment rotation 的触发时机推迟。如果 `-t 300`，cozmio 等 305-310 秒再检查 `try_wait()`。如果 `try_wait()=None` 才打 warn 强 kill（说明 ffmpeg 真的卡住了）。

**方案 B**：把 ffmpeg `-t` 减 5 秒，让它先于 cozmio tick 退出。比如 cozmio segment_duration=300，ffmpeg -t 295。

**方案 A 更稳**（不依赖 ffmpeg 准时退）。子 agent 选 A。

具体改动：找到 cozmio rotation tick 的 sleep / interval 配置点。在 `video_recorder.rs` 或 `supervisor.rs` 加一个 `FFMPEG_GRACE_SECS = 8` 常量，让 cozmio 在 `current_segment.start_ts + segment_duration + FFMPEG_GRACE_SECS` 之后才尝试 rotation。

#### Step 4: 单元测试

```rust
#[test]
fn rotation_waits_for_ffmpeg_grace() {
    // 假设 segment_duration=300, FFMPEG_GRACE_SECS=8
    // start_ts=1000, now=1305 → should NOT rotate yet
    // now=1308 → should rotate
}
```

如果代码结构是 `should_rotate(now: i64, start_ts: i64) -> bool`，直接测这个 pure function。

#### Step 5: 编译 + 静态验证

```powershell
cargo check -p cozmio --bin cozmio --message-format=short 2>&1 | Select-Object -Last 5
```

### 完成标志

- [ ] `video_recorder.rs` 含 `FFMPEG_GRACE_SECS` 常量
- [ ] segment rotation 触发条件改为 `now >= start_ts + segment_duration + FFMPEG_GRACE_SECS`
- [ ] 1 个 pure-function 单元测试
- [ ] cargo check 通过
- [ ] **不改** ffmpeg 命令本身（不动 -t 值）

### 自我审查（A-F）

- A. 改动数量：1 个文件 ~10 行 + 1 个测试
- B. 决策已锁：方案 A，grace=8 秒
- C. 不破坏现有：rotation 晚 8 秒，对录制连续性无影响（segment 之间本来就允许 1-2 秒间隙）
- D. 不引入语义字段
- E. 测试覆盖：pure function 边界测试
- F. 用户体验：cozmio.log 不再每 5 分钟报 force-killing

### 失败兜底

如果诊断发现 cozmio 这边其实没用按时间 rotation，而是按 frame count / 其他条件，那这条 RP **不修代码**，只在最终报告里如实说"ffmpeg overran 是 ffmpeg 自己 -t 没生效，需要单独排查 ffmpeg 命令"。**不要**为了消 warn 而瞎加 grace。

---

## RP-4: Curator 飞轮真闭合 — 实机验证

### 目标

RP-1 修完后，**实机重启桌面端**，观察 Curator 第一次真写出 md 文件。

不写新代码，只观察 + 落盘对账。

### Current Truth

见 §4.4。三次 trigger 0 产出，怀疑是 reactor 调 ollama 失败（同 RP-1 num_ctx 问题）。

### Implementation Shape

#### Step 1: 重启桌面端

**前置**：RP-1 / RP-2 / RP-3 全部完成 + cargo check 通过 + commit 落到本地。

```powershell
# 关掉旧桌面端
Get-Process | Where-Object { $_.ProcessName -match 'cozmio|tauri' } |
    ForEach-Object { Stop-Process -Id $_.Id -Force }

# 起 ollama（如果没跑）
& "$env:LOCALAPPDATA\Programs\Ollama\ollama.exe" serve  # 或 start

# 起桌面端 dev
cd cozmio\src-tauri
npm run tauri dev
```

子 agent **不直接启动桌面端**（用户单卡，跑模型贵）。让用户自己启动，子 agent 监控日志。

#### Step 2: 监控

让桌面端跑 15-30 分钟，期间用户**正常点开聊天面板聊一两句**。子 agent 监控：

```powershell
# 跟随日志
Get-Content $env:LOCALAPPDATA\cozmio\cozmio.log -Tail 50 -Wait
```

**预期看到的事**：
1. `[memory_curator] trigger fired: ...`（一次或多次）
2. `[memory_curator::reactor] starting ReAct loop ...`
3. `[memory_curator::reactor] iteration 1 ...`
4. ... 多个 ReAct 迭代步 ...
5. `[memory_curator::reactor] write_memory ... → memory/lessons/...md` （或类似落盘日志）
6. `memory_curator/consumption.jsonl` 行数增加
7. `%LOCALAPPDATA%\cozmio\memory_curator\` 出现新的 md 文件 OR `%LOCALAPPDATA%\cozmio\memory\` 6 类目录出现新 md

#### Step 3: 落盘对账

```powershell
# 事前
$before_curator = (Get-ChildItem $env:LOCALAPPDATA\cozmio\memory_curator -Recurse -File).Count
$before_memory = (Get-ChildItem $env:LOCALAPPDATA\cozmio\memory -Recurse -File -Filter "*.md").Count

# ... 等 30 分钟 + 用户聊几句 ...

# 事后
$after_curator = (Get-ChildItem $env:LOCALAPPDATA\cozmio\memory_curator -Recurse -File).Count
$after_memory = (Get-ChildItem $env:LOCALAPPDATA\cozmio\memory -Recurse -File -Filter "*.md").Count

Write-Host "Curator dir files: $before_curator → $after_curator"
Write-Host "Memory md files:   $before_memory → $after_memory"
```

**通过条件**：
- `memory_curator/consumption.jsonl` 行数严格增加 ≥ 1（说明 reactor 至少跑了一轮）
- `memory/` 6 类目录至少多一个 md 文件 OR `consumption.jsonl` 最新一行的 `actions` 字段非空（说明 reactor 真做了 write_memory）

如果 `consumption.jsonl` 行数增加但 `actions` 全空（"abstain"）—— 那是 v2 hardening 的 NO-OP GATE 在工作，**不算失败**，写在报告里说明"abstain 比例 X%，未到飞轮闭合证据"。

#### Step 4: 落盘 trace

把以下文件复制到 `verification/screen_memory_mainline_2026-05-25/`：
- `cozmio.log` 整段
- `memory_curator/consumption.jsonl` snapshot
- `memory/` 6 类目录 ls
- nvidia-smi 一次性 snapshot

### 完成标志

- [ ] 桌面端重启后跑了 ≥ 15 分钟
- [ ] cozmio.log 含 reactor 开始 ReAct 的记录（不是只有 trigger fired）
- [ ] `consumption.jsonl` 行数严格增加
- [ ] `memory/` 6 类目录至少多 1 个 md OR 报告里说明 abstain 比例
- [ ] verification 目录落盘 4 件 trace 证据

### 自我审查（A-F）

- A. 改动数量：0 文件代码改动 + 4 件 trace 落盘
- B. 决策已锁：abstain 不算失败、行数增加是闸
- C. 不破坏现有：纯观察
- D. 不引入语义字段
- E. 测试覆盖：人工落盘对账
- F. 用户体验：第一次看到 Curator 真转

### 失败兜底

如果 RP-1 修完后 Curator 仍 0 产出（trigger fired 但无 reactor 日志），那 RP-1 没修对，回头加日志在 reactor 调 ollama 的位置（grep `provider.chat_with_tools` 的调用前/后），看请求/响应。**不要**自己在本 RP 修 reactor 代码 — 那是新一轮独立修复。

---

## RP-5: 验证 + flywheel 同步 + commit

### 目标

RP-1+2+3+4 全部完成后，跑完整验证 + 更新 flywheel + 两次 commit（按改动主题分）。

### Implementation Shape

#### Step 1: 编译双配置

```powershell
cd D:\C_Projects\Agent\cozmio\cozmio\src-tauri

cargo check -p cozmio --bin cozmio --message-format=short 2>&1 | Select-Object -Last 5
cargo check -p cozmio --bin cozmio --features legacy_popup_loop --message-format=short 2>&1 | Select-Object -Last 5
cargo test -p cozmio --lib --no-run --message-format=short 2>&1 | Select-Object -Last 5
```

三个都 `Finished` 即通过。

#### Step 2: 静态扫描

```powershell
cd D:\C_Projects\Agent\cozmio
& verification\scan_curator_trace_writer_isolation.ps1 2>&1 | Select-Object -Last 3
& verification\scan_legacy_triggers.ps1 2>&1 | Select-Object -Last 3
& verification\scan_memory_evidence_refs.ps1 2>&1 | Select-Object -Last 3
```

三个都应该 PASS（本计划没改语义边界 / legacy trigger / md 协议）。

#### Step 3: FORBIDDEN_FIELDS 扫描

```powershell
$forbidden = @(
    'is_oscillating', 'just_arrived', 'last_switch_direction',
    'stuck', 'task_stage', 'user_intent', 'workspace_hint',
    'urgency', 'is_focused', 'auto_remember_model_output'
)
$diffFiles = git diff --name-only HEAD~3..HEAD
foreach ($w in $forbidden) {
    foreach ($f in $diffFiles) {
        if (Test-Path $f) {
            $hits = Select-String -Path $f -Pattern $w -SimpleMatch -ErrorAction SilentlyContinue
            if ($hits) { Write-Error "FORBIDDEN '$w' in $f"; exit 1 }
        }
    }
}
Write-Host "FORBIDDEN_FIELDS scan: PASS"
```

#### Step 4: Scope 出格扫描

允许范围（git diff 路径必须落在以下其一）：
- `cozmio/src-tauri/src/recall_agent/provider.rs`
- `cozmio/src-tauri/src/screen_memory/capture/ocr_runner.rs`
- `cozmio/src-tauri/src/screen_memory/capture/video_recorder.rs`
- `verification/screen_memory_mainline_2026-05-25/...`
- `verification/last_result.json`
- `claude-progress.txt`
- `feature_list.json`

任何**主线模块**（fact_stream / memory_curator 内部 / agent_query_api / model_call_coordinator）的改动 = scope 出格 = **STOP**。

#### Step 5: 落盘 verification/last_result.json

写入：

```json
{
  "eval_name": "screen_memory_mainline_fix_2026-05-25",
  "generated_at": "2026-05-25T<HH:MM>:00+08:00",
  "status": "<pass | partial_pass>",
  "scope": "RP-1 num_ctx + RP-2 OCR grace + RP-3 ffmpeg rotation + RP-4 curator flywheel observation",
  "rp_summary": {
    "rp_1_num_ctx": "<PASS / FAIL>",
    "rp_2_ocr_grace": "<PASS / FAIL>",
    "rp_3_ffmpeg_rotation": "<PASS / FAIL>",
    "rp_4_curator_flywheel": "<PASS / abstain_only / FAIL>",
    "rp_5_verification": "<PASS / FAIL>"
  },
  "files_touched": [
    "cozmio/src-tauri/src/recall_agent/provider.rs",
    "cozmio/src-tauri/src/screen_memory/capture/ocr_runner.rs",
    "cozmio/src-tauri/src/screen_memory/capture/video_recorder.rs"
  ],
  "real_data_evidence": {
    "consumption_jsonl_lines_before": <N>,
    "consumption_jsonl_lines_after": <M>,
    "memory_md_files_before": <X>,
    "memory_md_files_after": <Y>,
    "ggml_assert_after_fix": "<count_of_GGML_ASSERT_in_log>",
    "mp4_not_found_warns_after_fix": "<count>",
    "ffmpeg_overran_warns_after_fix": "<count>"
  },
  "next_session_handoff": "<一段话写下一会话该做什么>"
}
```

#### Step 6: 更新 flywheel 文件

`feature_list.json` 加：

```json
{
  "id": "SCREEN-MEMORY-MAINLINE-FIX-2026-05-25",
  "title": "屏幕记忆主线 4 件修复（num_ctx + OCR grace + ffmpeg rotation + curator flywheel）",
  "type": "model_output_validated + traditional_software",
  "status": "<pass | partial_pass>",
  "verification_script": "see verification/last_result.json",
  "last_verification": { "status": "...", "timestamp": "2026-05-25", "summary": "..." },
  "notes": "..."
}
```

`claude-progress.txt` Current focus 加一段：

```
- 屏幕记忆主线 4 件修复 <STATUS> (2026-05-25):
  RP-1 OllamaChatOptions 加 num_ctx=16384，chat 不再 error sending request；
  RP-2 OCR grace（segment-aware skip），不再每秒 MP4 not found warn；
  RP-3 ffmpeg rotation 加 8s grace，每 5 分钟 force-killing 修复；
  RP-4 重启桌面端后观察 Curator 飞轮：consumption.jsonl 行数 X→Y，memory md A→B。
  下一步：<下一步焦点>。
```

#### Step 7: 两次 commit

按改动主题分：

```powershell
# Commit 1：RP-1 num_ctx
git add cozmio/src-tauri/src/recall_agent/provider.rs
git commit -m "fix(recall-agent): set num_ctx=16384 to prevent ollama context truncation`n`nWithout num_ctx in OllamaChatOptions, ollama defaults to context_length=4096`nwhich is too small for our system prompt + 7 tool specs + multi-turn`nhistory. /api/chat returns 'error sending request for url' (transport`ndrops mid-stream when ollama truncates beyond its KV cache).`n`n16384 fits qwen3-vl:4b on 6GB VRAM single GPU with ~10 turns of history.`nIf VRAM OOM (size_vram > 5800), fall back to 8192."

# Commit 2：RP-2 + RP-3 + flywheel metadata
git add cozmio/src-tauri/src/screen_memory/capture/ocr_runner.rs \
        cozmio/src-tauri/src/screen_memory/capture/video_recorder.rs \
        verification/last_result.json verification/screen_memory_mainline_2026-05-25/ \
        claude-progress.txt feature_list.json

git commit -m "fix(screen-memory): OCR segment grace + ffmpeg rotation grace`n`nRP-2 ocr_runner: segment-aware skip — frame's segment must be finalized`n(end_ts != NULL AND mp4 size > 1024 bytes) before OCR attempts to read.`nWas: OCR fired on every frame_id immediately after capture started,`nbefore mp4 was even written.`n`nRP-3 video_recorder: rotation tick waits FFMPEG_GRACE_SECS (8s) past`nthe segment_duration before checking child.try_wait. ffmpeg's -t flag`nneeds 1-3s after the budget to flush moov; the previous tick fired`nright on the boundary and force-killed every 5 minutes.`n`nVerified: cargo check default + --features legacy_popup_loop both pass;`n3 ps1 scans pass; no FORBIDDEN_FIELDS; runtime trace in`nverification/screen_memory_mainline_2026-05-25/ shows X mp4_not_found`nwarns in 30 minutes (was Y/sec)."
```

不 push，等用户审。

### 完成标志

- [ ] 三次 cargo check 通过
- [ ] 三个 ps1 scan 通过
- [ ] FORBIDDEN_FIELDS 扫描通过
- [ ] Scope 扫描通过
- [ ] verification/last_result.json 写入
- [ ] feature_list.json + claude-progress.txt 更新
- [ ] 两次 commit 落本地

### 自我审查（A-F）

- A. 改动数量：3 个 metadata 文件 + 2 个 git commit
- B. 决策已锁：commit 拆分按主题 + 不 push
- C. 不破坏现有：纯收尾
- D. 不引入语义字段
- E. 测试覆盖：cargo check ×2 + ps1 ×3 + scope/forbidden 扫描
- F. 用户体验：拿到一份完整 verification 凭证

---

## 6. 落地顺序

```
RP-1 (num_ctx)        ─┐
RP-2 (OCR grace)      ─┤── 三个并行
RP-3 (ffmpeg grace)   ─┘
                          ↓
                      RP-4 (实机观察 — 串行，依赖 RP-1)
                          ↓
                      RP-5 (验证 + commit)
```

执行者用 `subagent-driven-development` skill：
- **3 个并行子 agent**：RP-1 / RP-2 / RP-3
- **1 个串行子 agent**：RP-4（仅观察 + 落盘）
- **1 个串行子 agent**：RP-5

---

## 7. Risk → Detection 映射

| 风险 | 何时暴露 | Detection |
|---|---|---|
| RP-1 16384 让 6GB VRAM OOM | 启动后 ollama OOM kill 或日志报 GGML_ASSERT | RP-1 失败兜底降到 8192 |
| RP-2 strategy A 改 reader 接口太大 | 编译报 `get_segment_by_frame` 不存在 | 切到 strategy B（grace window） |
| RP-3 诊断发现 ffmpeg 不是按 -t 退 | grep 找不到 -t 命令构造点或 ffmpeg 命令是其他形态 | RP-3 不修代码，仅报告 |
| RP-4 Curator 仍 0 产出 | consumption.jsonl 行数没增加 OR reactor 日志全无 | 不在本计划修，把日志贴到下一会话 |
| RP-5 cargo test 因 Windows DLL pre-existing 问题 fail | cargo test 报 STATUS_ENTRYPOINT_NOT_FOUND | 用 cargo test --no-run 替代（确认编译通过即可） |
| Scope 出格 | git diff 路径不在白名单 | RP-5 Step 4 扫描 |
| AGENTS.md 改动 ≥ 2 点没同步 | 本计划改的 3 个文件都不在四层栈说明里改类别 | 不需要更新 AGENTS.md（纯 bug fix，不改语义边界 / 模块层归属 / 维护规则） |

---

## 8. 口子词扫描清单

```powershell
cd D:\C_Projects\Agent\cozmio
$forbidden = @(
    'is_oscillating', 'just_arrived', 'last_switch_direction',
    'stuck', 'task_stage', 'user_intent', 'workspace_hint',
    'urgency', 'is_focused', 'auto_remember_model_output'
)
$diffFiles = git diff --name-only HEAD~3..HEAD
foreach ($w in $forbidden) {
    foreach ($f in $diffFiles) {
        if (Test-Path $f) {
            $hits = Select-String -Path $f -Pattern $w -SimpleMatch -ErrorAction SilentlyContinue
            if ($hits) { Write-Error "FORBIDDEN '$w' in $f"; exit 1 }
        }
    }
}

# Scope 出格保护
foreach ($f in $diffFiles) {
    $allowed = (
        $f -match '^(cozmio/src-tauri/src/recall_agent/provider\.rs' +
        '|cozmio/src-tauri/src/screen_memory/capture/(ocr_runner|video_recorder)\.rs' +
        '|verification/(screen_memory_mainline_2026-05-25/|last_result\.json)' +
        '|claude-progress\.txt' +
        '|feature_list\.json)$'
    )
    if (-not $allowed) {
        Write-Error "OUT OF SCOPE: $f"
        exit 1
    }
}
```

---

## 9. 自我审查（计划层面 A-F）

- A. **每个 RP 可独立交付**：✅ RP-1/2/3 并行；RP-4 仅观察依赖 RP-1；RP-5 串行
- B. **没给执行者留决策熵**：每步给死命令 + 字段名 / 值 / 测试命名都锁
- C. **可并行**：3 并行 + 2 串行
- D. **不改 spec 既有概念**：屏幕记忆 spec / curator spec / recall spec 都不动
- E. **挂得上 flywheel**：RP-5 更新所有 metadata 文件
- F. **整体闭环**：RP-1 修 chat → RP-4 验证 Curator 飞轮真闭合 = 主线"5 件未完成"中的第 3、4 件 done

---

## 10. Done Criteria（全部满足才算完）

- [ ] RP-1: provider.rs 加 `num_ctx: 16384` + 1 单元测试
- [ ] RP-2: ocr_runner.rs 加 segment_finalized gate + 3 单元测试
- [ ] RP-3: video_recorder.rs 加 FFMPEG_GRACE_SECS=8 + 1 pure-function 测试
- [ ] RP-4: 实机重启后 consumption.jsonl 行数严格增加 + verification 目录落盘 4 件 trace
- [ ] RP-5: 三次 cargo check + 三个 ps1 scan + FORBIDDEN/Scope 扫描全 PASS + 两次 commit + flywheel 三件套更新
- [ ] AGENTS.md **不需要**更新（本计划仅 bug fix，不改语义边界 / 四层栈结构 / 维护规则；3 个改动点都属同一主题"屏幕记忆主线收尾"）

---

## 11. Out of Scope（明确不做的事）

- 不做 v0 popup 链路完整 archive（死代码处置 Step 2，不在本次范围）
- 不做 M 类决策卡片（死代码处置 Step 5）
- 不替换 PaddleOCR（OCR backend 替换是另一条线）
- 不引入 DeepEval / Promptfoo / MemoryAgentBench（评测体系统一是另一条线）
- 不改 recall agent system prompt 主文案
- 不改 6 类 md 协议
- 不改 cozmio.db schema
- 不动 fact_stream / window_monitor
- 不动 main_loop.rs（已 cfg-gate 不 spawn）
- 不动 model_call_coordinator
- 不写新 spec / design 文档
- 不引入新依赖（不加 Cargo.toml）
- 不做 GPU 模型量化 / batch / streaming 优化（这次只解决 num_ctx 一个性能阻塞）
- 不部署到 cozmio.net

---

## 12. Glossary

- **num_ctx**: ollama `/api/chat` options 字段，覆盖该请求的 context 窗口大小（默认 4096）
- **legacy_popup_loop feature**: 2026-05-25 加的 cargo feature，默认 OFF 熔断 v0 main_loop spawn
- **segment_finalized**: OCR 端的 gate 判定，要求 segment.end_ts != NULL AND mp4 file size > 1024 bytes
- **FFMPEG_GRACE_SECS**: 视频录制 segment rotation tick 比 ffmpeg `-t` budget 多等的秒数（8s）
- **abstain_only**: Curator 飞轮触发但 reactor 全部 abstain 不写 md，由 v2 NO-OP GATE 决定，不算失败
- **scope 出格**: git diff 命中本计划白名单之外的文件 → 立即 STOP

---

## 13. Tier 锁定

本计划是 **Tier 2（锁定计划）**。

理由：
- 多文件改动（3 个生产 .rs）
- 影响 ollama 调用契约（num_ctx）
- 时序逻辑改动（OCR grace + ffmpeg rotation）
- 实机验证 + flywheel 落盘
- 跨主题 commit 拆分

不允许跳过任何 RP。

---

## 14. 衔接

本计划锁定后：

- 执行者用 `subagent-driven-development` skill：
  - **3 个并行子 agent**：RP-1 / RP-2 / RP-3
  - **1 个串行子 agent**：RP-4（仅观察）
  - **1 个串行子 agent**：RP-5（验证 + commit）
- 每个 RP 完工时用 `verification-before-completion` skill 跑各自 Done Criteria
- RP-5 完成后用户审 git diff，审过再 push

**对其他 in-flight 工作的影响**：
- 死代码处置 Step 2/3/4/5 不阻塞（本计划不动那 14 个 A 类模块）
- M 类决策卡片不阻塞（本计划不碰 M 类）
- v0 popup 熔断已落地（c5f50eed），本计划假设它已 off

**RP-4 落盘后**：
如果 Curator 飞轮真闭合（memory/ 6 类目录开始有真实 md），下一会话可以做"屏幕记忆主线 5 件中的最后 1 件" — info_retention bench 重跑。

如果 Curator 仍 0 产出（trigger fired 但无 reactor 日志），下一会话焦点是 reactor 调 ollama 的失败诊断（grep `provider.chat_with_tools` 调用前后日志）。
