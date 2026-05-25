# Real-runtime chat E2E tests

跑一次 = 真打 ollama 验证 chat 端到端。**不依赖用户反馈**。

## 前置
- ollama serve 跑着
- `ollama pull qwen3-vl:4b` 已完成

## 跑
```
powershell -ExecutionPolicy Bypass -File verification/real_runtime_chat_e2e/run.ps1
```

## 看结果
- `last_run.json` — pass/fail + 耗时
- `last_run.log` — cargo test 完整输出

## 测试覆盖
- `provider::integration_health_check_against_real_ollama` — /api/tags 探活
- `provider::integration_chat_returns_nonempty_response` — 单轮 chat 返回非空
- `provider::integration_chat_with_tools_returns_tool_call_or_text` — 带 7 工具 spec 的 chat
- `reactor::integration_react_loop_with_real_ollama_and_mock_tools` — 完整 ReAct loop（含 mock screen_memory HTTP）

## 何时跑
- 每次改动 recall_agent / provider / reactor / model_call_coordinator 之后
- 改 num_ctx / num_predict / timeout 之后
- 升级 ollama 版本之后
- 切模型之后

## 退出码
- 0 = 全 PASS
- 非 0 = 至少 1 个 FAIL，看 last_run.log
