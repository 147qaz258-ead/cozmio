#include "ble_hid_mode.h"

#if defined(BLE_HID_ENABLED)
#include <BleKeyboard.h>

namespace {

BleKeyboard* bleKeyboard = nullptr;
bool initialized = false;

}  // namespace

bool ble_hid_begin(const char* device_name) {
  bleKeyboard = new BleKeyboard(device_name);
  bleKeyboard->begin();
  initialized = true;
  return true;
}

bool ble_hid_send_next() {
  if (!initialized || !bleKeyboard || !bleKeyboard->isConnected()) return false;
  bleKeyboard->write(KEY_RIGHT_ARROW);
  return true;
}

bool ble_hid_send_previous() {
  if (!initialized || !bleKeyboard || !bleKeyboard->isConnected()) return false;
  bleKeyboard->write(KEY_LEFT_ARROW);
  return true;
}

bool ble_hid_is_connected() {
  return initialized && bleKeyboard && bleKeyboard->isConnected();
}
#else
bool ble_hid_begin(const char* device_name) {
  (void)device_name;
  return false;
}

bool ble_hid_send_next() {
  return false;
}

bool ble_hid_send_previous() {
  return false;
}

bool ble_hid_is_connected() {
  return false;
}
#endif
