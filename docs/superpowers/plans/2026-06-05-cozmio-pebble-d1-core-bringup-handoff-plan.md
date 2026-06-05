# Cozmio Pebble D1 核心能力验证交接计划

日期：2026-06-05

输入设计文档：`docs/superpowers/specs/2026-06-02-cozmio-pebble-d1-hardware-design.md`

本计划用于把当前散件样机交给执行者继续验证。执行者目标不是重新设计硬件，而是在现有 ESP32-S3 + 两个开关 + INMP441 + MAX98357 的接线基础上，拿到可裁决的核心能力证据。

## 当前结论

- 主控板已确认是 ESP32-S3，烧录时识别为 `ESP32-S3 (QFN56)`，MAC 为 `cc:ba:97:12:7f:5c`。
- 当前有效烧录口是 `COM4`，设备描述为 `USB-Enhanced-SERIAL CH343`。
- `COM12` 是 Espressif 原生 USB CDC/JTAG 口，当前 Windows 状态为 Unknown，上传时无法打开。
- PlatformIO 已通过 `python -m pip install --user platformio` 安装。
- 默认环境 `esp32-s3-devkitc-1` 已编译成功。
- 固件已成功烧录到 `COM4` 两次。
- 串口监听 `COM4 115200` 没有收到 JSONL 输出。
- 当前阻塞点是启动日志链路，不是烧录链路。

## 当前固件改动事实

文件：`hardware/cozmio-pebble/firmware/pebble-d1/platformio.ini`

- 默认环境只保留 `Adafruit NeoPixel` 依赖。
- 默认环境已设置 `ARDUINO_USB_CDC_ON_BOOT=0`，目标是让 `Serial` 走 CH343 UART。
- BLE 环境仍存在，但 `t-vk/ESP32 BLE Keyboard@^0.3.3` 当前无法从 PlatformIO registry 安装。

文件：`hardware/cozmio-pebble/firmware/pebble-d1/src/ble_hid_mode.cpp`

- 未启用 `BLE_HID_ENABLED` 时，BLE 函数返回 `false`。
- 该处理保证默认核心验证不被 BLE 依赖挡住。

文件：`hardware/cozmio-pebble/firmware/pebble-d1/include/pebble_pins.h`

- 主按钮：GPIO4。
- 隐私开关：GPIO5。
- INMP441 BCLK：GPIO12。
- INMP441 LRCLK：GPIO13。
- INMP441 DATA：GPIO14。
- MAX98357 DIN：GPIO40。
- MAX98357 SD/EN：GPIO41。

文件：`hardware/cozmio-pebble/firmware/pebble-d1/src/main.cpp`

- 固件会输出 `firmware_ready`、`session_started`、`privacy_audio_enabled`、`privacy_audio_disabled`、`audio_input_started`、`audio_output_ready`、`audio_level` 等 JSONL 事件。
- 主按钮单击、双击、长按、超长按均会输出事件。

文件：`hardware/cozmio-pebble/firmware/pebble-d1/src/audio_input.cpp`

- I2S 使用同一组 BCLK/LRCLK，同时连接 INMP441 输入和 MAX98357 输出。
- `audio_poll` 输出音频峰值和 RMS。
- `audio_play_tone` 负责播放提示音。

## 当前接线表

| 模块 | 模块引脚 | ESP32-S3 引脚 | 电气说明 |
|---|---:|---:|---|
| 主按钮 | 一端 | GPIO4 | `INPUT_PULLUP`，按下接地 |
| 主按钮 | 另一端 | GND | 公共地 |
| 隐私开关 | 一端 | GPIO5 | `INPUT_PULLUP`，合上接地 |
| 隐私开关 | 另一端 | GND | 公共地 |
| INMP441 | VDD | 3V3 | 不接 5V |
| INMP441 | GND | GND | 公共地 |
| INMP441 | SCK/BCLK | GPIO12 | I2S 时钟 |
| INMP441 | WS/LRCLK | GPIO13 | I2S 左右声道时钟 |
| INMP441 | SD/DOUT | GPIO14 | 麦克风数据输入 |
| INMP441 | L/R | GND | 固定左声道 |
| MAX98357 | VIN/VCC | 5V | 使用 5V 时音量更稳 |
| MAX98357 | GND | GND | 必须和 ESP32 共地 |
| MAX98357 | BCLK/BCK | GPIO12 | 与 INMP441 共用 |
| MAX98357 | LRC/WS | GPIO13 | 与 INMP441 共用 |
| MAX98357 | DIN/SDIN | GPIO40 | 喇叭数据输出 |
| MAX98357 | SD/EN/SHDN | GPIO41 | 高电平启用功放 |
| MAX98357 | GAIN | 悬空 | 默认增益 |
| MAX98357 | SPK+ | 喇叭一端 | 不接 GND |
| MAX98357 | SPK- | 喇叭另一端 | 不接 GND |

## 验收证据

### 主路径证据

- 命令：`python -m platformio run`
- 期望：exit code 0，输出包含 `SUCCESS`
- 命令：`python -m platformio run -t upload --upload-port COM4`
- 期望：exit code 0，输出包含 `Chip is ESP32-S3`、`Hash of data verified`、`SUCCESS`
- 命令：`python -m platformio device monitor --port COM4 --baud 115200`
- 期望：复位后 5 秒内至少出现一行 JSONL，包含 `firmware_ready`

### 按键证据

- 操作：短按 GPIO4 对应主按钮一次。
- 期望串口事件：`mark_pressed`
- 操作：连续短按 GPIO4 对应主按钮两次。
- 期望串口事件：`record_toggle_pressed`
- 操作：长按 GPIO4 到触发反馈。
- 期望串口事件：`approve_pressed`
- 操作：超长按 GPIO4 到触发反馈。
- 期望串口事件：`session_end_requested`

### 隐私开关证据

- 操作：切换 GPIO5 对应隐私开关。
- 期望串口事件：`privacy_audio_enabled` 或 `privacy_audio_disabled`
- 隐私关闭时，后续不再输出新的 `audio_level`
- 隐私打开时，音频初始化成功后输出 `audio_input_started`

### 麦克风证据

- 操作：隐私打开，对着 INMP441 说话或拍手。
- 期望串口事件：连续输出 `audio_level`
- 判定：拍手后的 `peak` 高于安静状态，`rms` 高于安静状态

### 喇叭证据

- 操作：触发主按钮短按或双击。
- 期望现象：MAX98357 接的喇叭发出短提示音
- 期望串口事件：对应按钮事件同步出现

## RP-1：先恢复串口启动日志

**Current Truth**

- `COM4` 能烧录固件。
- `COM4` 监听没有收到启动日志。
- 默认环境已设置 `ARDUINO_USB_CDC_ON_BOOT=0`。
- 固件在 `setup()` 中调用 `Serial.begin(115200)`，后续通过 `Serial.println` 输出 JSONL。

**Implementation Shape**

1. 在 `setup()` 中 `Serial.begin(BAUD)` 后加入 2 秒内的启动探针：

```cpp
Serial.begin(BAUD);
delay(800);
Serial.println("{\"event_type\":\"boot_probe\",\"phase\":\"serial_ready\"}");
Serial.flush();
```

2. 保留现有 `firmware_ready` 事件。
3. 编译并烧录到 `COM4`。
4. 监听 `COM4 115200`。

**Key Path Tracing**

```
ESP32-S3 reset
→ setup()
→ Serial.begin(115200)
→ boot_probe
→ firmware_ready
→ session_started
→ button/audio/privacy events
```

**Risk → Detection**

| 风险 | 检测 |
|---|---|
| `Serial` 没有走 CH343 UART | `COM4` 无 `boot_probe`，但烧录仍成功 |
| 固件卡在后续初始化 | 有 `boot_probe`，无 `firmware_ready` |
| 波特率不一致 | `COM4 115200` 无可读 JSON，切换 74880/921600 后仍无 JSON |
| TX/RX 串口未接到 CH343 | 烧录成功但运行期 UART 无输出 |

**Acceptance Evidence**

- `python -m platformio run` exit code 0
- `python -m platformio run -t upload --upload-port COM4` exit code 0
- `python -m platformio device monitor --port COM4 --baud 115200` 出现 `boot_probe`

## RP-2：确认固件是否卡在初始化

**Current Truth**

- 固件初始化包含串口、GPIO、灯、存储、Wi-Fi 状态页、音频初始化。
- 监听无输出时，无法区分串口路径错误和初始化卡住。

**Implementation Shape**

在 `setup()` 的每个关键初始化点前后输出阶段探针：

```cpp
Serial.println("{\"event_type\":\"boot_probe\",\"phase\":\"gpio_begin\"}");
Serial.println("{\"event_type\":\"boot_probe\",\"phase\":\"storage_begin\"}");
Serial.println("{\"event_type\":\"boot_probe\",\"phase\":\"server_begin\"}");
Serial.println("{\"event_type\":\"boot_probe\",\"phase\":\"audio_begin\"}");
Serial.println("{\"event_type\":\"boot_probe\",\"phase\":\"setup_done\"}");
```

探针只允许记录机械阶段名，不加入语义判断字段。

**Key Path Tracing**

```
boot_probe serial_ready
→ gpio_begin
→ storage_begin
→ server_begin
→ audio_begin
→ setup_done
```

**Risk → Detection**

| 风险 | 检测 |
|---|---|
| SD 初始化拖住启动 | 最后一条日志停在 `storage_begin` |
| Wi-Fi 状态页拖住启动 | 最后一条日志停在 `server_begin` |
| I2S 初始化失败 | 出现 `audio_begin_failed` 或停在 `audio_begin` |
| 初始化全部完成但循环无事件 | 出现 `setup_done`，无后续事件 |

**Acceptance Evidence**

- 监听输出至少包含 `serial_ready`
- 监听输出包含 `setup_done`
- 若无 `setup_done`，最后一条 `boot_probe.phase` 即为下一步修复入口

## RP-3：验证两个开关

**Current Truth**

- GPIO4 和 GPIO5 使用内部上拉。
- 按钮和开关另一端必须接 GND。

**Implementation Shape**

1. 串口已出现 `setup_done` 后执行。
2. 短按 GPIO4。
3. 双击 GPIO4。
4. 长按 GPIO4。
5. 超长按 GPIO4。
6. 切换 GPIO5。

**Key Path Tracing**

```
button physical state
→ GPIO input
→ debounce/click classifier
→ emit_event()
→ Serial JSONL
→ optional tone/vibration feedback
```

**Risk → Detection**

| 风险 | 检测 |
|---|---|
| 按钮接到 3V3 而非 GND | 按下无事件或状态反向 |
| GPIO4/GPIO5 接反 | 主按钮触发隐私事件，隐私开关触发按钮事件 |
| 接触不稳 | 单次操作出现多条重复事件 |

**Acceptance Evidence**

- GPIO4 单击输出 `mark_pressed`
- GPIO4 双击输出 `record_toggle_pressed`
- GPIO4 长按输出 `approve_pressed`
- GPIO4 超长按输出 `session_end_requested`
- GPIO5 切换输出隐私状态事件

## RP-4：验证 INMP441 音频输入

**Current Truth**

- INMP441 使用 GPIO12/GPIO13/GPIO14。
- INMP441 的 L/R 接 GND，固定左声道。
- 固件读取 32-bit I2S 样本并计算 `peak` 和 `rms`。

**Implementation Shape**

1. 保持隐私开关为音频允许状态。
2. 确认串口输出 `audio_input_started`。
3. 安静 5 秒，记录 `audio_level` 的 `peak` 和 `rms`。
4. 对着麦克风说话 5 秒。
5. 拍手 3 次。
6. 记录三段数值差异。

**Key Path Tracing**

```
air sound
→ INMP441
→ I2S DATA GPIO14
→ audio_poll()
→ AudioStats
→ audio_level JSONL
```

**Risk → Detection**

| 风险 | 检测 |
|---|---|
| VDD 接错 | 无 `audio_level` 或数值恒定 |
| BCLK/LRCLK 接反或断线 | `audio_begin_failed` 或 `audio_level` 恒定 |
| DATA 接错 | `audio_level` 恒定为 0 或异常固定值 |
| 声道选择错误 | L/R 改接 3V3 后数值变化 |

**Acceptance Evidence**

- 隐私打开后出现 `audio_input_started`
- 连续输出 `audio_level`
- 拍手时 `peak` 高于安静状态
- 说话时 `rms` 高于安静状态

## RP-5：验证 MAX98357 音频输出

**Current Truth**

- MAX98357 与 INMP441 共用 GPIO12/GPIO13。
- MAX98357 DIN 接 GPIO40。
- MAX98357 SD/EN 接 GPIO41。
- 喇叭接 SPK+ 和 SPK-，不接 GND。

**Implementation Shape**

1. 烧录含 `audio_play_tone` 的固件。
2. 开机后确认 `audio_output_ready`。
3. 单击主按钮。
4. 双击主按钮。
5. 听喇叭是否有短提示音。

**Key Path Tracing**

```
button event
→ audio_play_tone()
→ I2S TX GPIO40
→ MAX98357
→ SPK+/SPK-
→ audible beep
```

**Risk → Detection**

| 风险 | 检测 |
|---|---|
| MAX98357 未启用 | GPIO41 拉高后才有声音 |
| VIN 电压不足 | 3V3 可弱声，5V 可增强 |
| 喇叭接错到 GND | 无声或发热，立即断电重接 |
| DIN 接错 | `audio_output_ready` 存在但无声音 |

**Acceptance Evidence**

- 串口出现 `audio_output_ready`
- 主按钮触发事件时喇叭有可听提示音
- 切换 VIN 到 5V 后声音幅度增加

## RP-6：写入验证记录

**Current Truth**

- 当前计划用于硬件交接，不要求进入 Cozmio 主线 M1/M2/M3。
- 硬件验证需要留下可复盘证据。

**Implementation Shape**

验证完成后，新建或更新：

`hardware/cozmio-pebble/bringup_log_2026-06-05.md`

内容必须包含：

- 板子型号。
- 串口号。
- 固件 commit 或工作树说明。
- 接线照片文件名。
- 编译命令和结果。
- 烧录命令和结果。
- 串口日志摘录。
- 按键验证结果。
- 隐私开关验证结果。
- INMP441 验证结果。
- MAX98357 验证结果。
- 未通过项和下一步入口。

**Acceptance Evidence**

- 文件 `hardware/cozmio-pebble/bringup_log_2026-06-05.md` 存在。
- 文件中包含 `firmware_ready` 或 `boot_probe` 日志摘录。
- 文件中每个模块都有“通过/未通过”结果。

## 执行顺序

1. 执行 RP-1，先拿到 `boot_probe`。
2. 若 RP-1 无输出，检查 CH343 串口运行期 TX/RX、USB CDC 设置、板子复位后的端口枚举。
3. 若 RP-1 有输出但无 `firmware_ready`，执行 RP-2。
4. 串口启动日志稳定后执行 RP-3。
5. 按键稳定后执行 RP-4。
6. 麦克风稳定后执行 RP-5。
7. 全部结果写入 RP-6 的 bringup log。

## 不在本次范围

- BLE HID 翻页。
- 桌面端同步。
- 外壳建模。
- PCB 绘制。
- 电池充放电完整验证。
- microSD 长时间音频保存。
- Wi-Fi 状态页 UI 优化。

## A-F 自检

- A 输入完整：已引用 D1 设计锚点。
- B Current Truth 真实：基于本轮编译、烧录、监听结果和当前固件文件。
- C 数据流闭环：每个 RP 从物理输入或启动流程追踪到串口或声音输出。
- D 风险映射：每个 RP 都有检测表。
- E 口子词清零：本计划不把决策留给执行者。
- F 验证可机械执行：验收均为命令、串口日志、声音现象、记录文件。
