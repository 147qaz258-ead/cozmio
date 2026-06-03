# Cozmio Pebble D1 台架点亮报告

日期：2026-06-03
状态：台架固件就绪，等待物理接线验证

## 台架验证状态

| 验证项 | 状态 | 说明 |
|---|---|---|
| P0: 引脚一致性 | **PASS** | `pebble_d1_pinmap_check.ps1` exit 0，14 个 GPIO 三文件一致 |
| P1: 固件编译 | **待验证** | `pio run` exit 0 待物理机执行 |
| P2: 事件闭环 | **待验证** | 串口事件 `session_started` / `mark_pressed` / `approve_pressed` / `privacy_audio_disabled` |
| P3: 音频采集 | **待验证** | `audio_level` 事件在说话时 RMS 上升 |
| P4: 存储写入 | **待验证** | microSD 出现 `events.jsonl` |
| P5: 电池状态 | **待验证** | `battery_status` 包含 `vbat` 和 `percent_bucket` |
| P6: Wi-Fi 状态页 | **待验证** | 手机连接 AP 后访问 `/status` 返回 JSON |
| P7: BLE HID | **待验证** | BLE 设备名 `Cozmio Pebble D1`，配对后可翻页 |

## 固件模块清单

| 模块 | 文件 | 功能 |
|---|---|---|
| 主程序 | `src/main.cpp` | 事件循环、按键/拨键处理、LED/马达反馈 |
| 音频 | `src/audio_input.cpp` | INMP441 I2S 采集、RMS 计算 |
| 存储 | `src/session_store.cpp` | microSD JSONL 写入 |
| 电源 | `src/power_status.cpp` | ADC 读取、电压转换、充电状态 |
| Wi-Fi | `src/local_status_server.cpp` | AP 模式、HTTP /status 端点 |
| BLE | `src/ble_hid_mode.cpp` | BLE HID 键盘（翻页） |

## 引脚验证

```
PASS pinmap_consistent
  Checked 14 required GPIOs across 3 files
  Strapping pins (0/3/45/46): clean
  RGB LED: GPIO38 confirmed
```

## 下一步

1. 物理接线（按 `wiring_table_d1.md` W01-W12）
2. `pio run` 编译固件
3. `pio run -t upload` 上传到 ESP32-S3
4. `pio device monitor` 查看串口事件
5. 逐项验证 P1-P7
6. 记录实测结果到本报告
