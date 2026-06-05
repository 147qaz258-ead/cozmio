# Cozmio Pebble D1 固定接线图

本文档和 `wiring_table_d1.md` 是同一套接线。表格是逐线版本，本文件是结构图版本。

## 总连接图

```mermaid
flowchart TD
  MCU["ESP32-S3 主控"]

  BTN["主交互按键\n一端 GPIO4\n一端 GND"] --> MCU
  PRIV["隐私拨键\nCOM -> GPIO5\n关闭侧 -> GND"] --> MCU

  MCU --> RGB["RGB LED\nGPIO38 -> DIN\n3V3 -> VDD\nGND -> GND"]
  MCU --> VIBDRV["马达驱动\nGPIO17 -> Gate/Base"]
  VIBDRV --> VIB["10mm 震动马达\n正极 -> VBAT/3V3\n负极 -> Driver"]

  MIC["INMP441\nSCK GPIO12\nWS GPIO13\nSD GPIO14\nVDD 3V3\nGND GND"] --> MCU

  MCU --> AMP["MAX98357\nBCLK GPIO12\nLRC GPIO13\nDIN GPIO40\nSD/EN GPIO41 或 3V3"]
  AMP --> SPK["小喇叭\n只接 SPK+ / SPK-"]

  SD["microSD SPI\nCS GPIO10\nSCK GPIO11\nMOSI GPIO15\nMISO GPIO16\nVCC 3V3\nGND GND"] <--> MCU

  BAT["LiPo 电池"] --> CHG["TP4056 Type-C 充电模块"]
  CHG --> VBAT["VBAT"]
  VBAT --> REG["开发板/稳压到 3V3"]
  REG --> MCU
  VBAT --> DIV["100k/100k 分压"]
  DIV --> ADC["GPIO1 BAT_ADC"]
  ADC --> MCU

  CHG -. "CHRG -> GPIO2 可选" .-> MCU
  CHG -. "STDBY -> GPIO21 可选" .-> MCU

  EXT["底部 6-pin 扩展\nGND/3V3/GPIO8/GPIO9/GPIO6/GPIO7"] <--> MCU
```

## 第一轮只接这些

```mermaid
flowchart LR
  MCU["ESP32-S3"] --- BTN["GPIO4 主按键"]
  MCU --- PRIV["GPIO5 隐私拨键"]
  MCU --> RGB["GPIO38 RGB"]
  MCU --> VIB["GPIO17 马达驱动"]
  MCU --> USB["USB 串口"]
```

第一轮目标：

- 串口 JSONL 事件稳定。
- 主按键状态稳定。
- 隐私拨键状态稳定。
- 灯光反馈稳定。
- 震动反馈稳定。

## 第二轮再接这些

```mermaid
flowchart LR
  MCU["ESP32-S3"] <--> MIC["INMP441 I2S\n12/13/14"]
  MCU <--> SD["microSD SPI\n10/11/15/16"]
  BAT["LiPo"] --> CHG["TP4056"]
  BAT --> ADC["100k/100k -> GPIO1"]
  CHG -.-> STAT["GPIO2/GPIO21 可选"]
```

第二轮目标：

- 采集非空音频帧。
- JSONL 写入 microSD。
- 电池供电。
- 电池 ADC 可读。

## PCB 前要冻结的位置

- USB-C 口。
- 隐私拨键。
- 麦克风声孔。
- 主交互区。
- RGB 灯/导光件。
- 震动马达。
- 电池仓。
- 底部扩展触点。
