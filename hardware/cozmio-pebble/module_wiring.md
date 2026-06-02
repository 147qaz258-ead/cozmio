# Cozmio Pebble D1 模块连接图

## 总体结构

```mermaid
flowchart TD
  BAT["LiPo 电池 500-1000mAh"] --> PM["充电/电源模块"]
  USB["USB-C"] --> PM
  PM --> V33["3V3 电源"]
  V33 --> MCU["ESP32-S3 主控"]
  MIC["INMP441 麦克风"] --> MCU
  KEY["主交互按键/触摸区"] --> MCU
  PRIV["隐私拨键"] --> MCU
  LED["RGB 灯条/灯环"] <-- MCU
  VIB["震动马达 + 驱动管"] <-- MCU
  SD["microSD / 外部存储"] <--> MCU
  EXT["底部 6-pin 扩展触点"] <--> MCU
  MCU <--> WIFI["Wi-Fi 状态页/同步"]
  MCU <--> BLE["BLE / HID"]
  MCU <--> COZ["Cozmio 桌面端"]
```

## 模块连接

### ESP32-S3 到 INMP441

| INMP441 | ESP32-S3 | 说明 |
|---|---|---|
| VDD | 3V3 | 供电 |
| GND | GND | 地 |
| SCK | I2S BCLK | 位时钟 |
| WS | I2S LRCLK | 左右声道时钟 |
| SD | I2S DATA | 数据输入 |
| L/R | GND 或 3V3 | 选择声道 |

### ESP32-S3 到 RGB LED

| RGB LED | ESP32-S3 | 说明 |
|---|---|---|
| VDD | 3V3 或 5V | 按 LED 型号决定 |
| GND | GND | 地 |
| DIN | RGB_DATA | 串行数据 |

建议 D1 先使用 3 个灯做灯条。D2 再根据外观决定灯环、导光条或隐藏灯。

### ESP32-S3 到震动马达

```text
GPIO -> 电阻 -> MOS 管栅极
马达一端 -> VBAT 或 3V3
马达另一端 -> MOS 管漏极
MOS 管源极 -> GND
```

按马达类型补续流/保护器件。

### ESP32-S3 到隐私拨键

```text
GPIO 使用内部上拉
拨键关闭侧接 GND
拨到关闭时 GPIO 读低
```

D2 目标：隐私关闭时硬件切断麦克风供电或数据路径。

### ESP32-S3 到 microSD

| microSD | ESP32-S3 | 说明 |
|---|---|---|
| VCC | 3V3 | 供电 |
| GND | GND | 地 |
| CS | SPI CS | 片选 |
| SCK | SPI SCK | 时钟 |
| MOSI | SPI MOSI | 主出从入 |
| MISO | SPI MISO | 主入从出 |

## 底部扩展触点

| 触点 | 信号 | 用途 |
|---:|---|---|
| 1 | GND | 地 |
| 2 | 3V3 | 低功耗扩展供电 |
| 3 | SDA | I2C 数据 |
| 4 | SCL | I2C 时钟 |
| 5 | GPIO_A | 扩展中断/检测 |
| 6 | GPIO_B | 扩展控制 |

## 结构注意

- 麦克风孔不要被衣物、手掌或背夹遮挡。
- 震动马达不要贴近麦克风。
- 电池不要覆盖天线区域。
- USB-C 口必须无需拆壳可插拔。
- 隐私拨键必须能盲操作。

