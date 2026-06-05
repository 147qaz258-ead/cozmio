# Cozmio Pebble D1 台架点亮与 PCB 准备计划

日期：2026-06-03

## 计划输入

Spec：

- `docs/superpowers/specs/2026-06-02-cozmio-pebble-d1-hardware-design.md`

产品类型：

- Agent 系统型。

计划分级：

- Tier 2。原因：本计划涉及硬件台架、固件事件协议、音频、存储、电源、连接、桌面端同步和 PCB 前冻结。

## Flywheel 状态

- `claude-progress.txt`：存在。当前焦点为 Stage 1 Plan 15，Pebble D1 不在当前主线焦点内。
- `feature_list.json`：存在，文件长度 178988 字节。
- `verification/last_result.json`：存在，最近结果为 Stage 1 Plan 14 `pass_static`。
- Git 状态：工作树存在大量非 Pebble 改动，本计划执行时只触碰 `hardware/cozmio-pebble/`、后续桌面同步 RP 明确列出的 Cozmio 文件、验证产物文件。

## Spec 决策摘要

已锁定：

- 第一代硬件为 Cozmio Pebble D1。
- 定位为随身事实采集、物理确认、Cozmio 同步入口。
- 被放弃的主 framing：AI 演示遥控器、AI 录音豆。
- 被后置的方向：Operator Box。
- 硬件做能力底座，全天候、会议、演示、桌面联动由软件模式定义。
- D1 主控：ESP32-S3-DevKitC-1 或 ESP32-S3-Zero。
- D2 PCB 目标主控：ESP32-S3-WROOM-1-N16R8。
- D1 外设：INMP441、WS2812B/SK6812、10 mm 震动马达、microSD、LiPo、TP4056。

## Current Truth

### 硬件文档状态

- `hardware/cozmio-pebble/README.md` 已列出主文档、接线顺序、固件引脚文件。
- `hardware/cozmio-pebble/module_table_d1.md` 已固定 D1 模块：M01-M12。
- `hardware/cozmio-pebble/pinmap.md` 已固定引脚：GPIO4、GPIO5、GPIO38、GPIO17、GPIO1、GPIO2、GPIO21、GPIO12、GPIO13、GPIO14、GPIO10、GPIO11、GPIO15、GPIO16、GPIO6、GPIO7、GPIO8、GPIO9。
- `hardware/cozmio-pebble/wiring_table_d1.md:24` 定义 W01 主按键到 GPIO4。
- `hardware/cozmio-pebble/wiring_table_d1.md:33` 定义 W03 隐私拨键到 GPIO5。
- `hardware/cozmio-pebble/wiring_table_d1.md:42` 定义 W05 RGB 供电。
- `hardware/cozmio-pebble/wiring_table_d1.md:54` 定义 W08 马达驱动 GPIO17。
- `hardware/cozmio-pebble/wiring_table_d1.md:73` 定义 W13 INMP441 供电。
- `hardware/cozmio-pebble/wiring_table_d1.md:86` 定义 W19 microSD 供电。
- `hardware/cozmio-pebble/wiring_table_d1.md:97` 定义 W25 LiPo 到 TP4056。
- `hardware/cozmio-pebble/wiring_table_d1.md:110` 定义 W31 电池 ADC 分压。
- `hardware/cozmio-pebble/wiring_table_d1.md:119` 定义 W33 充电状态。

### 固件状态

- `hardware/cozmio-pebble/firmware/pebble-d1/platformio.ini` 使用 PlatformIO，env 为 `esp32-s3-devkitc-1`，依赖 `Adafruit NeoPixel`。
- `hardware/cozmio-pebble/firmware/pebble-d1/include/pebble_pins.h:6` 定义主按键 GPIO4。
- `hardware/cozmio-pebble/firmware/pebble-d1/include/pebble_pins.h:7` 定义隐私拨键 GPIO5。
- `hardware/cozmio-pebble/firmware/pebble-d1/include/pebble_pins.h:8` 定义 RGB GPIO38。
- `hardware/cozmio-pebble/firmware/pebble-d1/include/pebble_pins.h:9` 定义震动 GPIO17。
- `hardware/cozmio-pebble/firmware/pebble-d1/include/pebble_pins.h:10` 定义电池 ADC GPIO1。
- `hardware/cozmio-pebble/firmware/pebble-d1/include/pebble_pins.h:15` 到 `:17` 定义 INMP441 I2S 引脚。
- `hardware/cozmio-pebble/firmware/pebble-d1/include/pebble_pins.h:20` 到 `:23` 定义 microSD SPI 引脚。
- `hardware/cozmio-pebble/firmware/pebble-d1/src/main.cpp:43` 已有 `emit_event`，串口输出 JSONL。
- `hardware/cozmio-pebble/firmware/pebble-d1/src/main.cpp:59` 已有 `emit_battery_status`，读取 ADC 原始值。
- `hardware/cozmio-pebble/firmware/pebble-d1/src/main.cpp:77` 已有 `privacy_audio_enabled`。
- `hardware/cozmio-pebble/firmware/pebble-d1/src/main.cpp:90` 已有隐私拨键事件处理。
- `hardware/cozmio-pebble/firmware/pebble-d1/src/main.cpp:124` 已有主按键单击、双击、长按、超长按处理。
- `hardware/cozmio-pebble/firmware/pebble-d1/src/main.cpp:187` 已有 `setup` 初始化。
- `hardware/cozmio-pebble/firmware/pebble-d1/src/main.cpp:213` 已有 `loop`。

### 未完成事实

- 本机没有 `pio` / `platformio` 命令，当前会话无法本地编译固件。
- INMP441 采集代码尚未实现。
- microSD 文件写入尚未实现。
- LiPo/TP4056 台架运行尚未验证。
- Wi-Fi 状态页尚未实现。
- BLE HID 尚未实现。
- Cozmio 桌面端硬件同步尚未实现。
- PCB 原理图和 PCB layout 尚未创建。

## Acceptance Evidence

### 主路径 → 验收证据

Spec 画面：

- 用户佩戴或放置 Pebble D1。
- 用户打开隐私拨键，设备灯光显示允许记录。
- 用户轻敲设备保存现场标记。
- 用户回到电脑旁，Cozmio 桌面端拉取 session。
- 桌面端显示时间线、标记点、隐私状态变化和音频片段引用。
- 用户基于这些事实继续问 Cozmio。

计划证据：

- 固件编译：`pio run` exit code 0。
- 固件上传：`pio run -t upload` exit code 0。
- 串口事件：`pio device monitor` 中出现 `session_started`、`privacy_audio_enabled`、`mark_pressed`、`approve_pressed`。
- 音频证据：`audio_rms` 事件在说话时数值上升，隐私关闭后停止输出。
- 存储证据：microSD 根目录出现 `sessions/<session_id>/events.jsonl`，文件包含 `mark_pressed` 和 `privacy_audio_disabled`。
- 同步证据：Cozmio 本地硬件目录出现 `hardware_sessions/<device_id>/<session_id>/events.jsonl` 和 `timeline.md`。
- 复盘证据：`timeline.md` 包含标记、隐私切换、电池事件、音频引用。

### 边界场景 → 验收证据

- 没有桌面端：拔掉 USB，仅电池供电，microSD 上仍出现 session JSONL。
- 没有网络：Wi-Fi 不连接时，串口和 microSD 写入保持正常。
- 隐私关闭：拨到关闭位后串口出现 `privacy_audio_disabled`，音频分片停止新增。
- 电量低：用可调电源或分压模拟低电量，串口出现 `battery_status` 且状态页显示低电量字段。

### 失败场景 → 验收证据

- 存储满：使用满卡或只读卡，串口出现 `storage_status` 或 `storage_write_failed`，设备继续记录非音频状态事件。
- 同步失败：关闭桌面端同步服务后执行拉取，命令返回非 0，设备端 session 文件保留。
- agent 动作未确认：向设备写入 pending action 后，不长按主交互区，桌面端不执行动作；长按后出现 `pending_action_approved`。

### 不属于 D1 → 不在验收范围

- HDMI 输入。
- 投影模块。
- 本地大模型。
- 完整双麦降噪。
- 量产级超小外观。
- Operator Box。

## RP 列表

### RP-0：台架接线冻结与固件引脚一致性

**Current Truth**

- `pinmap.md`、`wiring_table_d1.md`、`pebble_pins.h` 均存在。
- `pebble_pins.h` 已按 D1 接线定义 GPIO4、GPIO5、GPIO38、GPIO17、GPIO1、GPIO2、GPIO21、GPIO12、GPIO13、GPIO14、GPIO10、GPIO11、GPIO15、GPIO16。
- `wiring_table_d1.md` 已定义 W01-W34。

**Implementation Shape**

```text
1. 对 `pinmap.md`、`wiring_table_d1.md`、`pebble_pins.h` 做一致性表。
2. 增加 `verification/hardware/pebble_d1_pinmap_check.ps1`：
   - 检查 GPIO4/5/38/17/1/2/21/12/13/14/10/11/15/16 同时出现在三处。
   - 检查 GPIO0/GPIO3/GPIO45/GPIO46 未被外设使用。
   - 检查 RGB 文档与固件均为 GPIO38。
3. `README.md` 加入该脚本作为接线前检查。
```

**Key Path Tracing**

```text
pinmap.md + wiring_table_d1.md + pebble_pins.h
  → pebble_d1_pinmap_check.ps1
  → PASS 后进入第一轮接线
```

**Risk → Detection**

| 风险 | 检测 |
|---|---|
| 文档和固件引脚漂移 | `pebble_d1_pinmap_check.ps1` exit code 1 |
| 启动敏感脚被使用 | 脚本扫描 GPIO0/GPIO3/GPIO45/GPIO46 命中 |
| RGB 仍接旧 GPIO18 | 脚本扫描 GPIO18 命中 |

**Acceptance Evidence**

- [ ] `powershell -NoProfile -ExecutionPolicy Bypass -File verification/hardware/pebble_d1_pinmap_check.ps1` exit code 0。
- [ ] 脚本输出 `PASS pinmap_consistent`。

### RP-1：第一轮台架事件闭环

**Current Truth**

- `main.cpp:43` 已有 `emit_event`。
- `main.cpp:90` 已有隐私拨键处理。
- `main.cpp:124` 已有主按键处理。
- `main.cpp:187` 初始化按键、拨键、震动、RGB。
- `platformio.ini` 已有 `esp32-s3-devkitc-1` 环境。

**Implementation Shape**

```cpp
// 保持现有事件名：
session_started
privacy_audio_enabled
privacy_audio_disabled
mark_pressed
record_toggle_pressed
approve_pressed
session_end_requested
battery_status

// 增加可选 compile-time 自检输出：
emit_event("firmware_ready");
```

执行者按 `wiring_table_d1.md` 第一轮接线：

- W01-W12。

**Key Path Tracing**

```text
GPIO4/GPIO5/GPIO38/GPIO17
  → main.cpp setup/loop
  → emit_event JSONL
  → Serial monitor
  → 人工对照灯光/震动
```

**Risk → Detection**

| 风险 | 检测 |
|---|---|
| PlatformIO 编译失败 | `pio run` exit code 非 0 |
| 按键抖动导致多事件 | 单击 10 次，`mark_pressed` 行数不等于 10 |
| 隐私拨键方向反 | 拨到关闭位后灯不是红色，串口没有 `privacy_audio_disabled` |
| 马达驱动错误 | 串口有事件但无震动 |

**Acceptance Evidence**

- [ ] `cd hardware/cozmio-pebble/firmware/pebble-d1; pio run` exit code 0。
- [ ] `pio run -t upload` exit code 0。
- [ ] 串口出现 `session_started`。
- [ ] 主按键单击 10 次，串口出现 10 行 `mark_pressed`。
- [ ] 隐私拨键关闭，串口出现 `privacy_audio_disabled`，灯为红色。
- [ ] 长按主交互区，串口出现 `approve_pressed`，马达震动。

### RP-2：INMP441 音频采集

**Current Truth**

- `pebble_pins.h:15` 到 `:17` 已定义 I2S 引脚。
- `wiring_table_d1.md:73` 到 `:78` 已定义 W13-W18。
- 固件尚未包含 I2S 初始化和采集。

**Implementation Shape**

```cpp
// 新增 audio_input.h / audio_input.cpp
bool audio_begin();
bool audio_poll(AudioStats* stats);

struct AudioStats {
  uint32_t frame_index;
  int32_t peak;
  float rms;
};

// loop 中：
if (privacy_audio_enabled()) {
  if (audio_poll(&stats)) emit_audio_level(stats);
}
```

事件：

- `audio_input_started`
- `audio_level`
- `audio_input_stopped`

**Key Path Tracing**

```text
INMP441 W13-W18
  → ESP32-S3 I2S GPIO12/13/14
  → audio_poll
  → audio_level JSONL
  → 隐私拨键关闭时 audio_poll 停止
```

**Risk → Detection**

| 风险 | 检测 |
|---|---|
| 麦克风供电错误 | `audio_input_started` 后 `peak=0` 持续 |
| I2S 引脚错 | `audio_begin_failed` |
| 隐私关闭仍采集 | 拨关闭后仍出现 `audio_level` |
| 音频噪声来自马达 | 马达震动期间 RMS 异常，记录到验证表 |

**Acceptance Evidence**

- [ ] `pio run` exit code 0。
- [ ] 串口出现 `audio_input_started`。
- [ ] 对麦克风说话 5 秒，`audio_level.rms` 数值上升。
- [ ] 隐私拨键关闭后 2 秒内不再出现 `audio_level`。

### RP-3：microSD 本地 session 文件

**Current Truth**

- `pebble_pins.h:20` 到 `:23` 已定义 SPI 引脚。
- `wiring_table_d1.md:86` 到 `:91` 已定义 W19-W24。
- 当前 `emit_event` 只写串口。

**Implementation Shape**

```cpp
// 新增 session_store.h / session_store.cpp
bool session_store_begin();
bool session_store_start(const char* session_id);
bool session_store_append_json_line(const char* line);
bool session_store_close();

// emit_event 改成：
// 1. 格式化 JSON 到 buffer
// 2. Serial.println(buffer)
// 3. session_store_append_json_line(buffer)
```

文件路径：

```text
/sessions/<session_id>/events.jsonl
/sessions/<session_id>/timeline.md
```

**Key Path Tracing**

```text
emit_event
  → JSON buffer
  → Serial
  → session_store_append_json_line
  → microSD /sessions/<session_id>/events.jsonl
```

**Risk → Detection**

| 风险 | 检测 |
|---|---|
| SD 初始化失败 | 串口出现 `storage_status` status=`failed` |
| JSONL 文件丢行 | 串口事件数与文件行数不一致 |
| 存储满或只读 | 串口出现 `storage_write_failed` |
| 写文件阻塞交互 | 按键后 300ms 内无串口事件 |

**Acceptance Evidence**

- [ ] `pio run` exit code 0。
- [ ] 串口出现 `storage_status` 且 status 为 `ready`。
- [ ] SD 卡存在 `/sessions/<session_id>/events.jsonl`。
- [ ] 连续 20 次单击后，串口 `mark_pressed` 行数与文件 `mark_pressed` 行数均为 20。
- [ ] 满卡测试出现 `storage_write_failed`，设备继续响应隐私拨键。

### RP-4：电池、充电和电量事件

**Current Truth**

- `pebble_pins.h:10` 已定义 BAT_ADC GPIO1。
- `pebble_pins.h:11` 到 `:12` 已定义充电状态 GPIO2/GPIO21。
- `main.cpp:59` 已有 `emit_battery_status`，当前只输出 `adc_raw`。
- `wiring_table_d1.md:97` 到 `:120` 已定义 W25-W34。

**Implementation Shape**

```cpp
// 新增 power_status.h / power_status.cpp
PowerStatus power_read();

struct PowerStatus {
  int adc_raw;
  float vbat;
  int percent_bucket;
  bool charging;
  bool full;
};

// battery_status 输出：
// adc_raw, vbat, percent_bucket, charging, full
```

**Key Path Tracing**

```text
LiPo/TP4056/W31-W34
  → GPIO1/GPIO2/GPIO21
  → power_read
  → battery_status JSONL
  → 状态灯低电量反馈
```

**Risk → Detection**

| 风险 | 检测 |
|---|---|
| VBAT 直连 ADC | 接线检查不通过 |
| 分压读数异常 | 4.2V 电池读数超过 3.3V 等效 |
| 充电状态脚未引出 | `charging` 字段标记为 `unknown` |
| 电池供电复位 | 拔 USB 后串口断开但设备灯持续运行 |

**Acceptance Evidence**

- [ ] GPIO1 处测得电压低于 3.3V。
- [ ] 串口 `battery_status` 包含 `vbat` 和 `percent_bucket`。
- [ ] USB 断开后，设备保持灯光状态和按键响应。
- [ ] 低电压模拟时出现低电量灯光和 `battery_status`。

### RP-5：Wi-Fi 本地状态页

**Current Truth**

- 固件尚未实现 Wi-Fi。
- `firmware_contract.md` 要求 `GET /status`、`GET /sessions`、`GET /sessions/{session_id}/events`。
- D1 目标包括没有桌面端也能查看状态。

**Implementation Shape**

```cpp
// 新增 local_status_server.h / .cpp
bool status_server_begin_ap();
void status_server_poll();

// AP:
SSID: Cozmio-Pebble-D1

// endpoints:
GET /status
GET /sessions
GET /sessions/current/events
```

`/status` 返回：

```json
{
  "device_id": "pebble-d1-dev-001",
  "session_id": "...",
  "privacy_audio": "enabled",
  "battery": {"adc_raw": 0},
  "storage": {"status": "ready"}
}
```

**Key Path Tracing**

```text
Wi-Fi AP
  → HTTP GET /status
  → device state snapshot
  → browser displays JSON
```

**Risk → Detection**

| 风险 | 检测 |
|---|---|
| Wi-Fi 阻塞事件 loop | 按键后串口事件延迟超过 300ms |
| `/status` 输出与拨键状态不一致 | 拨键关闭后请求 `/status`，privacy_audio 非 disabled |
| 没 SD 时 `/sessions` 崩溃 | 拔 SD 后请求 `/sessions` 返回 JSON 错误状态 |

**Acceptance Evidence**

- [ ] `pio run` exit code 0。
- [ ] 手机连接 `Cozmio-Pebble-D1`。
- [ ] 浏览器访问 `http://192.168.4.1/status` 返回 JSON。
- [ ] 拨动隐私拨键后刷新 `/status`，字段变化。

### RP-6：BLE HID 演示模式

**Current Truth**

- Spec 将演示保留为软件模式之一。
- 固件尚未实现 BLE。
- 设计不允许把 D1 主形态回退成多键遥控器。

**Implementation Shape**

```cpp
// 新增 ble_hid_mode.h / .cpp
bool ble_hid_begin();
bool ble_hid_send_next();
bool ble_hid_send_previous();

// 仅在演示模式中使用：
// voice/desktop command -> hid action
// 主交互区仍负责 mark/approve
```

事件：

- `hid_action_sent`

**Key Path Tracing**

```text
演示模式命令
  → ble_hid_send_next/previous
  → HID key
  → hid_action_sent JSONL
```

**Risk → Detection**

| 风险 | 检测 |
|---|---|
| 主按键被改成翻页键 | 单击仍输出 `mark_pressed` |
| BLE 初始化影响 Wi-Fi 状态页 | 分别启动 BLE/Wi-Fi 验证 |
| HID 发出但无事件 | 执行动作后无 `hid_action_sent` |

**Acceptance Evidence**

- [ ] BLE 设备名显示 `Cozmio Pebble D1`。
- [ ] 配对电脑后执行测试命令，幻灯片下一页。
- [ ] 串口和 SD 文件出现 `hid_action_sent`。
- [ ] 主交互单击仍输出 `mark_pressed`。

### RP-7：Cozmio 桌面同步

**Current Truth**

- Cozmio 桌面端尚未有 Pebble D1 同步命令。
- 当前硬件事件 schema 为 `cozmio.pebble.event.v1`。
- 工作树存在大量非 Pebble 改动，执行者不得改动无关文件。

**Implementation Shape**

新增后端模块：

```text
cozmio/src-tauri/src/hardware_pebble/
  mod.rs
  types.rs
  paths.rs
  import.rs
  commands.rs
```

新增命令：

```rust
sync_pebble_session_from_file(path: String) -> Result<PebbleSyncResult, String>
list_pebble_sessions() -> Result<Vec<PebbleSessionSummary>, String>
read_pebble_timeline(session_id: String) -> Result<String, String>
```

事件导入路径：

```text
hardware/cozmio-pebble device SD/USB source
  → sync command
  → %LOCALAPPDATA%/cozmio/hardware_sessions/<device_id>/<session_id>/events.jsonl
  → timeline.md
```

**Key Path Tracing**

```text
events.jsonl
  → sync_pebble_session_from_file
  → parse each JSONL line
  → write canonical copy
  → render timeline.md
  → user reads timeline
```

**Risk → Detection**

| 风险 | 检测 |
|---|---|
| 导入时解析语义 | 静态扫描只允许机械字段和原始文本 |
| 同步覆盖原始事件 | 原始文件和 canonical copy hash 均记录 |
| 无关 Stage 1 改动被混入 | `git diff -- hardware/cozmio-pebble cozmio/src-tauri/src/hardware_pebble` 只显示相关文件 |
| main.rs 未注册命令 | Tauri invoke 测试无法找到命令 |

**Acceptance Evidence**

- [ ] `cargo check --manifest-path cozmio/src-tauri/Cargo.toml -p cozmio --bin cozmio` exit code 0。
- [ ] 新增单测 `pebble_import` 通过。
- [ ] 输入 fixture `verification/hardware/pebble_d1/sample_events.jsonl` 后生成 `timeline.md`。
- [ ] `timeline.md` 包含 `mark_pressed`、`privacy_audio_disabled`、`battery_status`。
- [ ] M1：最终提交后 `git log master --since=2026-06-03 -- hardware/cozmio-pebble cozmio/src-tauri/src/hardware_pebble` 非空。
- [ ] M2：`main.rs` 或 commands registry 中命中 Pebble 同步命令注册。
- [ ] M3：运行同步命令后 `%LOCALAPPDATA%/cozmio/hardware_sessions/<device_id>/<session_id>/timeline.md` mtime 为执行后时间。

### RP-8：PCB 前冻结包

**Current Truth**

- 当前已有外观 STL，但外壳不再作为当前第一执行目标。
- 计划要求先台架、固件、模块堆叠，再外壳和 PCB。
- PCB 原理图尚未存在。

**Implementation Shape**

新增冻结包：

```text
hardware/cozmio-pebble/pcb-readiness/
  d1_bringup_report.md
  measured_modules.md
  interface_positions.md
  schematic_requirements.md
  pcb_constraints.md
```

内容：

- 实测模块尺寸。
- USB-C、隐私拨键、麦克风、主交互区位置。
- 天线禁布区。
- 麦克风远离马达和电源区规则。
- D2 目标模块 ESP32-S3-WROOM-1-N16R8。
- 6-pin 扩展触点定义。

**Key Path Tracing**

```text
P1-P7 验证结果
  → d1_bringup_report.md
  → measured_modules.md
  → schematic_requirements.md
  → pcb_constraints.md
  → D2 PCB 开始
```

**Risk → Detection**

| 风险 | 检测 |
|---|---|
| 未通过台架就画 PCB | `d1_bringup_report.md` 缺少 P1-P4 PASS |
| 模块尺寸来自猜测 | `measured_modules.md` 缺少卡尺实测值 |
| 天线被磁铁/电池遮挡 | `pcb_constraints.md` 缺少 antenna keepout |
| 隐私拨键只做软件状态 | `schematic_requirements.md` 缺少硬件切断方案 |

**Acceptance Evidence**

- [ ] `pcb-readiness/d1_bringup_report.md` 存在。
- [ ] 报告中 P1-P4 全为 PASS。
- [ ] `measured_modules.md` 每个模块有长/宽/厚。
- [ ] `schematic_requirements.md` 明确麦克风供电切断或数据切断方案。
- [ ] `pcb_constraints.md` 明确天线 keepout、USB-C、隐私拨键、麦克风、扩展触点位置。

## Cozmio 主线接线证据

适用范围：

- RP-7 涉及 Cozmio 桌面端主线。

M1：

- 合入后执行：`git log master --since=2026-06-03 -- hardware/cozmio-pebble cozmio/src-tauri/src/hardware_pebble`

M2：

- 执行：`Select-String -Path cozmio/src-tauri/src/main.rs,cozmio/src-tauri/src/commands/mod.rs -Pattern 'pebble|hardware_pebble'`

M3：

- 运行同步命令后检查：`%LOCALAPPDATA%/cozmio/hardware_sessions/<device_id>/<session_id>/timeline.md`

## 口子词扫描

计划交付前执行：

- 按 `writing-plans` skill 的口子词清单扫描本计划全文。
- 扫描命令不得把词表写入本计划正文，避免自命中。

期望：

- 无输出。

## A-F 自我审查

A. Spec 输入完整：

- [x] 已读 spec：`docs/superpowers/specs/2026-06-02-cozmio-pebble-d1-hardware-design.md`
- [x] Success Picture 主路径、边界、失败、不属于 D1 均已翻译。
- [x] 计划尊重选定 framing：AI 硬件能力底座。

B. Current Truth 真实：

- [x] 引用 `main.cpp`、`pebble_pins.h`、`wiring_table_d1.md` 当前行号。
- [x] 标注 INMP441、microSD、Wi-Fi、BLE、桌面同步尚未实现。

C. 数据流闭环：

- [x] 每个 RP 从输入连接到输出证据。
- [x] RP-7 从 JSONL 连接到 Cozmio timeline。

D. 风险映射：

- [x] 每个 RP 有 Risk → Detection。
- [x] Cozmio 主线相关 M1/M2/M3 已写在 RP-7。

E. 口子词清零：

- [ ] 保存后执行口子词扫描，结果无输出。

F. 验证可机械执行：

- [x] 验收包含命令、退出码、串口事件、文件路径、mtime。
- [x] PCB 前冻结条件以文件和 PASS 状态裁决。
