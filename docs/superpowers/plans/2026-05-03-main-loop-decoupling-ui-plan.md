# Plan: Main Loop 5-Flow Decoupling + Desktop Embedded Confirmation Panel

**日期**: 2026-05-03
**版本**: v0.1
**依赖**: `2026-05-03-model-input-packet-core-types-plan.md`（NotificationPending 增强字段）
**并行度**: 与 Context Admission 计划互不冲突，可独立执行

---

## Current Truth

- files inspected:
  - `cozmio/src-tauri/src/main_loop.rs:82-108` — 当前 is_waiting 分支：60 秒内 `sleep + continue`，完全停止窗口检测
    ```rust
    if is_waiting {
        // 60 秒内：sleep + continue = 完全停止观察
        thread::sleep(poll_interval);
        continue;
    }
    ```
  - `cozmio/src-tauri/src/notification_manager.rs:22` — `send_confirmation_notification()` 直接发送 Toast，不区分 trigger_route / freshness
  - `cozmio/src-tauri/src/ui_state.rs:48` — `PendingConfirmationInfo { trace_id, task_text, user_how, source_window, source_process, created_at, process_context }` — 无 trigger_route / freshness / lineage_ref
  - `cozmio/src-tauri/src/types.rs:101` — `NotificationPending { trace_id, token, content_text, user_how, created_at }` — 无 trigger_route/freshness
  - 设计文档 Section 7: 桌面端内嵌确认面板设计，显示：task_text + source_window + freshness badge + trigger_route badge

- existing entry points:
  - `send_confirmation_notification()` at `notification_manager.rs:14`
  - `store_pending_confirmation_safe()` at `commands.rs`

---

## Implementation Shape

### RP-1: Replace `is_waiting` sleep+continue with observe-only loop

**文件**: `cozmio/src-tauri/src/main_loop.rs:82-108`
**当前真相**:
```rust
if is_waiting {
    if pending {
        let age_secs = chrono::Utc::now().timestamp() - pc.created_at;
        if age_secs > 60 {
            // 超时清除
            store_pending_confirmation_safe(&app_handle, None);
            continue;
        }
    }
    // 60 秒内：sleep + continue = 完全停止观察
    thread::sleep(poll_interval);
    continue;
}
```

**修改为**:
```rust
if is_waiting {
    // === 观察流继续（始终运行，不阻塞）===
    // 即使有 pending，也继续捕获窗口变化
    let snapshot = match monitor.capture() {
        Ok(s) => s,
        Err(e) => {
            log::warn!("Pending capture failed: {}", e);
            thread::sleep(poll_interval);
            continue;
        }
    };

    // 构建 context_signals（用于后续决策和 UI 显示）
    let competition_context = build_activity_context_sync(&app_handle, &snapshot);
    let signals = build_context_signals(&snapshot, &competition_context);

    // 检查 pending 是否过期
    if pending {
        let state = app_handle.state::<AppState>();
        let pc = state.pending_confirmation.read().unwrap().clone();
        if let Some(ref p) = pc {
            let age_secs = chrono::Utc::now().timestamp() - p.created_at;
            if age_secs > 60 {
                log::warn!("[MAIN_LOOP] Pending expired after {}s, clearing", age_secs);
                let _ = commands::store_pending_confirmation_safe(&app_handle, None);
                let _ = commands::store_current_task_safe(&app_handle, None);
                let _ = commands::store_relay_execution_safe(&app_handle, None);
            }
        }
    }

    // 更新 UI 显示 pending 状态 + 窗口变化 + signals（观察流继续）
    emit_state_update_with_pending_context(&app_handle, &snapshot, &signals);
    set_tray_state(&app_handle, TrayState::Idle);
    th