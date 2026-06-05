#pragma once

// D1 默认引脚。按你手上 ESP32-S3 板子实际可改。
// 避免先占用原生 USB 引脚；D2 PCB 前再冻结。

#define PIN_MAIN_BUTTON 4
#define PIN_PRIVACY_SWITCH 5
#define PIN_RGB_LED 38
#define PIN_VIBRATION 17
#define PIN_BATTERY_ADC 1
#define PIN_CHARGE_STATUS 2
#define PIN_STANDBY_STATUS 21

// INMP441 I2S 预留。
#define PIN_I2S_BCLK 12
#define PIN_I2S_LRCLK 13
#define PIN_I2S_DATA 14

// MAX98357 I2S 音频功放预留。
// 与 INMP441 共用 BCLK/LRCLK，功放数据线单独输出。
#define PIN_I2S_SPK_DATA 40
#define PIN_AUDIO_AMP_SD 41

// microSD SPI 预留。
#define PIN_SD_CS 10
#define PIN_SD_SCK 11
#define PIN_SD_MOSI 15
#define PIN_SD_MISO 16

// 底部扩展触点预留。
#define PIN_EXT_GPIO_A 6
#define PIN_EXT_GPIO_B 7
#define PIN_EXT_SDA 8
#define PIN_EXT_SCL 9
