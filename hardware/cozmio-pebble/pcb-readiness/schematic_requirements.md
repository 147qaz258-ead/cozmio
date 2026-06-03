# Cozmio Pebble D2 原理图需求

日期：2026-06-03
状态：D1 台架验证后冻结

## 主控

- **型号**：ESP32-S3-WROOM-1-N16R8
- **Flash**：16MB
- **PSRAM**：8MB
- **封装**：模组，PCB 板载

## 电源拓扑

```
USB-C (5V) ──→ TP4056 ──→ LiPo (3.7V)
                              │
                              ├─→ 3.3V LDO ──→ ESP32-S3 / INMP441 / microSD / RGB
                              │
                              ├─→ 马达驱动 (直接 VBAT 或 3.3V)
                              │
                              └─→ 分压 (100k/100k) ──→ GPIO1 (ADC)
```

### 电源要求

- TP4056 带过充/过放保护
- 3.3V LDO 输出 ≥ 500mA
- 分压比 1:1，4.2V 满电时 ADC 输入 2.1V < 3.3V 安全

## 麦克风供电切断方案

**D2 必须实现硬件级隐私切断**，不能仅靠软件停止采集。

### 方案 A：供电切断（推荐）

- 隐私拨键控制 INMP441 的 VDD 通路
- 拨到隐私关闭位 → INMP441 断电 → 数据线无输出
- 固件仍读取 GPIO5 拨键状态记录事件

### 方案 B：数据切断

- INMP441 始终供电
- 隐私拨键控制 I2S_DATA (GPIO14) 通路（三态门或模拟开关）
- 拨到隐私关闭位 → GPIO14 浮空或固定低

### 选择建议

方案 A 更简单可靠，推荐优先。

## I2S 麦克风接线

| 信号 | GPIO | 说明 |
|---|---|---|
| I2S_BCLK | GPIO12 | INMP441 SCK |
| I2S_LRCLK | GPIO13 | INMP441 WS |
| I2S_DATA | GPIO14 | INMP441 SD |

## SPI microSD 接线

| 信号 | GPIO | 说明 |
|---|---|---|
| SD_CS | GPIO10 | 片选 |
| SD_SCK | GPIO11 | 时钟 |
| SD_MOSI | GPIO15 | 主出从入 |
| SD_MISO | GPIO16 | 主入从出 |

## 其他外设

| 信号 | GPIO | 说明 |
|---|---|---|
| BTN_MAIN | GPIO4 | 主交互按键，内部上拉 |
| SW_PRIVACY | GPIO5 | 隐私拨键，内部上拉 |
| RGB_DATA | GPIO38 | WS2812B/SK6812 数据 |
| VIB_EN | GPIO17 | 震动马达驱动 |
| BAT_ADC | GPIO1 | 电池电压检测 |
| CHRG_N | GPIO2 | TP4056 充电状态 |
| STDBY_N | GPIO21 | TP4056 充满状态 |

## 扩展触点

6-pin 弹簧触点：

1. GND
2. 3V3
3. SDA (GPIO8)
4. SCL (GPIO9)
5. GPIO_A (GPIO6)
6. GPIO_B (GPIO7)
