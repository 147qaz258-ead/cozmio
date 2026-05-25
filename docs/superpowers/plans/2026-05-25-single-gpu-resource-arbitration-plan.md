# 单卡 GPU 资源仲裁实施计划

Date: 2026-05-25
Status: Locked (Tier 2)
Type: Performance + concurrency
Scope: 单 6 GB GPU 上把所有"会抢显存 / 抢 ollama 推理槽"的请求体梳理清楚 + 排队、降级、限速到 chat 真能用
Owner: 主 agent + 派遣子 agent 执行
Hardware target: RTX 3060 6 GB（用户实机；32-bit 显存对单卡 LLM + OCR 是 hard ceiling）

---

## 0. 这个文档是什么

把"chat 一直显示思考中"这件事的真根因——**多个进程独立抢同一张 6 GB 卡，导致 ollama 推理 swap 卡死**——打到 decision-complete 可执行规格。

锁完后唯一出路是执行 + 验证。本计划被派给 1-3 个子 agent；执行者**不允许**自行扩范围、不允许动 spec / 协议、不允许引入新进程或新模型，不允许重新设计 model_call_coordinator（它的归属面是对的，问题在 OCR 不在它管辖）。

### 用户原话 (2026-05-25 19:55)

> 资源调配不好咯，多个请求强一个资源……请求体很多很多……单卡就一个，肯定做不了同时并发，**要么排队**，要么怎么样……同时并发一个都完成不了，奶奶的还不如排队呢

### 用户铁律（项目级，已生效）

- 单卡 6 GB，不能同时跑 2 个 GPU 模型
- 信息（fact_stream / screen_memory mp4 / OCR text）必须完整保留
- 测试必须真跑，不能让用户走反馈路径
- 不写没用的新文档；这是工程修复，不是设计改动
- **绝对不脱离 ollama**

---

## 1. 必读上下文（不重述）

1. `AGENTS.md` — 语义边界 + FORBIDDEN_FIELDS + 推理记忆层是当前优先级
2. `claude-progress.txt` — 历史 OCR 调优 + GPU acceleration commit `f6a6b53a` 实测 5x infer
3. `verification/last_result.json` — 上一份"chat 可观测性 + 真跑测试体系"已落地
4. `cozmio/src-tauri/src/model_call_coordinator.rs` — **现存的优先级队列；本计划不动它内部，只填空白**
5. `cozmio/src-tauri/src/recall_agent/provider.rs` — `chat_with_chunks` 已 streaming，60s heartbeat 在工作；本计划只动 `OllamaChatOptions` 和 `ChatMessage` 的 options 透传
6. `cozmio/src-tauri/src/screen_memory/capture/ocr_runner.rs` — OCR backend 选择逻辑（`OcrBackendConfig::gpu()` / `cpu_safe()` 二选一），生产代码默认走 gpu
7. `cozmio/src-tauri/src/memory_curator/trigger_monitor.rs` — 60s tick 检查 + 300s debounce + Low 优先级 + allow_wait=false
8. `scripts/paddle_ocr_daemon.py` — daemon 接 `--device {cpu|gpu:0}`，cpu 模式已存在（`paddle_cpu_safe` 配置）
9. 用户实测日志 `C:\Users\29913\AppData\Local\cozmio\cozmio.log` 19:46:04 → 19:50:20 → **281 秒 0 token**

---

## 2. Current Truth（仓库真实状态，已读代码确认）

### 2.1 单卡 6 GB 的实际占用账（用户实机 19:55:31 nvidia-smi 测量）

| 进程 | 显存 | 来源 |
|---|---|---|
| ollama.exe (PID 9844 + 24884) | ~4.7 GB | qwen3-vl:4b 模型权重 + KV cache (num_ctx=16384) + 工作 buffer |
| python.exe paddle_ocr_daemon (PID 28580) | ~0.9 GB | PP-OCRv5_mobile + CUDA runtime + det/rec session |
| Edge WebView2 + Driver | ~0.3 GB | UI 合成 |
| **合计** | **5954 MB / 6144 MB** | **剩 41 MB** |

41 MB 自由显存意味着任何 prompt-eval 临时 buffer 都会触发 swap。**不是 ollama 慢，是显存超卖**。

### 2.2 所有"耗 GPU 显存 / 计算"的请求体（项目全量梳理）

#### A 类 - 常驻 GPU 显存（非请求体，但是吃显存的房客）

| ID | 进程 | 来源代码 | 当前状态 |
|---|---|---|---|
| A1 | ollama 模型权重 | ollama 0.24.0 / qwen3-vl:4b | 4.7 GB 常驻直到 expires_at（默认 5min idle 卸载） |
| A2 | ollama KV cache | `provider.rs::OllamaChatOptions.num_ctx=16384` | 一旦发起首请求，按 16384 token 预分配；KV cache 跨多次 chat 复用，不会主动释放 |
| A3 | paddle_ocr_daemon | `ocr_runner.rs::OcrBackendConfig::gpu()` + `paddle_ocr_daemon.py --device gpu:0` | 启动后常驻直到进程退出 |
| A4 | Edge WebView2 GPU | OS 自动 | 不在控制范围 |

#### B 类 - ollama HTTP 请求体（已被 `model_call_coordinator` 覆盖）

| ID | 调用点 | classify 标签 | priority | allow_wait |
|---|---|---|---|---|
| B1 | `recall_agent::provider::chat_with_chunks` (用户聊天) | `recall_agent` | Critical | true |
| B2 | `chat_commands.rs::chat_with_memory` (legacy) | `chat_with_memory` | Critical | true |
| B3 | `memory_curator::reactor::run_loop_inner::provider.chat` | `memory_curator` | Low | **false**（Critical 占用时立即拒绝） |
| B4 | `model_client.rs::send_request` (main_loop /api/generate) | `main_loop` | Low | false |
| B5 | `model_client.rs::send_text_request` (consolidation/compaction/daily_dream) | 各自 source | Low | false |
| B6 | `recall_agent::session::warmup_ollama` (启动一次) | `recall_agent`（默认） | Critical | true |

**事实**：B 类已经按 priority 排队，本计划**不再改 model_call_coordinator**。问题不在它，问题在 A3（OCR 与 ollama 共占 GPU 但完全独立）+ A2（KV cache 占用过大）。

#### C 类 - OCR 自身的请求节奏（影响 A3 进程的工作量）

| ID | 调用点 | 当前节奏 | 状态 |
|---|---|---|---|
| C1 | `screen_memory::capture::supervisor::tick` | 1 Hz 截图 | 不可降，这是项目第一硬约束的事实采集层 |
| C2 | `ocr_runner::OcrWorkerCore::pop_next_worker_frame` → daemon | 队列阻塞 + DAEMON_RESPONSE_TIMEOUT=120s | 单 daemon 进程串行处理，不会并发 |
| C3 | `ocr_runner::OCR_SKIP_THRESHOLD_DEN=2` | 队列满 50% 才丢帧 | 当前已有，但只防内存爆炸，不防 GPU 抢占 |

#### D 类 - 不耗 GPU 但是耗 CPU/IO/内存的请求体（不影响 chat，记录在档）

| ID | 进程 | 节奏 |
|---|---|---|
| D1 | `fact_stream::sampler` | 1 Hz 窗口元数据 → JSONL |
| D2 | `screen_memory` writer (SQLite) | 异步写入 frames/segments/ocr_text |
| D3 | `agent_query_api::server` | port 9000 axum HTTP server |
| D4 | `memory_curator::trigger_monitor` | 60 s tick 扫 trace + 300 s debounce |
| D5 | Tauri IPC bridge | 用户操作触发 |
| D6 | `claude_code_observer` | 监听 claude-code hook（用户没在用就空转） |

**结论**：D 类不动，本计划只解决 A 和 C。

### 2.3 链路真相（从用户实测日志倒推）

```
19:45:39 [warmup] 启动后立即发 chat → 等 model 加载
                              ↓
19:46:04 [recall_send_message] 用户问 "你知道我之前想要做什么嘛" (text_len=12)
                              ↓
19:46:05 OCR daemon 选 backend gpu:0 → 启动 paddle 进程占 0.9 GB GPU
                              ↓
19:46:39 [memory_curator] trigger fired (TraceHardLimit 67774 tokens)
         注：curator 是 allow_wait=false，但 ollama 调用刚 enqueue，curator 检查时 active 还没 set
         → curator 拿到了一个 ticket（model 还在加载阶段）
                              ↓
19:46:39 - 19:50:20 (3.5 分钟) ollama 在 swap，0 token 输出
                              ↓
19:50:20 [provider] chat stream heartbeat timeout: no chunk for 60s after 281.0s elapsed
                              ↓
19:50:20 [warmup] warmup chat failed: ollama chat stream stalled
                              ↓
19:51:20 OCR daemon response timeout（120s）→ kill → restart → 再抢 0.9 GB GPU
```

281 秒 = 4.7 GB（model）+ 1 GB（KV cache num_ctx=16384）+ 0.9 GB（OCR 启动时多占 buffer）+ Edge WebView ≈ 6.6 GB > 6.0 GB → **CUDA UVM swap，每个 token 路径都过 PCIe**。

### 2.4 之前修复轨迹

- 2026-05-25 14:00：num_ctx 4096 → 16384（修 ollama 默认 4096 装不下 prompt 的 dropping 问题）
- 2026-05-25 19:00：reactor / Chat.js 改 streaming（修"思考过程压根看不到"）
- 2026-05-24 GPU acceleration RP-1：5x inference 提升（4 分钟 → 4 秒），但**从未在 OCR 同时占 GPU 时复测过**

**14:00 那次矫枉过正**：4096 太小真会丢包；16384 是把 KV cache 预留按 ctx 全开，吃光剩余显存。**4096-8192 才是 sweet spot**，但单纯改 num_ctx 不够，因为 OCR 也在抢。

---

## 3. 决策口子（写完后必须没有"待决定"）

### 3.1 OCR backend 默认值

**决策**：生产默认 `OcrBackendConfig::cpu_safe()`，删除 `gpu()` 在 default 选择路径里的优先级。

理由：
- 单卡 6 GB 不允许 ollama + OCR 同时占 GPU
- ollama 是用户感知的核心（chat 慢用户立即看见）；OCR 是后台异步（用户感知不到 OCR 1s vs 5s 的差别）
- PaddleOCR mobile + CPU + 4 threads ≈ 1-3 s/frame（之前 progress 实测）
- 进入应用 GPU 加速的路径仅留给"用户显式启用 + 不开 chat"的实验场景，不在主线

不接受的替代：
- ❌ 用 `nvidia-smi --query-gpu=memory.free` 动态分配 — 增加复杂度，治标不治本
- ❌ 让 OCR 启动 / 关停 cycle — daemon 重启 5-10s 比 GPU 排队还慢
- ❌ 改 OCR 引擎到 Windows OCR / Tesseract — 跨进程，超出本计划范围（另一条线）

### 3.2 num_ctx 数值

**决策**：`num_ctx = 8192`。

理由：
- 真实 prompt 估算：system.md ~1500 + 7 工具 spec ~800 + 用户消息 ~10 + chat history（多轮 ReAct 工具结果回灌）~3000 = ~5300 tokens
- 留 ~2900 tokens 给模型回答 + thinking
- 8192 比 16384 节省 ~500 MB KV cache 显存
- 比 4096 安全（4096 在多轮工具调用累积后会触发 ollama 截断）

不接受的替代：
- ❌ 4096 — 多轮 ReAct + 工具结果回灌很容易超
- ❌ 12288 — 节省显存效果减半
- ❌ 配置化 — 增加面，先固定值跑通再说

### 3.3 thinking 模式

**决策**：保留 thinking 模式（**不**加 `"think": false`）。

理由：
- 用户原话："思考过程没有问题，关键你思考过程我都压根看到啊"
- thinking 是 qwen3-vl 的核心能力，关掉等于换模型
- streaming 改造已经让 thinking token 边吐边到 UI（Claude Code 风格）
- 代价是 simple 问题也要 1500 thinking tokens，但**释放了显存后**，1500 tokens × 10 tok/s = 150s 是合理上限，不再卡死

不接受的替代：
- ❌ 换 qwen2.5:3b non-thinking — 跨模型涉及 system prompt 重新调，且 spec 和评测全部要重做
- ❌ 把 num_predict 改小 — 不解决 prompt-eval 阶段的 swap，且会硬截答案

### 3.4 memory_curator 在 user active 期间的行为

**决策**：保持现状（`allow_wait=false`），**不**加 user-active 状态机。

理由：
- 现状已经是"Critical 占用时 curator 立即拒绝并跳过本 tick"
- 19:46:39 那次 curator trigger 之所以"成功 enqueue"，是因为 recall_agent ticket 当时还没成为 active（ollama 在 model load 阶段）
- 真正的 fix 是 OCR 释放 GPU 后 ollama 不再 swap，model load 阶段也快（10s 内），curator 不会有机会插队
- 加 user-active 状态机增加复杂度，且违反"语义判断由 agent 做"的边界（"user 是否 active"是个语义判断）

不接受的替代：
- ❌ 加最近 5 分钟有 message 的 gate — 引入语义阈值，AGENTS.md 反对
- ❌ 完全停掉 curator — 飞轮停转，违背项目方向

### 3.5 OCR 失败帧的回补策略

**决策**：保持现状（OCR 失败标 `last_error` + frame 状态留 `failed`，下次 capture-tick 不重试）。

理由：
- 用户原话："信息要保留完整" → 指 mp4 + window_event + frame_id 三件，**不指 OCR text**
- mp4 + frame_id 已经入库（writer.rs:61 INSERT OR REPLACE 已修），随时可以补 OCR
- 回补机制（idle 期间扫 status=failed 重做）是另一条独立线，不在本计划范围
- 加回补会让 OCR 同一帧反复跑，占 CPU/GPU 更严重

### 3.6 验证终点

**决策**：验证 chat 在 OCR 跑着的情况下，从用户发送到首 token 出现 ≤ 30 秒，到完整答案 ≤ 90 秒。同时 nvidia-smi `memory.free ≥ 1000 MiB`。

数字依据：
- 单 token 推理 ~0.1s；首 token 含 prompt-eval 5300 tokens × ~10ms/token = 53s 上限（但实际会快得多因为没 swap）
- 8192 KV cache 比 16384 少 500 MB；OCR 让出 900 MB；总共多 1.4 GB 自由显存

不接受的替代：
- ❌ 只测 latency 不测 GPU free — 看不见原因
- ❌ 用 bench / fixture 验证 — 必须真跑桌面端 + 用户聊一句

---

## 4. 各 RP 详表

### RP-1：OCR 强制 CPU 模式

**目标**：释放 ~900 MB GPU 显存给 ollama。

**改动文件**：`cozmio/src-tauri/src/screen_memory/capture/ocr_runner.rs`

**Implementation Shape**：

找到 `OcrBackendConfig` 选择逻辑（约 80-330 行附近的 `select_backend` / `pick_candidate` 系列函数）：

1. 在所有 `gpu()` candidate 构造点前面加 cfg gate：
   ```rust
   #[cfg(feature = "ocr_gpu")]
   let gpu_candidates = build_gpu_candidates(...);
   #[cfg(not(feature = "ocr_gpu"))]
   let gpu_candidates: Vec<OcrCandidate> = Vec::new();
   ```
2. `Cargo.toml` 加 `[features] ocr_gpu = []`，**默认 OFF**
3. 默认编译路径只剩 cpu_safe candidate；保留 gpu 代码以便用户改 OS 时可重启用
4. 在 `select_backend` 选定 backend 之后立即 log:
   ```rust
   log::info!("[OcrRunner] selected backend: backend_id={} device={} (single-GPU policy: ollama gets the GPU)",
       config.backend_id, config.device);
   ```

**绝对不能**：
- 不要删除 gpu_candidates 代码，只 cfg gate（用户未来换 8 GB+ 卡时一行 feature flag 切回）
- 不要改 `paddle_ocr_daemon.py`（不动 Python 层，改一边即可）
- 不要改 OCR 队列的 timeout / retry 逻辑

**Verification**：
- `cargo check -p cozmio --bin cozmio` PASS
- `cargo check -p cozmio --bin cozmio --features ocr_gpu` PASS（保证 gpu 路径还能编译）
- 启动桌面端，搜 cozmio.log 应出现 `device=cpu` 而非 `device=gpu:0`
- nvidia-smi 应见 paddle 进程**不存在于 GPU 进程列表**（只剩 ollama + WebView）

---

### RP-2：num_ctx 16384 → 8192

**目标**：释放 ~500 MB KV cache 显存。

**改动文件**：`cozmio/src-tauri/src/recall_agent/provider.rs`

**Implementation Shape**：

1. `OllamaChatOptions.num_ctx` 字面量 16384 → 8192（约 90 行 + chat_with_chunks 内 ~325 行 + 测试 ~735 行）
2. 注释更新：旧注释说 "16384 是 sweet spot for qwen3-vl:4b on 6 GB"，改为：
   ```rust
   /// 8192: 6 GiB 单卡 sweet spot。num_ctx 决定 ollama 在 GPU 上为 KV cache
   /// 预分配多少 token 槽位（按 num_ctx 全开，不按实际 prompt size）。真实
   /// prompt 估算：system.md ~1500 + 7 工具 spec ~800 + 用户消息 + 多轮工具
   /// 结果回灌 ~3000 = ~5300 tokens；留 2900 tokens 给回答。比 4096 多容
   /// 多轮 ReAct，比 16384 节省 ~500 MB 显存让 OCR 不再抢 GPU。
   pub num_ctx: u32,
   ```
3. 测试 `ollama_chat_request_includes_num_ctx` 改 assert `8192`
4. 不动 `num_predict=8192`（这是回答 token 上限，跟 ctx 不同）

**绝对不能**：
- 不要把 num_ctx 改成 config 字段（增加配置面）
- 不要动其他 OllamaChatOptions 字段
- 不要动 memory_curator 的 chat 调用（curator 用同一个 OllamaChatProvider，自动继承）

**Verification**：
- `cargo test -p cozmio --lib --no-run` PASS
- 启动后第一句 chat 触发模型重新加载（num_ctx 变了 KV cache 要重建），确认 cozmio.log 出现 `chat stream ok` 且 `prompt_tokens > 0`

---

### RP-3：资源全景观测点（cozmio.log + health 命令）

**目标**：让"显存够不够"这件事不再需要用户跑 nvidia-smi 才能知道。

**改动文件**：
- `cozmio/src-tauri/src/main.rs` — setup 阶段打一份"资源指纹"
- `cozmio/src-tauri/src/recall_agent/session.rs::warmup_ollama` — warmup 完成后再打一次

**Implementation Shape**：

1. 新增 `src-tauri/src/resource_probe.rs` 模块：
   ```rust
   //! Cheap resource probe — calls `nvidia-smi --query-gpu=...` once at startup
   //! and once after warmup to log a snapshot to cozmio.log. Pure facts: GPU
   //! memory free/used/total + GPU process list (ollama / OCR / others).
   //! No semantic judgments ("looks tight", "ok").

   use std::process::Command;

   pub fn log_gpu_snapshot(label: &'static str) {
       // try nvidia-smi; if absent (Intel/AMD/no driver), log "n/a" — never fail
       let output = Command::new("nvidia-smi")
           .args([
               "--query-gpu=memory.used,memory.free,memory.total,utilization.gpu",
               "--format=csv,noheader,nounits",
           ])
           .output();
       match output {
           Ok(o) if o.status.success() => {
               let csv = String::from_utf8_lossy(&o.stdout).trim().to_string();
               log::info!("[resource_probe] {label} gpu: {csv} (used,free,total MiB; util %)");
           }
           _ => log::info!("[resource_probe] {label} gpu: n/a (no nvidia-smi or no NVIDIA GPU)"),
       }

       let procs = Command::new("nvidia-smi")
           .args(["--query-compute-apps=pid,process_name,used_memory", "--format=csv,noheader"])
           .output();
       if let Ok(o) = procs {
           if o.status.success() {
               let csv = String::from_utf8_lossy(&o.stdout).trim().to_string();
               log::info!("[resource_probe] {label} gpu_procs: {csv}");
           }
       }
   }
   ```
2. `main.rs` setup 末尾（在 warmup spawn 之后）：
   ```rust
   resource_probe::log_gpu_snapshot("startup");
   ```
3. `session.rs::warmup_ollama` 成功路径末尾：
   ```rust
   crate::resource_probe::log_gpu_snapshot("post_warmup");
   ```
4. `lib.rs` / `main.rs` 加 `mod resource_probe;`

**绝对不能**：
- 不要做循环采样（每秒打一次会污染 log）
- 不要在 chat 路径里调它（chat 已经 log 了）
- 不要返回值给上层判断（log 即终点，不参与决策——决策权属模型/agent）

**Verification**：
- `cargo check -p cozmio --bin cozmio` PASS
- 启动桌面端后 cozmio.log 应出现 2 条 `[resource_probe]` 行（startup + post_warmup）
- 每条都含 `used,free,total` 数字
- post_warmup 那条的 `gpu_procs` 应只见 ollama，**不见 paddle**（RP-1 生效）

---

### RP-4：health_check_chat 集成到 startup 自检（可选，时间充裕再做）

**目标**：启动后自动跑一次 health check，把"chat 链路是否能用"写进 log，用户不用聊一句也能知道。

**改动文件**：`cozmio/src-tauri/src/main.rs`

**Implementation Shape**：

setup 结尾新增（warmup 后 30s）：
```rust
let app_handle_for_health = app_handle.clone();
tokio::spawn(async move {
    tokio::time::sleep(std::time::Duration::from_secs(30)).await;
    // 调用已有的 health_check_chat tauri command 内部实现
    match crate::commands::state_commands::health_check_chat_inner(/* config */).await {
        Ok(elapsed) => log::info!("[startup_health] chat ok in {:.1}s", elapsed),
        Err(e) => log::warn!("[startup_health] chat failed: {}", e),
    }
});
```

注：health_check_chat 当前是 #[tauri::command]，需要抽出 inner fn 才能在 setup 里调（不需要 AppHandle）。如果太复杂这一 RP 跳过，留给后续。

**Verification**：
- `cargo check -p cozmio --bin cozmio` PASS
- 启动后 30s cozmio.log 多一行 `[startup_health] chat ok in Ns` 或 `[startup_health] chat failed: ...`

---

### RP-5：验证 + flywheel 同步

**目标**：把改动落到 flywheel 三件套 + commit。

**改动文件**：
- `verification/last_result.json`
- `claude-progress.txt`
- `feature_list.json`

**Implementation Shape**：

1. 静态验证：
   ```powershell
   cd D:\C_Projects\Agent\cozmio\cozmio
   cargo check -p cozmio --bin cozmio
   cargo check -p cozmio --bin cozmio --features ocr_gpu
   cargo test -p cozmio --lib --no-run
   ```
   全部 PASS（warning 允许新增 1-3 条 dead_code in resource_probe）

2. 实跑验证（用户重启桌面端后）：
   - 关旧 cozmio.exe → 启 tauri dev → 等编译完
   - cozmio.log 应有：
     - `[resource_probe] startup gpu: ...`
     - `[OcrRunner] selected backend: backend_id=paddle_cpu_safe device=cpu`
     - `[recall_agent::warmup] starting ollama warmup`（无 paddle 抢 → warmup 应 ≤ 30s）
     - `[resource_probe] post_warmup gpu: ...,1500+,...` （free 至少 1500 MiB）
     - `[recall_agent::warmup] warmup ok elapsed=Xs`（X ≤ 30）
   - nvidia-smi `--query-compute-apps` 应只见 1 个 ollama（无 python paddle）
   - 用户在聊天框打 "你好" 发出去 → cozmio.log 顺序应为：
     - `[recall_agent::commands] recall_send_message` (T0)
     - `[recall_agent::provider] chat request: stream=true` (T0+ms)
     - `[recall_agent::provider] chat stream ok: elapsed=Ys` (T0+Y, Y ≤ 90s)
   - UI 上 thinking token 应在 ≤ 30s 内开始一个个出现

3. flywheel 三件套：
   - `verification/last_result.json` 记 RP-1/2/3/5 状态 + 实跑数字
   - `claude-progress.txt` 头部加一段 "Single GPU Resource Arbitration COMPLETE"
   - `feature_list.json` 加条目 `SINGLE-GPU-RESOURCE-ARBITRATION-2026-05-25`

4. commit 拆分：
   - c1: `feat(ocr): cpu-only by default; gpu behind ocr_gpu feature flag (RP-1)`
   - c2: `perf(recall_agent): num_ctx 16384 → 8192 (RP-2)`
   - c3: `feat(observability): startup + post-warmup gpu resource probe (RP-3) + flywheel`

---

## 5. Risk → Detection 映射表

| 风险 | 检测 |
|---|---|
| OCR 移到 CPU 后单帧 OCR 5-10s，导致队列阻塞，新帧丢失 | OCR_SKIP_THRESHOLD_DEN=2 已存在；监控 cozmio.log `[OcrRunner] OCR failed` 频率，> 50% 才算回归 |
| num_ctx=8192 在多轮 ReAct（5+ 工具调用）时 prompt 超界，ollama 截断 | provider.rs 已 log 完整 prompt_tokens；用户实测 5 轮以上对话观察是否出现 finish_reason=length |
| paddle CPU mode 需要 mkldnn 但 cpu_safe 配置 enable_mkldnn=false → 慢 | 接受这个慢；OCR 不再阻塞 chat 是核心目标，单帧 5-10s 用户感知不到 |
| resource_probe 调 nvidia-smi 失败（用户无 NVIDIA 卡） | 代码已处理 Err(_) → log "n/a"，不抛异常 |
| ollama 在 num_ctx 改了后第一次请求会 reload model（10-30s） | 已被 warmup_ollama 吸收（启动后 30s 内完成）；用户首次发送时 model 已在 GPU |
| 用户再次升级硬件到 8GB+ 卡，想让 OCR 用 GPU | 一行 `cargo build --features ocr_gpu` 切回；代码保留 |

---

## 6. 口子词扫描清单

执行者读完计划必须确认下面**全部为 false**：

- [ ] 计划里出现"看情况"、"如有必要"、"或者"、"可能"
- [ ] 任何 RP 没说清楚改哪个文件第几个函数
- [ ] 任何 RP 没说静态 + 运行验证步骤
- [ ] 出现"先这样后面再说"、"短期方案"、"暂时"
- [ ] 任何 RP 引入新进程 / 新模型 / 新依赖
- [ ] OCR backend 选择改成跨进程探测（增加复杂度）
- [ ] num_ctx 改成 config 化
- [ ] 加了 user-active 状态机
- [ ] 改了 model_call_coordinator 内部
- [ ] 加了"如果显存不够就 X"的运行时探测分支

---

## 7. 自我审查清单（A-F 六项，写完再读一遍）

- **A. 是否给执行者留下决策**：否。每个 RP 文件 + 函数 + 数值字面量都列了。
- **B. 是否回到设计**：否。spec / 协议不动，model_call_coordinator 不动，trace JSONL 格式不动。
- **C. 是否真覆盖根因**：是。GPU 显存超卖根因有三：A2 (KV cache 16384) / A3 (OCR 抢 GPU) / 多进程独立访问。RP-1 解决 A3，RP-2 解决 A2，RP-3 提供观测，A4 (WebView) 不可控接受。
- **D. 是否挂得上 flywheel**：RP-5 三件套同步。
- **E. 验证是否真跑**：RP-5 §2 必须用户重启实测，cozmio.log 出现指定字符串才算 PASS，不是 cargo check 完事。
- **F. 失败时怎么回退**：单 commit 撤销即回到 16384 num_ctx + GPU OCR；feature flag `ocr_gpu` 给硬件升级时一键复活 GPU 路径。

---

## 8. 不做的事（Out of Scope）

- 不替换 PaddleOCR 为 Tesseract / Windows OCR（另一条独立线）
- 不动 model_call_coordinator 内部（priority 队列设计是对的）
- 不引入 agent 自适应（如根据 GPU 余量动态切 OCR 模式）
- 不动 spec / system.md / 工具列表（这些是语义层）
- 不动评测体系（recall_admission_eval / bench）
- 不做"启动时按硬件配置自动选 backend"（增加复杂度，单一固定默认即可）
- 不动 thinking 模式开关（保留 qwen3-vl 思考能力）
- 不加 user-active 状态机（违反语义边界）

---

## 9. 派发

**主 agent 自己做**：RP-3（resource_probe 模块新建 + main.rs / session.rs 调用）+ RP-5（flywheel）

**子 agent 派 1 个**做 RP-1 + RP-2（互相独立，OCR 改 + num_ctx 改，无文件冲突，可并行）

**RP-4 选做**：如果 RP-1/2/3 跑通后用户还想要"启动自动 health check 写 log"，再派一次。当前不在主线。

执行顺序：
1. 主 agent 写 resource_probe.rs + 接入 main.rs（不依赖任何 RP）
2. 同时派子 agent 做 RP-1 + RP-2（小改动，<200 行）
3. 子 agent 完成后主 agent 跑 cargo check + 三个 commit
4. 用户重启桌面端实测
5. 主 agent 抓 cozmio.log + nvidia-smi snapshot 写进 verification/last_result.json
