#pragma once

#include <Arduino.h>

bool ble_hid_begin(const char* device_name);
bool ble_hid_send_next();
bool ble_hid_send_previous();
bool ble_hid_is_connected();
