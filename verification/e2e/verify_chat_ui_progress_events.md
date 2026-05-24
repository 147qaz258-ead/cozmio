# E2E: Chat UI Progress Events Verification

## Pre-condition
- cozmio desktop app is running
- Ollama with qwen3-vl:4b is running

## Steps

1. Start cozmio
2. Open DevTools (Ctrl+Shift+I)
3. In console, paste:
   ```js
   window.__TAURI__.event.listen('recall_progress:debug', (e) => console.log('PROGRESS:', e.payload));
   ```
4. Switch to the chat panel (聊天)
5. Type a question like "现在屏幕上是什么" and send
6. Observe in console:
   - At least 3 `PROGRESS` events
   - Events follow order: `step_start` → `tool_call` → `tool_result` → ... → `final_answer`
7. Observe in chat panel:
   - The `.chat-progress-stream` area grows as events arrive
   - Tool names and results are visible
   - Final answer appears after progress completes

## Expected Events

| Kind | What it shows |
|------|---------------|
| `step_start` | `[step N] 思考中...` |
| `model_step_end` | `✓ 思考完成 (step N, Ntok)` |
| `tool_call` | `🔧 调用工具：tool_name 参数：{...}` |
| `tool_result` | `↳ tool_name ok=true/false 耗时Nms` |
| `final_answer` | (rendered by await path, not shown in progress) |

## Troubleshooting

- No events at all: Check ollama is running, check console for errors
- Only `step_start` then nothing: Model may be timing out (check `model_timeout_secs` in config)
- `tool_result ok=false` with `parse_failed`: The old binary bug — rebuild cozmio
