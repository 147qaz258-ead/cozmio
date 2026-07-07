#pragma once

#include <Arduino.h>

struct PebbleWifiSnapshot {
  char mode[20];
  char status[48];
  char sta_ssid[33];
  char sta_ip[48];
  char ap_ssid[33];
  char ap_ip[48];
  char mdns_name[32];
  bool sta_configured;
  bool sta_connected;
  bool ap_active;
  bool mdns_active;
  int32_t rssi;
};

bool pebble_wifi_begin(const char* fallback_ap_ssid, const char* mdns_name);
bool pebble_wifi_configure_sta(const char* ssid, const char* password, bool remember);
bool pebble_wifi_clear_sta();
void pebble_wifi_poll();
void pebble_wifi_snapshot(PebbleWifiSnapshot* snapshot);

