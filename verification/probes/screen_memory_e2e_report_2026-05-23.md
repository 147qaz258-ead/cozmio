# Cozmio 屏幕记忆端到端验证报告

执行时间: 2026-05-23 21:48 ~ 22:50
执行人: Claude (mimo-v2.5-pro)

## 任务 3 — 数据落库验证

frames:            9474
segments:          40
window_events:     412
ocr_text:          0
frames_ocr_done:   0
frames_ocr_failed: 0
frames_ocr_pending:9474

OVERALL: FAIL (3/5 PASS)

FAIL 根因（基于 §4 决策表）:
- ocr_text: OCR runner 的 enqueue() 在 PaddleOCR 不可用时发送 WriteRequest::AppendFrames(frame, ocr_status="failed")，但 writer.rs:61 使用 INSERT OR IGNORE，frame 已由 supervisor.rs:144 先写入（ocr_status="pending"），第二次写入被静默丢弃。所有 9474 帧永远停在 "pending"。
  位置: supervisor.rs:144 → ocr_runner.rs:91 → writer.rs:61
  修复方向: writer.rs 的 AppendFrames 应改为 INSERT OR REPLACE，或 supervisor 不预写 frame 等 OCR runner 处理完再写。

## 任务 5 — Bench 跑分

run dir: verification/bench_runs/2026-05-23T14-26-16Z
overall_pass_rate: 81.5%
completion_rate: 100.0%
latency_p50_ms: 286203
latency_p95_ms: 355457

dimensions:
  tool_call_correctness:  FAIL   2/6  mean=0.67
  evidence_grounding:     FAIL   1/6  mean=0.25
  time_anchor:            PASS   4/6  mean=1.00
  abstain_correctness:    PASS   6/6  mean=1.00
  tool_failure:           WARN   3/6  mean=0.25
  trace_integrity:        PASS   6/6  mean=1.00
  ocr_accuracy:           PASS   0/6 (all SKIP, 无 expected_ocr_text)
  info_retention:         FAIL   agent_query_api 未运行，timeline probe 连接失败

## 任务 6 — Compare vs 上次跑

vs run: verification/bench_runs/2026-05-23T10-31-06Z
overall_pass_rate delta: +7.6%
关键变化:
  - evidence_grounding: FAIL → FAIL (mean 0.00→0.25, Δpass=+1, Δfail=-1)
  - tool_call_correctness: FAIL → FAIL (mean 0.33→0.67, Δpass=+1, Δfail=-1)
  - tool_failure: PASS → WARN (mean 0.00→0.25, Δpass=+1, Δfail=+1)
  - ocr_accuracy: — → PASS (新增维度)
  - time_anchor: PASS → PASS (稳定)
  - trace_integrity: PASS → PASS (稳定)
  - info_retention: — → FAIL (bench 前关了 cozmio，agent_query_api 未启动)

## 发现的问题

### BUG-1: writer INSERT OR IGNORE 导致 OCR status 永远 pending
- 位置: writer.rs:61 `INSERT OR IGNORE INTO frames`
- 机制: supervisor 先写 frame (pending) → ocr_runner 尝试写回 (failed) → INSERT OR IGNORE 静默丢弃
- 影响: PaddleOCR 不可用时所有帧永远 pending，不会变成 failed
- 修复: 改为 `INSERT OR REPLACE` 或调整写入顺序

### BUG-2: info_retention bench 维度无法测试
- 原因: bench 前按计划关了 cozmio 进程释放端口，但 agent_query_api 也在 cozmio 进程里
- timeline probe 连接 127.0.0.1:9876 失败
- 修复: bench 流程应单独启动 agent_query_api，或 bench 本身内嵌 timeline 服务

## 个人结论

屏幕记忆数据采集层 **3/4 子系统已活**（video/segment/window-meta），OCR 因 writer INSERT OR IGNORE bug 未生效。下一步建议：(1) 修 writer.rs INSERT OR IGNORE → INSERT OR REPLACE 解锁 OCR；(2) bench 前保留 agent_query_api 进程以测 info_retention。
