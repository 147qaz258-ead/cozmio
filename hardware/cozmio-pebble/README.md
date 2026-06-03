# Cozmio Pebble D1

Cozmio Pebble D1 是 Cozmio 第一代随身 AI 硬件底座。

它不是翻页器，也不是单纯录音豆。它的角色是：

> 随身事实采集 + 物理确认 + Cozmio 同步入口。

## 核心能力

- 音频采集。
- 本地事件记录。
- 物理标记和确认。
- 隐私拨键。
- 灯光和震动反馈。
- BLE / Wi-Fi / USB-C 连接。
- 本地状态页。
- Cozmio 桌面端同步。

## 主要设计文档

- `../../docs/superpowers/specs/2026-06-02-cozmio-pebble-d1-hardware-design.md`
- `hardware_design.md`
- `design_plan_d1.md`
- `BOM.md`
- `module_table_d1.md`
- `pinmap.md`
- `wiring_table_d1.md`
- `module_wiring.md`
- `firmware_contract.md`
- `development_plan.md`
- `bringup_checklist.md`

## D1 接线顺序

先看：

1. `module_table_d1.md`
2. `pinmap.md`
3. `wiring_table_d1.md`
4. `module_wiring.md`

D1 台架只维护这一套接线。固件默认引脚已经按这套表写入：

- `firmware/pebble-d1/include/pebble_pins.h`

接线前先跑一致性检查：

```powershell
powershell -NoProfile -ExecutionPolicy Bypass -File verification/hardware/pebble_d1_pinmap_check.ps1
```

## 3D 模型

外观模型源文件：

- `cad/generate_pebble_d1_stls.py`

Bambu Studio 可直接导入的 STL 输出目录：

- `cad/out/`

当前主推模型：

- `PebbleD1_A_随身鹅卵石_整机.stl`

## 当前硬件型号

- 样机主控：ESP32-S3-DevKitC-1 或 ESP32-S3-Zero，按手上现有板子优先。
- PCB 目标主控：ESP32-S3-WROOM-1-N16R8。
- 麦克风：INMP441 I2S MEMS。
- 状态反馈：WS2812B / SK6812 + 10 mm 硬币震动马达。
- 电源：500-1000 mAh LiPo + Type-C 充电。
