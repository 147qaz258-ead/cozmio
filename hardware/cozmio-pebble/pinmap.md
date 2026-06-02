# Cozmio Pebble D1 引脚表

本文档是 D1 散件样机默认引脚建议。实际飞线时可按手上 ESP32-S3 板子调整；进入 D2 PCB 前必须重新复核启动脚、USB、JTAG、PSRAM/Flash 约束。

## 默认外设

| 功能 | 默认引脚 | 方向 | 说明 |
|---|---:|---|---|
| 主交互按键 | GPIO4 | 输入 | 上拉，按下接地 |
| 隐私拨键 | GPIO5 | 输入 | 上拉，拨到关闭时接地 |
| RGB LED 数据 | GPIO18 | 输出 | WS2812B / SK6812 |
| 震动马达 | GPIO17 | 输出 | 经 MOS 管驱动 |
| 电池电压 ADC | GPIO1 | 输入 | 分压后接入 |
| I2C SDA | GPIO8 | 双向 | 扩展触点 / 可选 OLED |
| I2C SCL | GPIO9 | 输出 | 扩展触点 / 可选 OLED |
| I2S BCLK | GPIO12 | 输出 | INMP441 SCK |
| I2S LRCLK | GPIO13 | 输出 | INMP441 WS |
| I2S DATA | GPIO14 | 输入 | INMP441 SD |
| microSD CS | GPIO10 | 输出 | SPI CS |
| microSD SCK | GPIO11 | 输出 | SPI SCK |
| microSD MOSI | GPIO15 | 输出 | SPI MOSI |
| microSD MISO | GPIO16 | 输入 | SPI MISO |
| 扩展 GPIO_A | GPIO6 | 双向 | 底部 6-pin |
| 扩展 GPIO_B | GPIO7 | 双向 | 底部 6-pin |

## USB

ESP32-S3 原生 USB 引脚按具体开发板连接，不在 D1 飞线中重分配。

D2 PCB 必须保留：

- USB D+。
- USB D-。
- USB-C CC 电阻。
- ESD 保护。
- 串口/烧录调试路径。

## 电源

| 电源网 | 说明 |
|---|---|
| VBAT | LiPo 原始电压 |
| 5V_USB | USB-C 输入 |
| 3V3 | 主控、麦克风、LED 逻辑、microSD |
| GND | 公共地 |

## 隐私拨键要求

隐私拨键必须同时满足：

- 固件可读取状态。
- 状态变化写入事件。
- D2 PCB 上优先考虑硬件切断麦克风供电或数据路径。

D1 可以先做固件级停止采集，但文档上必须保留 D2 硬件切断要求。

## 保留和风险

- 避免使用启动敏感脚作为必须稳定上电状态的输入。
- 避免把 RGB LED、马达这类强干扰负载靠近麦克风走线。
- 麦克风线尽量短。
- microSD SPI 线尽量短。
- 天线区域不要铺铜，不贴磁铁，不贴电池。

