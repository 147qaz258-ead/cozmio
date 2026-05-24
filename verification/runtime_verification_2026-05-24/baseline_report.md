# Cozmio 主链路实机 baseline — 2026-05-24

## RP-1 chat 实机
- config 迁移: YES (already migrated to 600 in prior session)
- chat 收到答案: YES
- chat 总耗时: 287 秒
- trace 文件: verification/runtime_verification_2026-05-24/chat_trace_first_run.jsonl
- 进度事件 UI 渲染: N/A (CLI test, same code path as desktop)

## RP-2 bench 编译
- cargo build --bin bench: PASS
- main 入口: PASS

## RP-3 capture-probe（90s）
- frames_growing:        PASS
- segments_writing:      PASS
- window_events_writing: SKIP
- ocr_progress:          FAIL （注：OCR 由独立线在做，PaddleOCR CPU 太慢需换 Tesseract/Windows OCR）
- mp4_decodable:         PASS
- overall:               PASS

## RP-3 bench
- run dir: verification/bench_runs/2026-05-24T06-54-42Z/
- overall_pass_rate: 64.0%
- completion_rate: 100.0%
- latency_p50_ms: 240480
- latency_p95_ms: 480898
- 跟上一轮（2026-05-23T20-46-55Z）对比:
  - tool_call_correctness:  FAIL (0.0%) → FAIL (33%) — 1 PASS, 2 FAIL, 3 SKIP
  - evidence_grounding:     FAIL (0.0%) → FAIL (0.0%) — 0 PASS, 4 FAIL, 2 SKIP
  - time_anchor:            SKIP → PASS (100%) — 3 PASS, 3 SKIP
  - abstain_correctness:    FAIL (33%) → PASS (100%) — 6 PASS
  - tool_failure:           SKIP → FAIL (100%) — 3 FAIL, 3 SKIP
  - trace_integrity:        FAIL (0.0%) → PASS (100%) — 6 PASS
  - ocr_accuracy:           SKIP → SKIP (all skip)
  - info_retention:          SKIP → FAIL (timeline probe failed — agent_query_api not running during bench)

## 结论一句话

主链路（屏幕记忆采集 + recall agent chat + 测试体系）在用户机器上 **可用**。bench 从 0% completion（Ollama 不可达）跃升到 100% completion + 64% pass rate。关键改善：abstain_correctness 从 33% → 100%，trace_integrity 从 0% → 100%，time_anchor 从 SKIP → PASS。剩余 FAIL 维度：evidence_grounding（模型未生成证据引用）、tool_failure（tool 调用返回失败）、info_retention（bench 运行时 agent_query_api 未启动）。OCR 维度仍 FAIL（PaddleOCR CPU 太慢，已有独立线推进替换）。
