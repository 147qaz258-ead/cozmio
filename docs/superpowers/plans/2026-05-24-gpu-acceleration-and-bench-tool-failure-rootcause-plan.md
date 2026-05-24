# GPU 加速 + Bench Tool-Failure 根因 — 实施计划

Date: 2026-05-24
Status: Locked (Tier 2)
Type: Bugfix + Performance
Owner: 接手者（不是计划作者）
Time budget: 2-4 hours wall clock（不含 tauri dev 编译时间）

---

## 0. 这个文档是什么

把"为什么 8GB 显存的 RTX 3060 闲着，chat 一次要 5-8 分钟"和"bench 报告 tool_failure 100% FAIL 是真 bug 还是误判"两件事打到 **decision-complete 可执行规格**。

锁完后唯一出路是执行 + 验证。本计划被派给 1-2 个子 agent；执行者**不允许**自己扩范围（不修 OCR / 不改产品功能 / 不动 v2 hardening）。

---

## 1. 主线问题（不要忘）

> Cozmio 用户机器有 RTX 3060 6GB + CUDA 13.1 + driver 591.44。`nvidia-smi` 显示
> 显存占用仅 109MB / GPU-Util 0%。bench 实测单次 chat 240-480 秒，trace 文件
> 显示 ToolResult 出现 ok=false。
>
> 这一轮要回答的两个问题：
> 1. **ollama 真的在用 GPU 吗？如果没用，要怎样真正用上？**
> 2. **bench tool_failure FAIL 100% 的真实根因是什么？是 server 没起、网络
>    问题、还是协议解析问题？**

**不要扩范围**。不修 OCR（独立线在做）；不修 evidence_grounding（这是上层语义问题，等 GPU 加速后再看）；不动 v2 hardening 的 4 个 RP（独立计划在跑）。

---

## 2. 必读文件（按顺序）

1. `AGENTS.md` — 项目铁律 + 完成标准
2. `verification/last_result.json` — 上一轮实机 baseline（partial_pass）
3. `verification/runtime_verification_2026-05-24/baseline_report.md` — bench 跑分明细
4. `verification/runtime_verification_2026-05-24/chat_trace_first_run.jsonl` — chat trace 真实证据
5. `verification/bench_runs/2026-05-24T06-54-42Z/cases.jsonl` — 6 个 case 逐条 raw 数据
6. `verification/bench_runs/2026-05-24T06-54-42Z/traces/` — 6 个 case 的完整 trace（**RP-2 调查重点**）
7. `cozmio/src-tauri/src/bin/bench.rs` line 525-580 — `score_tool_failure` 评分逻辑（已读真实代码：line 545 只在 ok=false 时计 failed，不会把 empty result 误判）
8. `cozmio/src-tauri/src/recall_agent/provider.rs` — ollama provider 配置（含 timeout / num_predict 等）
9. `cozmio/src-tauri/src/agent_query_api/server.rs` — HTTP 工具端点路由

---

## 3. Flywheel Bootstrap

flywheel 完整：
- `claude-progress.txt` ≥ 1700 行 ✓
- `feature_list.json` ✓（含 RUNTIME-VERIFICATION-2026-05-24）
- `verification/last_result.json` ✓（partial_pass）
- `AGENTS.md` ✓（含四层栈 + 维护规则）

无需 bootstrap。

---

## 4. Current Truth（基于真实命令输出，不是猜的）

### 4.1 用户机器 GPU 真实状态（2026-05-24 跑了 nvidia-smi）

```
NVIDIA-SMI 591.44 / Driver 591.44 / CUDA 13.1
GPU 0: NVIDIA GeForce RTX 3060 (WDDM)
Memory: 109MiB / 6144MiB     ← 6GB 显存几乎全空
GPU-Util: 0%
Power: 12W / 115W            ← 待机功率
```

**6GB 完全够 qwen3-vl:4b 跑**（4B 量化模型 ~3-4GB）。

### 4.2 ollama 当前状态

跑 `ollama --version` 命令时**无响应**（命令卡住超时），同时 `/api/ps` 返回 `{"models":[]}`。两个事实合起来说明：
- ollama serve **可能根本没在跑**，或 serve 进程 PID 残留但 API 已死
- 上一次 chat 测试是 287 秒——8 分钟的延迟在 GPU 可用 / 显存空闲的情况下，**只可能是 CPU 推理**

执行者**第一步必须先确认 ollama 当前是 dead 还是 alive**，再决定后续动作。

### 4.3 bench 的 score_tool_failure 真实逻辑（已读真实代码）

`bench.rs:545-558`：

```rust
"ToolResult" => {
    let ok = v.get("ok").and_then(Value::as_bool).unwrap_or(true);
    if !ok {                                // ← 只在 ok=false 才计 failed
        let tool = v.get("tool_name")...;
        raw.tool_calls_failed.push(tool);
        let err = v.get("error").and_then(Value::as_str).unwrap_or("");
        let bucket = bucket_error(err);
        *raw.tool_failure_reasons.entry(bucket).or_insert(0) += 1;
    }
}
```

**bench 没有把 ok=true + empty result 误判为 failure 的 bug**。所以 cases.jsonl 显示
`time_anchor_001: tool_failure FAIL (1/1 100%) failed: other=1` 意味着：
trace 里**真的有一个 ok=false 的 ToolResult**，且 error 字段被 bucket_error 归到 "other" 类（意味着 error 字符串既不是 `parse_failed:` 开头也不是 `http_NNN:` 开头）。

这是真 bug，不是测试误判。**RP-2 必须读 trace 文件原始 ToolResult 才能下结论**——不允许跳过。

### 4.4 chat_trace_first_run.jsonl 已确认 ok=true + empty result 是合法路径

```jsonl
{"event":"ToolResult","ts_ms":...,"step":0,"tool_name":"list_segments",
 "ok":true,"result":{"count":0,"segments":[]},"error":null,
 "duration_ms":56,"retry_count":0}
```

server 56ms 就返回了，empty 是真实事实（用户那 1 秒确实没 segment）。这条**不会**被 bench 计 failed。

### 4.5 PaddleOCR

**不在本计划范围**（用户明确说独立线在做）。RP-3 OCR 不涉及。

---

## 5. RP 列表

| RP | 名称 | 文件触及 | 估时 | 依赖 |
|---|---|---|---|---|
| RP-1 | ollama GPU 启用 + 实测延迟下降 | 仅环境配置 + 文档；不改代码 | 1h | 无 |
| RP-2 | bench tool_failure 真实根因调查 + 修复 | 看真实 trace + 可能改 1-2 个文件 | 1-2h | 无（与 RP-1 并行） |
| RP-3 | 重跑 bench baseline + 写 compare 报告 | `verification/runtime_verification_2026-05-24/` 加新文件 | 30min（不含 bench 跑 30 分钟） | RP-1 + RP-2 完成 |

**RP-1 / RP-2 完全并行**（一个治 GPU 一个治 trace）。RP-3 串行（要前两个产物）。

---

## RP-1: ollama GPU 启用 + 实测延迟下降

### 目标

让 ollama 真的把 qwen3-vl:4b 加载到 GPU 显存。实测单次 chat 从 240-480 秒降到 < 30 秒。

### Current Truth

见 §4.1 / §4.2。

### Implementation Shape

#### Step 1: 确认 ollama 进程状态

```powershell
Get-Process | Where-Object { $_.Name -like "ollama*" } | Format-Table Name, Id, Path, StartTime
```

**预期**：要么看到 1-2 个 `ollama` / `ollama app` 进程，要么完全没有。

**如果完全没有**：直接进 Step 3。
**如果有进程但 `/api/tags` 不通**：跑 `Stop-Process -Name "ollama*" -Force`，进 Step 3。
**如果进程在 + API 通**：进 Step 2。

#### Step 2: 检测 ollama 是否真的在用 GPU

```powershell
# 1. 跑一次 chat 让模型加载
Invoke-WebRequest -Uri "http://127.0.0.1:11434/api/generate" -Method Post `
    -Body '{"model":"qwen3-vl:4b","prompt":"hi","stream":false}' `
    -ContentType "application/json" -TimeoutSec 60 -UseBasicParsing | Out-Null

# 2. 立刻看 /api/ps
$ps = (Invoke-WebRequest -Uri "http://127.0.0.1:11434/api/ps" -UseBasicParsing).Content
Write-Output "ollama /api/ps:"
Write-Output $ps

# 3. 看 nvidia-smi 显存
nvidia-smi --query-gpu=memory.used,memory.total,utilization.gpu --format=csv
```

**判定**：
- `/api/ps` 返回的 model 对象里 `size_vram` > 0 → **GPU 真的在用**，跳过 Step 3-5，进 Step 6 实测延迟
- `size_vram` = 0 或缺失 → **GPU 没用**，进 Step 3
- nvidia-smi `Memory used` < 500MB → **GPU 没用**，进 Step 3

#### Step 3: 重装 / 升级 ollama 到最新带 CUDA 的版本

```powershell
# 1. 确认当前版本
& "C:\Users\29913\AppData\Local\Programs\Ollama\ollama.exe" --version
# 2. 看 https://ollama.com/download 当前 Windows 最新版本
# 3. 如果当前版本 < 0.4.0，下载并装最新（Ollama 0.4+ 默认带 CUDA 13）
#    安装路径 = "C:\Users\29913\AppData\Local\Programs\Ollama\OllamaSetup.exe"
#    重装后 ollama serve 会自动检测 CUDA
```

#### Step 4: 检查环境变量

ollama 启动时读这几个变量决定 GPU 行为：

```powershell
# 列出当前已设置的 OLLAMA / CUDA 相关变量
Get-ChildItem env: | Where-Object { $_.Name -like "OLLAMA*" -or $_.Name -like "CUDA*" } | Format-Table Name, Value

# 确保 OLLAMA_NUM_GPU 没有被设为 0（"0" 等于禁用 GPU）
[System.Environment]::GetEnvironmentVariable("OLLAMA_NUM_GPU", "User")
```

如果 `OLLAMA_NUM_GPU` 设为 "0"，删掉它：

```powershell
[System.Environment]::SetEnvironmentVariable("OLLAMA_NUM_GPU", $null, "User")
```

#### Step 5: 重启 ollama serve 并抓启动日志

```powershell
# 杀干净
Stop-Process -Name "ollama*" -Force -ErrorAction SilentlyContinue
Start-Sleep -Seconds 3

# 启动并把 stderr 抓到文件
$logPath = "$env:TEMP\ollama_startup.log"
Start-Process -FilePath "C:\Users\29913\AppData\Local\Programs\Ollama\ollama.exe" `
    -ArgumentList "serve" `
    -RedirectStandardError $logPath `
    -WindowStyle Hidden

Start-Sleep -Seconds 8

# 读 log 找 CUDA 检测行
Get-Content $logPath | Select-String -Pattern "cuda|gpu|CUDA|GPU|library" -CaseSensitive:$false
```

**预期看到**类似：
```
level=INFO msg="library=cuda variant=v13 ..."
level=INFO msg="discovered NVIDIA GPU 1 ..."
```

如果只看到 `library=cpu` → ollama 真的没检测到 CUDA，需要排查 driver / CUDA 兼容性（591.44 driver + CUDA 13.1 是兼容的）。

#### Step 6: 实测延迟

```powershell
# 1. 预加载模型到 GPU
Invoke-WebRequest -Uri "http://127.0.0.1:11434/api/generate" -Method Post `
    -Body '{"model":"qwen3-vl:4b","prompt":"hi","stream":false,"keep_alive":"30m"}' `
    -ContentType "application/json" -TimeoutSec 60 -UseBasicParsing | Out-Null

# 2. 实测 5 次单步推理（不带 thinking）
$times = @()
for ($i = 0; $i -lt 5; $i++) {
    $start = Get-Date
    Invoke-WebRequest -Uri "http://127.0.0.1:11434/api/generate" -Method Post `
        -Body '{"model":"qwen3-vl:4b","prompt":"用一句话回答：1+1等于几","stream":false,"options":{"num_predict":50}}' `
        -ContentType "application/json" -TimeoutSec 60 -UseBasicParsing | Out-Null
    $times += ((Get-Date) - $start).TotalSeconds
}
Write-Output "5 次推理延迟（秒）: $($times -join ', ')"
Write-Output "平均: $([math]::Round(($times | Measure-Object -Average).Average, 2))s"

# 3. 同时确认 nvidia-smi 显存
nvidia-smi --query-gpu=memory.used,utilization.gpu --format=csv,noheader
```

**通过判定**：
- 5 次平均延迟 < 5 秒（短 prompt + num_predict=50）
- nvidia-smi 显存占用 > 2GB（4B 模型量化后大概 3-4GB）
- nvidia-smi GPU-Util > 30%

如果**任一不达标**，记录精确数字到 `verification/runtime_verification_2026-05-24/rp1_gpu_diagnostic.md`，**不要继续 RP-3**——把诊断信息回报给计划制定者再决策。

### 测试要求

不写自动化测试。本 RP 全部是环境配置 + 实测命令输出。

### Key Path Tracing

```
ollama.exe serve
  → 启动时读 driver / CUDA library (cudart64.dll)
  → 检测 GPU device count
  → 启动 HTTP server :11434

cozmio recall_agent.send()
  → http POST /api/chat
    → ollama 查 model registry
    → 如果 model 已 loaded（看 /api/ps）→ 直接推理
    → 否则从 ~/.ollama/models 加载到 GPU 显存
    → 推理（thinking + content tokens）
  ← response（GPU 跑 5-15s vs CPU 跑 240-480s）

nvidia-smi → 看显存 / GPU-Util 是闭环验证
```

### 完成标志

- [ ] `nvidia-smi` 在 ollama 跑 chat 时显示 `Memory used > 2000 MiB`
- [ ] `nvidia-smi` 在 chat 期间 `GPU-Util > 30%`（峰值）
- [ ] 5 次短 prompt 推理平均 < 5 秒
- [ ] `verification/runtime_verification_2026-05-24/rp1_gpu_diagnostic.md` 写好，含：
  - ollama 版本号
  - `/api/ps` 输出（含 size_vram 字段）
  - ollama 启动日志里 CUDA detection 的关键行
  - 5 次推理延迟具体秒数
  - nvidia-smi 三组数字（before / during / after）

### 自我审查（A-F）

- A. 改动数量：0 代码 + 1 个诊断报告 md
- B. 决策已锁：阈值 < 5s / >2GB / >30% 写死；不达标停止上报
- C. 不破坏现有：不动代码；ollama 配置改动仅环境变量
- D. 不引入语义字段：纯硬件 / 服务状态事实
- E. 测试覆盖：6 步骤每步都有具体命令 + expected output
- F. 用户体验：单次 chat 从 5-8 分钟降到 5-30 秒

---

## RP-2: bench tool_failure 真实根因调查 + 修复

### 目标

确认 bench cases.jsonl 报告 `tool_failure: 100% FAIL (other=1/2)` 的真实失败原因。这是产品 bug 还是测试环境问题。修掉根因。

### Current Truth

见 §4.3 / §4.4。bench 评分逻辑没 bug——是 trace 里真有 ok=false 的 ToolResult。

### Implementation Shape

#### Step 1: 读真实 trace 确认 ok=false 的 error 字符串

```powershell
$traceDir = "verification\bench_runs\2026-05-24T06-54-42Z\traces"
$traceFiles = Get-ChildItem $traceDir -Filter *.jsonl

foreach ($f in $traceFiles) {
    Write-Output ""
    Write-Output "===== $($f.Name) ====="
    Get-Content $f.FullName | ForEach-Object {
        try {
            $j = $_ | ConvertFrom-Json
            if ($j.event -eq "ToolResult" -and -not $j.ok) {
                Write-Output "  tool=$($j.tool_name) ok=$($j.ok) error=$($j.error)"
                Write-Output "  duration_ms=$($j.duration_ms) retry_count=$($j.retry_count)"
                if ($j.result) {
                    Write-Output "  result=$($j.result | ConvertTo-Json -Compress -Depth 5)"
                }
            }
        } catch { }
    }
}
```

**这步必跑，不允许跳过**。把输出**完整保存**到 `verification/runtime_verification_2026-05-24/rp2_tool_failure_trace_evidence.md`。

#### Step 2: 按真实 error 内容分诊

依据 Step 1 的 `error` 字符串内容分诊（参考已读 `tool_client.rs:148-220` 的错误分类规则）：

| error 内容 | 真实根因 | 修法 |
|---|---|---|
| `network_error` 或包含 `error sending request for url` | bench 跑时 cozmio 桌面端没启动 → agent_query_api 没在 :9876 | bench 内嵌起一个 axum server，或文档化"必须先启动桌面端" |
| `http_404` 或 `http_500` 开头 | server 起了但 endpoint 路由错 / handler 内部 panic | 看 cozmio.log，定位 handler |
| `parse_failed:` 开头 | server 返合法 JSON 但 client 期待格式不对 | 协议字段 mismatch，按 client 期望修 server |
| `tool_not_in_whitelist` | 工具名拼错 / 协议演化 | 修白名单 |
| 其他 | 报告精确 error 字符串给计划制定者 | 不擅自动手 |

**Step 1 输出 + Step 2 分诊表合在一起 = 本 RP 的核心证据**。

#### Step 3: 根据分诊结果修真因

如果是**最可能的根因（network_error / agent_query_api 没起）**：

读 `cozmio/src-tauri/src/bin/bench.rs` 找 main / setup 段，看是否在跑 case 之前 spawn 了 axum server。如果没有，加一段：

```rust
// bench main 顶部，在跑 cases 之前
async fn ensure_agent_query_api_running(data_dir: &Path) -> Result<JoinHandle<()>, String> {
    // 检查 :9876 是否已开（cozmio 桌面端在跑）
    let port = 9876u16;
    let probe = tokio::net::TcpStream::connect(("127.0.0.1", port)).await;
    if probe.is_ok() {
        log::info!("agent_query_api already up on :{}", port);
        return Ok(tokio::spawn(async {}));  // dummy handle
    }

    // 没起，本地起一个
    let token = std::fs::read_to_string(data_dir.join("cozmio/api_token"))
        .map_err(|e| format!("read api_token: {}", e))?
        .trim()
        .to_string();
    let endpoint = format!("127.0.0.1:{}", port);
    std::fs::write(data_dir.join("cozmio/api_endpoint"), &endpoint)
        .map_err(|e| format!("write api_endpoint: {}", e))?;

    let handle = tokio::spawn(async move {
        // 调用 cozmio::agent_query_api::server::run 之类的 entry
        // 具体函数名以 server.rs 真实 export 为准
        let _ = cozmio::agent_query_api::server::serve(&token, port).await;
    });
    // 等 200ms 让 server 起
    tokio::time::sleep(Duration::from_millis(200)).await;
    Ok(handle)
}

// main 里：
let _server_handle = ensure_agent_query_api_running(&data_dir).await?;
// 然后才跑 cases
```

如果是**其他根因**（比如 server 真跑但某个 endpoint 500）—— 读 cozmio.log 找 panic 栈，按真实情况修。**禁止猜根因写代码**。

### 测试要求

`bench.rs` 加：

1. `ensure_agent_query_api_running_returns_immediately_when_port_busy` — TcpListener 占住端口，调函数返回 dummy handle
2. `ensure_agent_query_api_running_starts_server_when_port_free` — 调用后 :9876 真的能 connect

不需要 e2e 自动化（bench 自己就是 e2e）。

### Key Path Tracing

```
bench main
  → 加载 suite.default.json 6 cases
  → 每个 case：
    → 通过 Tauri command 或直接 lib API 启动 RecallSession
      → recall_agent::session::send
        → tool_client::call(list_segments, args)
          → http GET http://127.0.0.1:9876/tools/list_segments?...
            → 如果 server 在 → 200 + JSON {segments,count}
            → 如果 server 不在 → reqwest connection refused
              → tool_client 报 error="error sending request for url ..."
          ← ToolResponse{ok=false, error}
        → trace.append(TraceEvent::ToolResult{ok=false, error})

bench score_tool_failure 看 trace 里 ok=false 计数 → FAIL
```

### 完成标志

- [ ] `verification/runtime_verification_2026-05-24/rp2_tool_failure_trace_evidence.md` 落盘，含 6 个 case trace 里所有 ok=false ToolResult 的精确 error 字符串
- [ ] 分诊表完成，每个错误归到 §Step 2 表格的某一类
- [ ] 修复落地（具体改动以分诊结果为准）
- [ ] `cargo build -p cozmio --bin bench` 通过
- [ ] 新加单测全过

### 自我审查（A-F）

- A. 改动数量：依分诊定（最坏 1-2 个文件）
- B. 决策点已锁：每种 error 字符串对应唯一一种修法；不在表里的 → 上报不擅自动手
- C. 不破坏现有：bench 评分逻辑不动；agent_query_api server 实现不动
- D. 不引入语义字段：纯失败分类
- E. 测试覆盖：单测 + RP-3 重跑 bench 验证
- F. 用户体验：bench tool_failure 不再误报

---

## RP-3: 重跑 bench baseline + 写 compare 报告

### 目标

RP-1（GPU）+ RP-2（tool_failure 修好）落地后，重跑一次完整 bench，把跑分变化记成 baseline。这是给 v2 hardening 比较用的对照基线。

### Current Truth

baseline 1（2026-05-24T06-54-42Z）：completion 100% / pass_rate 64% / latency_p50 240s。
baseline 2（本 RP 产出）：预期 completion 100% / pass_rate ≥ 75% / latency_p50 < 30s。

### Implementation Shape

#### Step 1: 跑 bench

```powershell
cd D:\C_Projects\Agent\cozmio\cozmio\src-tauri

# 桌面端**不要**启动（让 RP-2 内嵌的 server 起，或 RP-1 单独 ollama 已起）
# 如果 RP-2 没改 bench 内嵌 server，先手动启 cozmio：
#   npx tauri dev (background)

# 跑 bench
$startTime = Get-Date
cargo run --release --bin bench
$elapsed = (Get-Date) - $startTime
Write-Output "Bench wall time: $($elapsed.TotalMinutes) min"
```

#### Step 2: 写 compare 报告

```powershell
$prevRun = "verification\bench_runs\2026-05-24T06-54-42Z"
$currRun = (Get-ChildItem verification\bench_runs -Directory | Sort-Object Name -Descending | Select-Object -First 1).FullName
$reportOut = "verification\runtime_verification_2026-05-24\rp3_compare_report.md"

cargo run --release --bin bench -- compare $prevRun $currRun | Out-File $reportOut -Encoding UTF8
```

如果 bench 没有 `compare` 子命令，写一个手动 markdown 报告，对比 8 个维度的 status / mean。

#### Step 3: 更新 verification/last_result.json

`status` 改为 `pass`（如果 pass_rate ≥ 75%）或保持 `partial_pass`（如果未达标，但比 baseline 1 高）。`rp_summary` 加：

```json
{
  "rp_summary": {
    "rp_1_gpu_acceleration": "<PASS / FAIL — 实测平均延迟 X 秒 / GPU 显存 Y MiB>",
    "rp_2_tool_failure_root_cause": "<PASS / FAIL — 真实根因: ... 修法: ...>",
    "rp_3_baseline_run": "<PASS / FAIL — pass_rate X% (baseline 1: 64%)>"
  }
}
```

#### Step 4: 更新 claude-progress.txt + feature_list.json

`claude-progress.txt`：Current focus 加一段：
```
- GPU acceleration + bench tool_failure root cause COMPLETE (2026-05-24):
  ollama 真用 GPU；单次 chat 从 287s → Xs；bench pass_rate 64% → Y%。
  剩余 FAIL 维度：<列表>
```

`feature_list.json` 加一条：
```json
{
  "id": "GPU-ACCELERATION-AND-BENCH-TOOL-FAILURE-2026-05-24",
  "title": "ollama GPU 启用 + bench tool_failure 根因修复",
  "type": "model_output_validated",
  "status": "<pass / partial_pass>",
  "verification_script": "...",
  "last_verification": { ... },
  "notes": "..."
}
```

### 测试要求

不需要新自动化测试——本 RP 本身**就是**测试。

### 完成标志

- [ ] `verification/runtime_verification_2026-05-24/rp3_compare_report.md` 落盘
- [ ] `verification/bench_runs/<新-ts>/report.md` 存在且 pass_rate 字段填好
- [ ] `verification/last_result.json` 更新含 rp_summary
- [ ] `claude-progress.txt` + `feature_list.json` 更新
- [ ] **如果新 pass_rate < 75% 或 latency_p50 > 60s，停止收尾** —— 把现状写到报告里，让计划制定者决定下一步

### 自我审查（A-F）

- A. 改动数量：3 个 verification 文件 + 1 个 progress 文件 + 1 个 feature_list 文件
- B. 决策已锁：跑 bench → 比对 → 更新元数据，每步精确命令
- C. 不破坏现有：纯跑测 + 写报告
- D. 不引入语义字段
- E. 测试覆盖：本 RP 自己就是测试
- F. 用户体验：拿到一份"GPU 启用 + tool_failure 修好后的真实 baseline"

---

## 6. 落地顺序

```
RP-1 (GPU) ─┐
            ├── 并行（不同对象，互不冲突）
RP-2 (tool failure) ─┘
            ↓
        RP-3 (重跑 bench)
        串行（要前两个产物）
```

执行者用 `subagent-driven-development` skill：
- **2 个并行子 agent**：RP-1 / RP-2
- **1 个串行子 agent**：RP-3
- 每个 RP 完工时用 `verification-before-completion` 跑各自完成标志

---

## 7. Risk → Detection 映射

| 风险 | 何时暴露 | Detection |
|---|---|---|
| RP-1 GPU 还是用不上（driver/CUDA 兼容问题，硬件层面修不掉） | nvidia-smi 显存仍 < 500MB / 平均延迟 > 30s | rp1_gpu_diagnostic.md 写完整诊断信息上报；不强行进 RP-3 |
| RP-1 ollama 0.4+ 装上但模型 fp32 不能放进 6GB | `/api/ps` 报 OOM 或 size_vram=0 | 改用 q4_0 量化模型 `qwen3-vl:4b-q4_0`（如果存在）；不存在则上报 |
| RP-2 真实根因不在分诊表里 | Step 2 找不到匹配的修法 | rp2_tool_failure_trace_evidence.md 写完整 error 字符串给计划制定者 |
| RP-2 修了 bench 内嵌 server，但 axum 与 cozmio main 冲突 | bench 启动 panic / cargo build 红 | 单测 case 1 + 2 验证；冲突时改方案为"手动起桌面端"文档说明 |
| RP-3 pass_rate 不升反降 | 新 baseline pass_rate < 64% | RP-3 不收尾，写 regression 报告 |
| RP-3 跑 bench 30 分钟仍未完 | wall time > 35 分钟 | 用 `--cases 3` 先跑 3 个验证流程；如果 3 个仍超 5 分钟，回头看 RP-1 是否真完成 |

---

## 8. 口子词扫描清单

执行者完成所有 RP 后跑：

```powershell
cd D:\C_Projects\Agent\cozmio
$forbidden = @(
    'importance', 'is_oscillating', 'is_focused', 'just_arrived',
    'last_switch_direction', 'stuck', 'task_stage', 'user_intent',
    'workspace_hint', 'urgency', 'auto_remember_model_output',
    # 本计划禁词：bench / agent_query_api 不能引入语义字段
    'gpu_score', 'gpu_priority',
    'bench_quality', 'tool_failure_severity'
)
$diffFiles = git diff --name-only HEAD~3..HEAD
foreach ($w in $forbidden) {
    foreach ($f in $diffFiles) {
        if (Test-Path $f) {
            $hits = Select-String -Path $f -Pattern $w -SimpleMatch -ErrorAction SilentlyContinue
            if ($hits) { Write-Error "FORBIDDEN WORD '$w' in $f"; exit 1 }
        }
    }
}

# Scope 出格保护
foreach ($f in $diffFiles) {
    $allowed = (
        $f -match '^(cozmio/src-tauri/src/bin/bench\.rs' +
        '|cozmio/src-tauri/src/agent_query_api/' +     # RP-2 可能用到 server 公开 API
        '|verification/runtime_verification_2026-05-24/' +
        '|verification/bench_runs/' +
        '|verification/last_result\.json' +
        '|claude-progress\.txt' +
        '|feature_list\.json' +
        '|docs/superpowers/plans/2026-05-24-gpu)'
    )
    if (-not $allowed) {
        Write-Error "OUT OF SCOPE: $f"
        exit 1
    }
}

Write-Output "All scans passed"
```

---

## 9. 自我审查（计划层面 A-F）

- A. **每个 RP 可独立交付**：✅ RP-1 纯环境配置 / RP-2 单文件代码改动 / RP-3 跑测脚本；RP-1 与 RP-2 完全独立
- B. **没给执行者留决策熵**：每个 step 都给死命令 + expected output + 失败分支
- C. **不强制并行**：RP-1 / RP-2 可串行可并行；RP-3 必须最后
- D. **不改 spec 既有概念**：四份屏幕记忆 spec 全部不动；recall / curator / fact_stream / screen_memory 协议不动
- E. **挂得上 flywheel**：RP-3 直接更新 verification/last_result.json + claude-progress.txt + feature_list.json
- F. **用户验证整体闭环**：RP-3 compare 报告 = 用户拿到的"GPU 加速 + tool_failure 修好"凭证

---

## 10. Done Criteria（全部满足才算完）

- [ ] RP-1: nvidia-smi 显存 > 2GB + GPU-Util > 30% + 5 次平均延迟 < 5s + rp1_gpu_diagnostic.md 落盘
- [ ] RP-2: 6 个 trace 真实 error 字符串记录 + 分诊完成 + 修法落地 + 新单测过
- [ ] RP-3: 新 bench run 落盘 + compare 报告 + last_result.json / claude-progress / feature_list 更新
- [ ] §8 口子词扫描通过
- [ ] §8 scope 出格扫描通过
- [ ] `cargo build -p cozmio --bin bench` 通过
- [ ] git status 干净（仅本计划列出的文件改动）

---

## 11. Out of Scope（明确不做的事）

- **不修 OCR**（用户明确说独立线在做）
- **不修 evidence_grounding 0%**（这是上层语义/工具调用结果问题；GPU 加速后再看）
- **不动 v2 hardening 的 4 个 RP**（独立计划在跑）
- **不动屏幕记忆 4 份 spec**
- **不引入新依赖**（Cargo.toml 不动；只动环境配置）
- **不部署到 cozmio.net**
- **不改 web/ 前端**
- **不优化 qwen3-vl 模型本身**（不换模型不微调）
- **不动 main_loop / autonomy / shadow_mode 等 B 类代码**

---

## 12. Glossary

- **size_vram**：ollama `/api/ps` 返回字段，模型在 GPU 显存占多少字节。> 0 = GPU 在用
- **WDDM**：Windows Display Driver Model，nvidia-smi 输出里 GPU 是 WDDM = 给 GUI 用的；TCC = 计算专用（消费卡只支持 WDDM）
- **CUDA library detection**：ollama serve 启动时尝试 dlopen `cudart64_*.dll`；成功就用 GPU，失败 fallback CPU
- **bucket_error**：bench.rs 把 ToolResult.error 字符串归类（parse_failed / http_NNN / network_error / other）
- **agent_query_api server**：跑在 :9876，提供 7 个工具 HTTP 路由的 axum server。当前只在 cozmio main 里 spawn

---

## 13. Tier 锁定

本计划是 **Tier 2（锁定计划）**。

理由：
- 跨进程时序（ollama serve 启动 + cozmio bench + agent_query_api 三个进程交互）
- 多 RP（GPU 配置 + 代码修复 + 跑测）
- 桌面 UI 行为：N/A（本计划纯命令行）
- 执行 trace 闭环：必填（RP-1 / RP-2 / RP-3 各自有 verification 输出）

不允许跳过任何 RP。任何 RP 不通过完成标志，整体计划不算落地。

---

## 14. 衔接

本计划锁定后：

- 执行者用 `subagent-driven-development` skill 派 RP-1 / RP-2 **并行**
- 每个 RP 完工时用 `verification-before-completion` skill 跑 §10 的对应 Done Criteria
- 两个 RP 全过后，**串行**做 RP-3
- RP-3 完成后：
  1. 更新 `verification/last_result.json`（refresh status + rp_summary）
  2. 更新 `feature_list.json`（加 GPU-ACCELERATION 条目）
  3. 更新 `claude-progress.txt`（Current focus 加 GPU + tool_failure COMPLETE 段）
  4. AGENTS.md 看是否需要同步（本计划改动 ≥ 2 点：GPU 配置 + bench 改动 = 2 点；如有跨层影响则同步）
  5. git commit + push
     - commit message 第一行：`fix(perf): enable ollama GPU + repair bench tool_failure root cause` 或带 `[AGENTS.md]` 前缀（如同步了）

**与其他计划的关系**：
- 不阻塞 v2 hardening 4 个 RP
- 不阻塞 OCR 独立线
- 但 v2 hardening 跑完 RP-V2-4 baseline 之前，**强烈建议先跑完本计划**——否则新 baseline 又是 CPU 慢 + tool_failure 误报，对照失去意义
