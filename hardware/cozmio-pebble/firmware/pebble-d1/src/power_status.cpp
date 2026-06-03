#include "power_status.h"

int power_bucket_from_vbat(float vbat) {
  if (vbat >= 4.05f) return 100;
  if (vbat >= 3.85f) return 75;
  if (vbat >= 3.70f) return 50;
  if (vbat >= 3.55f) return 25;
  return 0;
}

PowerStatus power_read(int pin_adc, int pin_chrg, int pin_stdby) {
  PowerStatus status = {};

  // Read ADC with averaging
  int64_t sum = 0;
  for (int i = 0; i < 16; i++) {
    sum += analogRead(pin_adc);
    delayMicroseconds(100);
  }
  status.adc_raw = (int)(sum / 16);

  // Convert to voltage: ESP32-S3 ADC 12-bit, 3.3V ref
  // With 1:1 voltage divider (100k/100k), multiply by 2
  float adc_voltage = (status.adc_raw / 4095.0f) * 3.3f;
  status.vbat = adc_voltage * 2.0f;

  status.percent_bucket = power_bucket_from_vbat(status.vbat);

  // CHRG_N: LOW = charging
  status.charging = (digitalRead(pin_chrg) == LOW);
  // STDBY_N: LOW = full
  status.full = (digitalRead(pin_stdby) == LOW);

  return status;
}
