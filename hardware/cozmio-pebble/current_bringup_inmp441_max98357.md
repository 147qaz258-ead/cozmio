# 当前接线验证：两个开关 + INMP441 + MAX98357

日期：2026-06-05

## 当前目标

验证你已经接好的模块能力：

- 两个开关能产生事件。
- INMP441 能收音并输出音量变化。
- MAX98357 能推小喇叭发提示音。

本轮不验证：

- SD 卡。
- 电池。
- Wi-Fi 状态页稳定性。
- BLE HID。
- 外壳。
- PCB。

## 固定接线

### 两个开关

主交互开关：

```text
一端 -> GPIO4
另一端 -> GND
```

隐私开关：

```text
一端 -> GPIO5
另一端 -> GND
```

如果你用的是普通按键临时代替隐私拨键：

- 松开 = 允许音频。
- 按下 = 隐私关闭。

### INMP441

```text
INMP441 VDD  -> 3V3
INMP441 GND  -> GND
INMP441 SCK  -> GPIO12
INMP441 WS   -> GPIO13
INMP441 SD   -> GPIO14
INMP441 L/R  -> GND
```

### MAX98357

```text
MAX98357 VIN/VCC -> 5V 或 3V3
MAX98357 GND     -> GND
MAX98357 BCLK    -> GPIO12
MAX98357 LRC/WS  -> GPIO13
MAX98357 DIN     -> GPIO40
MAX98357 SD/EN   -> GPIO41
MAX98357 GAIN    -> 悬空
SPK+             -> 喇叭一端
SPK-             -> 喇叭另一端
```

注意：

- INMP441 和 MAX98357 共用 `GPIO12/GPIO13` 时钟。
- INMP441 数据进 ESP32：`GPIO14`。
- MAX98357 数据出 ESP32：`GPIO40`。
- 喇叭只接 `SPK+ / SPK-`，不要接 GND。

## 固件行为

当前固件文件：

- `firmware/pebble-d1/src/audio_input.cpp`
- `firmware/pebble-d1/src/main.cpp`

启动后：

- 串口输出 `firmware_ready`。
- 串口输出 `session_started`。
- 如果隐私开关为允许，输出 `audio_input_started` 和 `audio_output_ready`。
- MAX98357 播放一声短提示音。

主交互单击：

- 串口输出 `mark_pressed`。
- MAX98357 播放一声较高提示音。

主交互双击：

- 串口输出 `record_toggle_pressed`。
- MAX98357 播放两声提示音。

主交互长按：

- 串口输出 `approve_pressed`。
- MAX98357 播放确认提示音。

隐私开关关闭：

- 串口输出 `privacy_audio_disabled`。
- 音频采集停止。

隐私开关打开：

- 串口输出 `privacy_audio_enabled`。
- 音频采集恢复。

## 音频验证

打开串口监视器后，对着 INMP441 说话、拍手或敲桌子。

期望看到：

```json
{"event_type":"audio_level","peak":1234,"rms":56.7}
```

判断：

- 安静时 `peak/rms` 较低。
- 说话或拍手时 `peak/rms` 明显上升。
- 隐私关闭后，不再出现 `audio_level`。

## 常见问题

### 有 audio_level，但喇叭不响

检查：

- MAX98357 VIN/VCC 是否供电。
- MAX98357 GND 是否和 ESP32 共地。
- DIN 是否接 GPIO40。
- SD/EN 是否接 GPIO41 或 3V3。
- 喇叭是否只接 SPK+ / SPK-。

### 喇叭响，但 audio_level 没变化

检查：

- INMP441 是否接 3V3。
- INMP441 SCK/WS/SD 是否接 GPIO12/13/14。
- L/R 是否接 GND。
- 麦克风孔是否被挡住。

### 一接 MAX98357 后 INMP441 不工作

先断开 MAX98357，只保留 INMP441。

如果 INMP441 单独正常，再接 MAX98357：

- 保留共地。
- BCLK/LRC 线尽量短。
- MAX98357 供电不要从不稳定的 3V3 小电流口硬拉大音量。

### 喇叭噪音很大

- 先降低音量：固件中 `audio_input.cpp` 的 `amp = 9000000` 可改小。
- 缩短 BCLK/LRC/DIN 线。
- MAX98357 尽量用 5V 稳定供电。

