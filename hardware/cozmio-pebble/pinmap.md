# Cozmio Pebble D1 引脚冻结表

本文档是 **D1 台架接线冻结版**。固件默认引脚必须与本表一致。

## 官方约束依据

依据 Espressif 官方文档：

- ESP32-S3 可用 GPIO 为 GPIO0-GPIO21、GPIO26-GPIO48。
- GPIO0、GPIO3、GPIO45、GPIO46 是 strapping pins，上电启动状态敏感。
- ESP32-S3-DevKitC-1 大多数 I/O 都引出到排针，适合 D1 飞线验证。

D1 接线原则：

- 不使用 GPIO0 / GPIO3 / GPIO45 / GPIO46。
- 不占用原生 USB D+ / D-。
- 不使用 UART 下载/日志相关脚做关键外设。
- 麦克风、microSD、RGB、马达分开布线，降低干扰。

## 固定引脚表

| 模块 | 信号 | ESP32-S3 GPIO | 方向 | 电平 | 是否必须 | 说明 |
|---|---|---:|---|---|---|---|
| 主交互按键 | BTN_MAIN | GPIO4 | 输入 | 3.3V | 必须 | 内部上拉，按下接 GND |
| 隐私拨键 | SW_PRIVACY | GPIO5 | 输入 | 3.3V | 必须 | 内部上拉，拨到隐私关闭时接 GND |
| RGB 灯 | RGB_DATA | GPIO38 | 输出 | 3.3V | 必须 | WS2812B / SK6812 数据线 |
| 震动马达 | VIB_EN | GPIO17 | 输出 | 3.3V | 必须 | 驱动 MOS 管/三极管，不直推马达 |
| 电池检测 | BAT_ADC | GPIO1 | 输入 | 0-3.3V | 必须 | 分压后接入 ADC |
| 充电状态 | CHRG_N | GPIO2 | 输入 | 3.3V | 可选 | TP4056 CHRG，低电平表示充电中 |
| 充满状态 | STDBY_N | GPIO21 | 输入 | 3.3V | 可选 | TP4056 STDBY，低电平表示充满 |
| I2S 麦克风 | I2S_BCLK | GPIO12 | 输出 | 3.3V | 必须 | INMP441 SCK |
| I2S 麦克风 | I2S_LRCLK | GPIO13 | 输出 | 3.3V | 必须 | INMP441 WS |
| I2S 麦克风 | I2S_DATA | GPIO14 | 输入 | 3.3V | 必须 | INMP441 SD |
| I2S 功放 | I2S_SPK_DATA | GPIO40 | 输出 | 3.3V | 可选 | MAX98357 DIN |
| I2S 功放 | AMP_SD | GPIO41 | 输出 | 3.3V | 可选 | MAX98357 SD/EN；也可先固定接 3V3 |
| microSD | SD_CS | GPIO10 | 输出 | 3.3V | 第二轮 | SPI 片选 |
| microSD | SD_SCK | GPIO11 | 输出 | 3.3V | 第二轮 | SPI 时钟 |
| microSD | SD_MOSI | GPIO15 | 输出 | 3.3V | 第二轮 | SPI MOSI |
| microSD | SD_MISO | GPIO16 | 输入 | 3.3V | 第二轮 | SPI MISO |
| 扩展触点 | EXT_GPIO_A | GPIO6 | 双向 | 3.3V | 预留 | 底部扩展触点 |
| 扩展触点 | EXT_GPIO_B | GPIO7 | 双向 | 3.3V | 预留 | 底部扩展触点 |
| I2C/扩展 | EXT_SDA | GPIO8 | 双向 | 3.3V | 预留 | I2C SDA |
| I2C/扩展 | EXT_SCL | GPIO9 | 输出 | 3.3V | 预留 | I2C SCL |

## 不使用脚

| GPIO | 原因 |
|---:|---|
| GPIO0 | 启动配置相关，避免外设影响烧录/启动 |
| GPIO3 | 启动配置相关 |
| GPIO19 / GPIO20 | 原生 USB 相关，D1 不占用 |
| GPIO43 / GPIO44 | 常用于 UART 日志/下载，D1 不占用 |
| GPIO45 / GPIO46 | 启动配置相关 |

## 电源网

| 电源网 | 电压 | 用途 |
|---|---|---|
| VBAT | 3.0-4.2V | LiPo 原始电压、马达可选供电 |
| 5V_USB | 5V | USB-C 输入、充电模块输入 |
| 3V3 | 3.3V | ESP32-S3、INMP441、microSD、RGB 数据逻辑 |
| GND | 0V | 公共地 |

## 电池 ADC 分压

推荐分压：

- R上：100k，接 VBAT。
- R下：100k，接 GND。
- 中点：接 GPIO1。

4.2V 电池满电时 ADC 约 2.1V，低于 3.3V，安全。

## 隐私拨键硬件目标

D1 台架：

- GPIO5 读取拨键状态。
- 固件停止音频采集。

D2 PCB：

- 优先让隐私拨键同时切断麦克风供电，或切断麦克风数据路径。
- 固件仍记录隐私拨键事件。
