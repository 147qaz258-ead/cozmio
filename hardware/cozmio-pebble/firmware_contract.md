# Cozmio Pebble D1 固件契约

设备原则：离开桌面端也能记录；连接 Cozmio 后增强。

## 模式

### 本地模式

- 设备独立保存 session。
- 主交互区可标记。
- 隐私拨键可关闭音频采集。
- 灯光/震动反馈状态。
- 本地状态页可查看设备状态和 session。

### 连接模式

- 桌面端通过 USB 或 Wi-Fi 拉取 session。
- 桌面端可以补充窗口、屏幕、slide 等事实。
- 桌面端可以生成复盘。
- 桌面端可以发送待确认动作，设备等待用户长按确认。

### 演示模式

- BLE HID 开启。
- 语音/桌面端命令可触发翻页。
- 主交互区仍以标记/确认为主，不变成多键遥控器。

## 输入映射

| 输入 | 动作 | 事件 |
|---|---|---|
| 主交互单击 | 标记当前时刻 | `mark_pressed` |
| 主交互双击 | 开始/暂停记录 | `record_toggle_pressed` |
| 主交互长按 | 确认待执行动作 | `approve_pressed` |
| 主交互超长按 | 结束 session | `session_end_requested` |
| 隐私拨键打开 | 允许音频采集 | `privacy_audio_enabled` |
| 隐私拨键关闭 | 停止音频采集 | `privacy_audio_disabled` |

## 事件 JSONL

每个事件一行 JSON。

必填字段：

```json
{
  "schema": "cozmio.pebble.event.v1",
  "device_id": "pebble-d1-dev-001",
  "session_id": "2026-06-02T12-00-00Z-pebble-d1-dev-001",
  "seq": 1,
  "ts_ms": 1760000000000,
  "event_type": "mark_pressed"
}
```

允许的事件类型：

- `session_started`
- `session_ended`
- `mark_pressed`
- `record_toggle_pressed`
- `approve_pressed`
- `session_end_requested`
- `privacy_audio_enabled`
- `privacy_audio_disabled`
- `audio_chunk_started`
- `audio_chunk_closed`
- `battery_status`
- `storage_status`
- `desktop_linked`
- `desktop_unlinked`
- `sync_started`
- `sync_completed`
- `sync_failed`
- `pending_action_received`
- `pending_action_approved`
- `pending_action_cancelled`
- `hid_action_sent`

可选字段：

- `raw_text`
- `confidence`
- `battery_percent`
- `storage_free_bytes`
- `audio_ref`
- `desktop_host`
- `host_app`
- `window_title`
- `slide_index`
- `pending_action_id`
- `hid_profile`
- `hid_key`

## 本地 API

启用 Wi-Fi 后，设备提供本地状态接口。

最小接口：

- `GET /status`
- `GET /sessions`
- `GET /sessions/{session_id}/events`
- `GET /sessions/{session_id}/timeline.md`
- `POST /session/start`
- `POST /session/end`
- `POST /sync/mark`

## 待确认动作

1. Cozmio 桌面端或本地服务发送待确认动作。
2. 设备灯光进入待确认状态。
3. 用户长按主交互区。
4. 设备写入 `pending_action_approved`。
5. 执行器才能执行动作。

模型文本永远不能替代用户实体确认。

## 固件里程碑

### FW-1：硬件读写

- 主交互输入。
- 隐私拨键。
- RGB LED。
- 震动马达。
- USB 串口日志。

### FW-2：事件和 session

- 事件 JSONL。
- session 开始/结束。
- 断电后读取最近 session。

### FW-3：音频

- INMP441 采集。
- 音频分片。
- 隐私关闭时停止采集。

### FW-4：连接

- Wi-Fi 状态页。
- USB 拉取。
- BLE 连接。
- 演示模式 HID。

### FW-5：同步

- 桌面端发现。
- session 拉取。
- 时间线生成。

