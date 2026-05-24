# Cozmio 屏幕记忆 — 端到端验证任务清单

Date: 2026-05-23
Owner: 接手者（不是 Spec 作者）
Status: Ready to execute
Time budget: 1.5–2 hours wall clock（含等待）

---

## 0. 这个文档是什么

把"屏幕记忆能不能用"这个主线问题打到一个**可执行任务列表**：你按顺序跑、收集证据、得出"PASS / 修哪个 / 报告什么"。

**不要再写新计划、不要再开第二条测试线**。计划已经锁好——本文档就是计划。

---

## 1. 主线问题（不要忘）

> Cozmio 想做"屏幕黑匣子"——用户问"我刚才看了什么"，agent 用屏幕证据回答。
> 现在的问题：4 个采集子系统（video / OCR / segment / window-meta）写好了，但只有 video 真在跑；其他三个修完接进去后还没在真机器上跑过。
> 这一轮要回答的唯一问题：**这三个新接进去的子系统，在真机器上跑 5–30 分钟后，screen_memory.db 里 segments / window_events / ocr_text 三张表是不是都开始有数据了**。

**不要扩范围**。不要修 prompt、不要换模型、不要改 bench 维度、不要重新跑 bench compare——只验证数据采集层活了没。

---

## 2. 当前确定的事实（你不需要重新验证）

来自上一轮证据：

- supervisor 已重写：`screen_memory/capture/supervisor.rs` 现在 own VideoRecorder + SegmentBuilder + OcrRunner + WindowMetaLinker，每秒 tick 驱动全部 4 个子系统
- main.rs 已改：传 `sm_data_dir` + `sm_paths.db_path` 进 supervisor
- `cargo build -p cozmio --bin cozmio`：通过
- `cargo test -p cozmio screen_memory::capture`：29 测试 PASS
- ffmpeg + `-f mp4` 已修：`videos/<date>/*.mp4` 真在落盘
- fact_stream client 已修 `.no_proxy()`：本地 502 已消失

**当前桌面端进程跑的还是旧二进制**——必须重启才能让新 supervisor 生效。

---

## 3. 任务列表

### Task 0 — 前置环境检查（5 min）

**目标**：确认 ollama / git / cozmio 进程状态符合开始要求。

跑：

```powershell
# 1. ollama serve 必须在跑
try { (Invoke-WebRequest -Uri "http://127.0.0.1:11434/api/tags" -TimeoutSec 3 -UseBasicParsing).StatusCode } catch { Write-Output "FAIL ollama: $($_.Exception.Message)" }

# 2. 当前 cozmio 是否在跑（现在还在 = 旧二进制 = 必须杀）
Get-Process | Where-Object { $_.Name -like "cozmio" } | Select-Object Name, Id, StartTime
```

**期望**：
- ollama: `200`
- 至多看到 `ollama app`（托盘 GUI），**不能**看到 `cozmio.exe`

**如果不符合**：
- ollama 不通 → 先跑 `& "C:\Users\29913\AppData\Local\Programs\Ollama\ollama.exe" serve`（用 background process 启动，不要前台阻塞）
- cozmio 还在跑 → `Stop-Process -Name cozmio -Force`

### Task 1 — 重新构建 + 启动桌面端（5–8 min）

**目标**：让带新 supervisor 的二进制真正跑起来。

```powershell
cd D:\C_Projects\Agent\cozmio\cozmio\src-tauri
# 不开 webview 就足够测后端：用 cargo build 后直接跑 cozmio.exe，让屏幕采集进程跑起来
# 但因为 cozmio 是 Tauri 应用，cargo run 会把窗口也起来。两个选择：
#   选 A（推荐）：用 npx tauri dev — 跟用户日常一样，让前端也起来
#   选 B：cargo run --bin cozmio — 同等效果，但 webview 会试图加载 dev server，控制台会刷红
```

走选 A：

```powershell
cd D:\C_Projects\Agent\cozmio\cozmio\src-tauri
# 用 background process 启动，因为这是长跑应用
# (按你 IDE/CLI 的实际语法启动 background process)
npx tauri dev
```

**期望**（在启动后约 30 秒内的 stderr/log 里看到）：
- `Screen memory schema initialized at "C:\\Users\\29913\\AppData\\Local\\cozmio\\screen_memory\\screen_memory.db"`
- `Screen memory capture started (mode=mp4)` 或 `mode=jpeg_sequence`
- `[memory_curator] trigger loop started`
- 不应再看到：`Failed to rename` / `502 Bad Gateway` / `error sending request for url ... /api/generate`

### Task 2 — 等数据落库（30 min wall clock，纯等待）

**目标**：让 supervisor 跑够时间，让所有 4 类落库都至少触发一次。

时间线（首次 tick 后）：

| 子系统 | 第一次落库时刻 |
|---|---|
| frames | 第 1 秒（每 tick） |
| segments | 至少需要 60 秒（process 切换）或 60 秒后心跳触发段切分 |
| window_events | 至少需要 10 秒（首次 window_meta_linker 导入） |
| ocr_text | 至少需要 5 秒（首次 OCR drain）+ paddleocr 真能跑出结果 |

**实际让它跑 30 分钟**，因为：
- 你需要切几次窗口（让 segment_builder 真切段）
- OCR 需要时间产出 enough rows
- 期间桌面端正常用，让 fact_stream 真有 snapshot 写入

**这 30 分钟你需要做的**（重要）：
- 切几次窗口：浏览器 → IDE → Notion → 浏览器（让 process_name 变化触发段切分）
- 让屏幕上有可识别的中文/英文文本（让 OCR 有内容可识别）
- 别停下来：屏幕不要长期黑屏或锁屏（fact_stream 心跳会停）

### Task 3 — 验证数据层完整性（5 min）

**目标**：用 capture-probe 跑 5 维探针，一条命令确认数据采集层活了。

```powershell
cd D:\C_Projects\Agent\cozmio\cozmio\src-tauri
cargo run --release --bin cozmio-eval -- capture-probe --secs 90 --out verification\probes\capture_probe_report.json
```

**5 个维度**：

| 维度 | PASS 条件 | SKIP/FAIL 含义 |
|---|---|---|
| frames_growing | delta.frames ≥ floor(secs/2) | 视频采集没在跑 |
| segments_writing | delta.segments ≥ 1 | segment_builder 没在切段 |
| window_events_writing | delta ≥ 1 或 SKIP | headless 模式下预期 SKIP |
| ocr_progress | done ≥ 1 或 ocr_text ≥ 1 | PaddleOCR 没装→SKIP；daemon 慢→WARN |
| mp4_decodable | ffprobe 解码成功 | ffmpeg 没优雅退出→FAIL |

**期望**：overall = PASS（4 PASS + 1 SKIP for window_events/ocr_progress）

**保存输出**：JSON 自动写入 `--out` 路径。

### Task 4 — 如果 Task 3 任意一个维度 FAIL，按下表诊断

| 哪个维度 FAIL | 看哪 |
|---|---|
| frames_growing | `cozmio.log` 找 `ffmpeg` 启动错或 `Screenshot capture failed` |
| segments_writing | `cozmio.log` 找 `segment_builder` 任何 error；可能 `latest_window_meta` 一直返回 `(None, None)` |
| window_events_writing | 应该是 SKIP（headless 模式）；如果是 FAIL 说明阈值 reverted |
| ocr_progress | 让 OCR daemon 在前台跑：`& "D:\app\Anaconda\python.exe" cozmio\scripts\paddle_ocr_daemon.py` 看是否 READY |
| mp4_decodable | 看 `graceful_shutdown` 日志是否触发；`videos/<date>/` 看 .mp4 vs .mp4.tmp 比例 |

**不要直接改代码**——把发现的根因填到下面 §5 报告里，让计划制定者看到证据再决定下一步。

### Task 5 — 不管 PASS / FAIL 都要做：把这次的桌面端关掉，跑 bench

**目的**：bench 用真数据跑一次（首次有数据情况下的基线）。

```powershell
# 1. 关桌面端（agent_query_api 端口要让给 cozmio-eval）
Stop-Process -Name cozmio -Force
Start-Sleep -Seconds 3

# 2. 跑 bench（这次 ocr_accuracy 维度有真实数据可探）
cd D:\C_Projects\Agent\cozmio\cozmio\src-tauri
cargo run --release --bin cozmio-eval -- bench
```

**等约 25–30 分钟**。bench 完成后会自动落盘到 `verification\bench_runs\<UTC-ts>\`。

**预期**：跟上一轮（2026-05-23T10-31-06Z）相比，至少这两件应该改善：
- `evidence_grounding`：上次 0/4 PASS；本次如果 list_segments 真返回非空数组，模型应该能引用。**但如果模型仍不写 [frame_id:]**，那就是 prompt 或 reactor.extract_evidence_refs 的事，不是数据的事——这是后续要调的。
- `info_retention`：上次 SKIP；本次应该有数据 → PASS

`tool_call_correctness` / `time_anchor` / `abstain_correctness` / `tool_failure` / `trace_integrity` / `ocr_accuracy` 是不是变好不重要——本任务的目的是**证明数据采集层活了**，不是优化模型行为。

### Task 6 — Compare（5 min）

```powershell
# 找上次和这次的 run 目录
$runs = Get-ChildItem D:\C_Projects\Agent\cozmio\verification\bench_runs -Directory | Sort-Object Name
$prev = $runs[-2].FullName
$curr = $runs[-1].FullName

cargo run --release --bin cozmio-eval -- compare $prev $curr | Out-File "verification\bench_runs\compare_$($runs[-1].Name).md" -Encoding UTF8
```

**保留输出**到 `verification\bench_runs\compare_<curr-ts>.md`。

---

## 4. Done Criteria（这个任务什么时候算完）

**全部满足才算完**：

- [ ] Task 3 capture-probe 输出已落盘到 `verification\probes\capture_probe_report.json`，overall = PASS
- [ ] Task 5 bench 报告已生成在 `verification\bench_runs\<ts>\report.md`
- [ ] Task 6 compare 输出已落盘到 `verification\bench_runs\compare_<ts>.md`
- [ ] 下面 §5 报告已填好

---

## 5. 报告模板（必填）

把下面这段填好提交回来：

```
# Cozmio 屏幕记忆端到端验证报告

执行时间: <YYYY-MM-DD HH:MM ~ HH:MM>
执行人: <name / agent id>

## 任务 3 — 数据落库验证

frames:            <count>
segments:          <count>
window_events:     <count>
ocr_text:          <count>
frames_ocr_done:   <count>
frames_ocr_failed: <count>
frames_ocr_pending:<count>

OVERALL: <PASS / FAIL>

如果 FAIL，根因（基于 §4 决策表）:
- <表名>: <一句话原因 + cozmio.log 关键 log 行号或时间戳>

## 任务 5 — Bench 跑分

run dir: <verification/bench_runs/...>
overall_pass_rate: <%>
completion_rate: <%>
latency_p50_ms: <ms>
latency_p95_ms: <ms>

dimensions:
  tool_call_correctness:  <PASS/WARN/FAIL>  <pass_count>/<total>  mean=<value>
  evidence_grounding:     <PASS/WARN/FAIL>  ...
  time_anchor:            ...
  abstain_correctness:    ...
  tool_failure:           ...
  trace_integrity:        ...
  ocr_accuracy:           ...
  info_retention:         <PASS/WARN/FAIL/SKIP>  snapshots=<n>  max_gap=<s>s

## 任务 6 — Compare vs 上次跑

vs run: <prev run dir>
overall_pass_rate delta: <+x.x%>
关键变化:
  - <dimension>: <prev status> → <curr status> (Δpass=<+n>, Δfail=<+m>)

## 个人结论（一句话）

屏幕记忆数据采集层 是 / 否 已活；下一步建议: <最多两句话>
```

---

## 6. 严格不要做的事

- **不要修代码**（包括 prompt、bench、cozmio-eval、recall_agent）
- **不要重写 supervisor**——上一轮已经验证通过
- **不要换模型**——qwen3-vl:4b 慢但够用
- **不要扩 case 套件**——bench suite 已经够 6 个 case
- **不要写新 plan/spec/skill**——本文档就是任务列表，跑完按 §5 报告即可

如果你发现真问题（比如某子系统 panic、某文件被锁、某 dependency 缺失），停下来报告——不要试图自己修。

---

## 7. 失败兜底

- ollama 起不来 → §0.task0 的 ollama serve 启动方法
- npx tauri dev 失败 → 检查 `D:\C_Projects\Agent\cozmio\cozmio\src-tauri\package.json` 里的脚本，或者退而求其次用 `cargo run --bin cozmio`
- paddleocr 没装 → frames.ocr_status 会全是 'failed'（不是 'pending'）；这是已知降级路径，§4 决策表能区分
- 桌面端启动后 cozmio.log 一片红 → 把 cozmio.log 末 200 行附在 §5 报告里，让计划制定者看

---

## 8. Glossary

- **supervisor**: `screen_memory/capture/supervisor.rs` 的 `CaptureSupervisor`，每秒 tick 驱动 4 个采集子系统
- **fact_stream**: 1 Hz 窗口元数据流（窗口标题/进程/时间戳），写到 `~/.cozmio/fact_stream/<date>/snapshots.jsonl`
- **screen_memory.db**: SQLite，含 frames/segments/window_events/ocr_text 4 张关键表
- **bench**: `cargo run --bin cozmio-eval -- bench`，跑 8 维 report card 的唯一指定测试
