#pragma once

#include <Arduino.h>

struct PowerStatus {
  int adc_raw;
  float vbat;
  int percent_bucket;  // 0/25/50/75/100
  bool charging;
  bool full;
};

PowerStatus power_read(int pin_adc, int pin_chrg, int pin_stdby);
int power_bucket_from_vbat(float vbat);
