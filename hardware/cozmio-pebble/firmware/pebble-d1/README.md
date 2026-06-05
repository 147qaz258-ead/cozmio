# Cozmio Pebble D1 固件

这是 D1 模块样机的第一版固件工程。目标是先跑通硬件内容，而不是先做外壳。

## 当前已实现

- 主交互按键。
- 隐私拨键。
- RGB LED 状态。
- 震动反馈。
- 串口 JSONL 事件输出。
- INMP441 音频采集。
- MAX98357 提示音输出。
- session_started。
- privacy_audio_enabled / privacy_audio_disabled。
- mark_pressed。
- record_toggle_pressed。
- approve_pressed。
- session_end_requested。
- battery_status。
- audio_level。
- audio_output_ready。

## 默认接线

见：

- `../../pinmap.md`

默认：

- 主交互按键：GPIO4，按下接 GND。
- 隐私拨键：GPIO5，关闭侧接 GND。
- RGB LED：GPIO38。
- 震动马达：GPIO17，经 MOS 管/三极管驱动。
- 电池 ADC：GPIO1，分压后接入。
- 充电状态 CHRG：GPIO2，可选。
- 充满状态 STDBY：GPIO21，可选。

INMP441：

- SCK：GPIO12。
- WS：GPIO13。
- SD：GPIO14。
- L/R：GND。

MAX98357：

- BCLK：GPIO12。
- LRC：GPIO13。
- DIN：GPIO40。
- SD/EN：GPIO41。
- SPK+ / SPK-：只接喇叭两端。

## 开发环境

推荐 PlatformIO。

```powershell
cd hardware/cozmio-pebble/firmware/pebble-d1
pio run
pio run -t upload
pio device monitor
```

如果你不用 PlatformIO，也可以把 `src/main.cpp` 和 `include/pebble_pins.h` 迁到 Arduino IDE。

## 串口事件示例

```json
{"schema":"cozmio.pebble.event.v1","device_id":"pebble-d1-dev-001","session_id":"boot-801-pebble-d1-dev-001","seq":1,"ts_ms":804,"event_type":"session_started"}
```

## 下一步固件

1. 接 INMP441，确认能采到音频帧。
2. 接 microSD，把 JSONL 从串口改为串口 + 文件双写。
3. 做 Wi-Fi 状态页。
4. 做 USB/Wi-Fi session 拉取。
5. 再接 Cozmio 桌面端。
