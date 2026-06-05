#include <Arduino.h>
#include <Adafruit_NeoPixel.h>
#include "pebble_pins.h"
#include "audio_input.h"
#include "session_store.h"
#include "power_status.h"
#include "local_status_server.h"
#include "oled_display.h"

// BLE HID is optional — enable via build flag
#ifdef BLE_HID_ENABLED
#include "ble_hid_mode.h"
#endif

namespace {

constexpr const char* DEVICE_ID = "pebble-d1-dev-001";
constexpr uint32_t BAUD = 115200;
constexpr uint16_t DEBOUNCE_MS = 35;
constexpr uint16_t DOUBLE_CLICK_MS = 420;
constexpr uint16_t LONG_PRESS_MS = 900;
constexpr uint16_t VERY_LONG_PRESS_MS = 2500;
constexpr uint8_t LED_COUNT = 1;
constexpr const char* AP_SSID = "Cozmio-Pebble-D1";

Adafruit_NeoPixel pixels(LED_COUNT, PIN_RGB_LED, NEO_GRB + NEO_KHZ800);

uint32_t seq_no = 0;
char session_id[80] = {0};

bool last_button_raw = true;
bool button_stable = true;
uint32_t last_button_change_ms = 0;
uint32_t press_started_ms = 0;
uint32_t last_release_ms = 0;
uint8_t click_count = 0;
bool long_emitted = false;
bool very_long_emitted = false;

bool last_privacy_state = true;
uint32_t last_privacy_emit_ms = 0;

bool audio_active = false;
bool sd_available = false;

void set_led(uint8_t r, uint8_t g, uint8_t b) {
  pixels.setPixelColor(0, pixels.Color(r, g, b));
  pixels.show();
}

void vibrate(uint16_t ms) {
  digitalWrite(PIN_VIBRATION, HIGH);
  delay(ms);
  digitalWrite(PIN_VIBRATION, LOW);
}

// ─── Event emission (serial + SD) ───

void emit_event(const char* event_type) {
  char buf[256];
  int n = snprintf(buf, sizeof(buf),
    "{\"schema\":\"cozmio.pebble.event.v1\""
    ",\"device_id\":\"%s\""
    ",\"session_id\":\"%s\""
    ",\"seq\":%lu"
    ",\"ts_ms\":%lu"
    ",\"event_type\":\"%s\"}",
    DEVICE_ID, session_id, (unsigned long)++seq_no, (unsigned long)millis(), event_type);

  Serial.println(buf);
  if (sd_available) {
    session_store_append_json_line(buf);
  }
}

void emit_event_with_audio_level(const char* event_type, uint32_t frame, int32_t peak, float rms) {
  char buf[384];
  int n = snprintf(buf, sizeof(buf),
    "{\"schema\":\"cozmio.pebble.event.v1\""
    ",\"device_id\":\"%s\""
    ",\"session_id\":\"%s\""
    ",\"seq\":%lu"
    ",\"ts_ms\":%lu"
    ",\"event_type\":\"%s\""
    ",\"frame\":%lu"
    ",\"peak\":%ld"
    ",\"rms\":%.1f}",
    DEVICE_ID, session_id, (unsigned long)++seq_no, (unsigned long)millis(),
    event_type, (unsigned long)frame, (long)peak, rms);

  Serial.println(buf);
  if (sd_available) {
    session_store_append_json_line(buf);
  }
}

void emit_battery_status() {
  PowerStatus ps = power_read(PIN_BATTERY_ADC, PIN_CHARGE_STATUS, PIN_STANDBY_STATUS);

  char buf[384];
  snprintf(buf, sizeof(buf),
    "{\"schema\":\"cozmio.pebble.event.v1\""
    ",\"device_id\":\"%s\""
    ",\"session_id\":\"%s\""
    ",\"seq\":%lu"
    ",\"ts_ms\":%lu"
    ",\"event_type\":\"battery_status\""
    ",\"adc_raw\":%d"
    ",\"vbat\":%.2f"
    ",\"percent_bucket\":%d"
    ",\"charging\":%s"
    ",\"full\":%s}",
    DEVICE_ID, session_id, (unsigned long)++seq_no, (unsigned long)millis(),
    ps.adc_raw, ps.vbat, ps.percent_bucket,
    ps.charging ? "true" : "false",
    ps.full ? "true" : "false");

  Serial.println(buf);
  if (sd_available) {
    session_store_append_json_line(buf);
  }
  oled_set_battery((uint8_t)ps.percent_bucket, ps.charging);
}

// ─── Privacy ───

bool privacy_audio_enabled() {
  return digitalRead(PIN_PRIVACY_SWITCH) == HIGH;
}

void apply_privacy_led() {
  if (privacy_audio_enabled()) {
    set_led(0, 32, 0);
  } else {
    set_led(48, 0, 0);
  }
}

void handle_privacy_switch() {
  bool current = privacy_audio_enabled();
  uint32_t now = millis();
  if (current != last_privacy_state && now - last_privacy_emit_ms > DEBOUNCE_MS) {
    last_privacy_state = current;
    last_privacy_emit_ms = now;
    if (current) {
      emit_event("privacy_audio_enabled");
      set_led(0, 32, 0);
      vibrate(60);
      oled_set_privacy(true);
      oled_show_button_event("MIC ON");
    } else {
      emit_event("privacy_audio_disabled");
      set_led(48, 0, 0);
      vibrate(180);
      oled_set_privacy(false);
      oled_show_button_event("MIC OFF");
      // Stop audio capture when privacy is off
      if (audio_active) {
        audio_stop();
        audio_active = false;
        emit_event("audio_input_stopped");
      }
    }
  }
}

// ─── Button handling ───

void emit_click_action(uint8_t count) {
  if (count == 1) {
    emit_event("mark_pressed");
    set_led(48, 48, 48);
    audio_play_tone(1200, 70);
    vibrate(60);
    apply_privacy_led();
    oled_show_button_event("MARK");
  } else if (count == 2) {
    emit_event("record_toggle_pressed");
    set_led(0, 0, 48);
    audio_play_tone(880, 70);
    delay(40);
    audio_play_tone(880, 70);
    vibrate(60);
    delay(70);
    vibrate(60);
    apply_privacy_led();
    oled_show_button_event("RECORD");
  }
}

void handle_main_button() {
  bool raw = digitalRead(PIN_MAIN_BUTTON);
  uint32_t now = millis();

  if (raw != last_button_raw) {
    last_button_raw = raw;
    last_button_change_ms = now;
  }

  if (now - last_button_change_ms < DEBOUNCE_MS) {
    return;
  }

  if (raw != button_stable) {
    button_stable = raw;
    if (!button_stable) {
      press_started_ms = now;
      long_emitted = false;
      very_long_emitted = false;
    } else {
      uint32_t held = now - press_started_ms;
      if (held < LONG_PRESS_MS) {
        click_count++;
        last_release_ms = now;
      }
    }
  }

  if (!button_stable) {
    uint32_t held = now - press_started_ms;
    if (!long_emitted && held >= LONG_PRESS_MS) {
      long_emitted = true;
      emit_event("approve_pressed");
      set_led(0, 0, 64);
      audio_play_tone(660, 160);
      vibrate(220);
      apply_privacy_led();
      oled_show_button_event("APPROVE");
    }
    if (!very_long_emitted && held >= VERY_LONG_PRESS_MS) {
      very_long_emitted = true;
      emit_event("session_end_requested");
      set_led(64, 32, 0);
      audio_play_tone(440, 240);
      vibrate(360);
      apply_privacy_led();
      oled_show_button_event("SESSION END");
    }
  }

  if (click_count > 0 && now - last_release_ms > DOUBLE_CLICK_MS) {
    emit_click_action(click_count);
    click_count = 0;
  }
}

// ─── Audio management ───

void try_start_audio() {
  if (!audio_active && privacy_audio_enabled()) {
    if (audio_begin(PIN_I2S_BCLK, PIN_I2S_LRCLK, PIN_I2S_DATA, PIN_I2S_SPK_DATA, PIN_AUDIO_AMP_SD)) {
      audio_active = true;
      emit_event("audio_input_started");
      emit_event("audio_output_ready");
    }
  }
}

void poll_audio() {
  if (!audio_active) return;

  AudioStats stats;
  if (audio_poll(&stats)) {
    emit_event_with_audio_level("audio_level", stats.frame_index, stats.peak, stats.rms);
    // Normalize peak to 0-255 for display (peak is 14-bit shifted, typical 0-500)
    uint8_t level = (stats.peak > 255) ? 255 : (uint8_t)stats.peak;
    oled_set_audio_level(level, (uint16_t)stats.peak);
  }
}

// ─── Boot ───

void boot_animation() {
  set_led(0, 0, 24);
  vibrate(50);
  delay(120);
  set_led(0, 24, 24);
  delay(120);
  apply_privacy_led();
}

}  // namespace

void emit_boot_probe(const char* phase) {
  char buf[160];
  snprintf(buf, sizeof(buf),
    "{\"event_type\":\"boot_probe\",\"phase\":\"%s\"}", phase);
  Serial.println(buf);
  Serial.flush();
}

void setup() {
  Serial.begin(BAUD);
  delay(800);
  emit_boot_probe("serial_ready");

  pinMode(PIN_MAIN_BUTTON, INPUT_PULLUP);
  pinMode(PIN_PRIVACY_SWITCH, INPUT_PULLUP);
  pinMode(PIN_VIBRATION, OUTPUT);
  digitalWrite(PIN_VIBRATION, LOW);
  analogReadResolution(12);
  emit_boot_probe("gpio_begin");

  // OLED display on I2C (GPIO8=SDA, GPIO9=SCL)
  oled_begin(PIN_EXT_SDA, PIN_EXT_SCL);
  oled_show_stage("GPIO OK");

  pixels.begin();
  pixels.clear();
  pixels.show();
  emit_boot_probe("led_begin");

  snprintf(session_id, sizeof(session_id), "boot-%lu-%s", millis(), DEVICE_ID);
  last_privacy_state = privacy_audio_enabled();

  boot_animation();

  // Session store
  sd_available = session_store_begin();
  if (sd_available) {
    session_store_start(session_id);
  }
  emit_boot_probe("storage_begin");
  oled_show_stage(sd_available ? "SD OK" : "No SD");

  // Wi-Fi AP for status page
  status_server_begin_ap(AP_SSID);
  emit_boot_probe("server_begin");
  oled_show_stage("WiFi AP");

  // BLE HID (optional)
  #ifdef BLE_HID_ENABLED
  ble_hid_begin("Cozmio Pebble D1");
  #endif
  emit_boot_probe("ble_begin");

  emit_event("firmware_ready");
  emit_event("session_started");

  emit_boot_probe("audio_begin");
  oled_show_stage("Audio");
  if (last_privacy_state) {
    emit_event("privacy_audio_enabled");
    try_start_audio();
  } else {
    emit_event("privacy_audio_disabled");
  }

  emit_boot_probe("setup_done");
  oled_show_stage("READY");
}

void loop() {
  static uint32_t last_battery_ms = 0;

  handle_privacy_switch();
  handle_main_button();

  // Audio capture when privacy enabled
  if (privacy_audio_enabled() && !audio_active) {
    try_start_audio();
  }
  poll_audio();

  // Battery status every 30 seconds
  uint32_t now = millis();
  if (now - last_battery_ms > 30000) {
    last_battery_ms = now;
    emit_battery_status();
  }

  // Wi-Fi status server
  status_server_poll();

  // OLED refresh
  oled_update();

  delay(2);
}
