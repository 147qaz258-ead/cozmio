#pragma once

#include <Arduino.h>

struct StatusSnapshot {
  const char* device_id;
  const char* session_id;
  bool privacy_audio;
  int battery_adc_raw;
  float battery_vbat;
  int battery_percent;
  const char* storage_status;
};

bool status_server_begin_ap(const char* ssid);
void status_server_poll();
bool status_server_is_running();
