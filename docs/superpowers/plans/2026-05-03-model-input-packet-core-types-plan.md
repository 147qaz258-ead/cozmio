# Plan: ModelInputPacket Core Types

**日期**: 2026-05-03
**版本**: v0.1
**依赖**: 无（最先执行）
**并行度**: 完全独立，可最先执行

---

## Current Truth

- files inspected:
  - `cozmio/src-tauri/src/model_client.rs:45` — `build_prompt_with_context()` 直接接收 `process_context` 字符串 + `popup_context` 字符串，混在一起
  - `cozmio/src-tauri/src/prompt_context.rs:19` — `build_popup_context()` 直接拼接 `action_log_tail` + `process_context` + `competition_entries` 原始文本，无 Admission 控制
  - `cozmio/src-tauri/src/types.rs:101` — `NotificationPending { trace_id, token, content_text, user_how, created_at }` 缺少 `trigger_route/freshness/lineage_ref`
  - `cozmio/src-tauri/src/main_loop.rs:220` — `model_client.call_raw_with_context(&snapshot, &process_context, Some(&popup_context))` 直接传 snapshot+process_context，无 ModelInputPacket 包裹
  - `cozmio/src-tauri/src/window_monitor.rs:11` — `BufferedEntry` 只有 `window_title/process_name/timestamp`，无 `source` 标注

- existing entry points:
  - `ModelClient::call_raw_with_context()` at `model_client.rs:72` — 签名：`(snapshot: &WindowSnapshot, process_context: &ProcessContext, popup_context: Option<&str>) -> Result<ModelRawOutput, String>`
  - `build_popup_context()` at `prompt_context.rs:13` — 签名：`(logger, window_title, process_name, process_context, reminder_context) -> String`
  - `NotificationPending::new()` at `types.rs:109` — 签名：`(trace_id, content_text, user_how) -> Self`

---

## Implementation Shape

### RP-1: Create `Freshness` enum in `types.rs`

**文件**: `cozmio/src-tauri/src/types.rs`
**当前真相**: 无 Freshness 类型
**修改为**:
```rust
/// Freshness 一等概念 — 时间即语义，不是 timestamp 字段
#[derive(Debug, Clone, Copy, PartialEq, Eq, Serialize, Deserialize)]
pub enum Freshness {
    /// < 5 秒，当前状态
    Current,
    /// 5-30 秒，刚刚发生
    Recent,
    /// 30-120 秒，已