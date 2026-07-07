#include <Arduino.h>
#include <Adafruit_NeoPixel.h>
#include "pebble_pins.h"
#include "audio_input.h"
#include "session_store.h"
#include "power_status.h"
#include "local_status_server.h"
#include "oled_display.h"
#include "audio_store.h"
#include <string.h>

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
constexpr const char* MDNS_NAME = "cozmio-pebble";
constexpr int AUDIO_SAMPLE_RATE = 16000;
constexpr int AUDIO_BITS = 32;
constexpr int AUDIO_CHANNELS = 1;
constexpr uint32_t STATUS_AUDIO_REFRESH_MS = 5000;

Adafruit_NeoPixel pixels(LED_COUNT, PIN_RGB_LED, NEO_GRB + NEO_KHZ800);

uint32_t seq_no = 0;
char session_id[80] = {0};
uint32_t session_generation = 0;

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
bool recording_enabled = false;
bool sd_available = false;
PowerStatus latest_power_status = {};
const char* recording_state = "idle";
char last_audio_error[80] = {0};

// Raw PCM buffer for audio store (256 samples per I2S read)
int32_t raw_audio_buffer[256];

bool privacy_audio_enabled();
void update_status_snapshot();
void try_start_audio();
bool handle_recording_control(const char* command, StatusRecordingControlResult* result);
bool start_new_session(const char* reason);
void finish_current_session(const char* reason);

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
  snprintf(buf, sizeof(buf),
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

void emit_event_with_status(const char* event_type, const char* status, const char* action) {
  char buf[384];
  snprintf(buf, sizeof(buf),
    "{\"schema\":\"cozmio.pebble.event.v1\""
    ",\"device_id\":\"%s\""
    ",\"session_id\":\"%s\""
    ",\"seq\":%lu"
    ",\"ts_ms\":%lu"
    ",\"event_type\":\"%s\""
    ",\"status\":\"%s\""
    ",\"action\":\"%s\"}",
    DEVICE_ID, session_id, (unsigned long)++seq_no, (unsigned long)millis(),
    event_type, status ? status : "", action ? action : "");

  Serial.println(buf);
  if (sd_available) {
    session_store_append_json_line(buf);
  }
}

void emit_event_with_audio_level(const char* event_type, uint32_t frame, int32_t peak, float rms) {
  char buf[384];
  snprintf(buf, sizeof(buf),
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

void emit_audio_chunk_event(const AudioStoreChunkEvent& event) {
  char buf[768];
  snprintf(buf, sizeof(buf),
    "{\"schema\":\"cozmio.pebble.event.v1\""
    ",\"device_id\":\"%s\""
    ",\"session_id\":\"%s\""
    ",\"seq\":%lu"
    ",\"ts_ms\":%lu"
    ",\"event_type\":\"%s\""
    ",\"chunk_id\":%lu"
    ",\"file\":\"%s\""
    ",\"start_frame\":%lu"
    ",\"end_frame\":%lu"
    ",\"start_ts_ms\":%lu"
    ",\"end_ts_ms\":%lu"
    ",\"sample_rate\":%lu"
    ",\"bits\":%lu"
    ",\"channels\":%lu"
    ",\"byte_size\":%llu"
    ",\"cumulative_bytes\":%llu"
    ",\"duration_ms\":%lu"
    ",\"crc32\":\"%08lx\"}",
    DEVICE_ID, session_id, (unsigned long)++seq_no, (unsigned long)millis(),
    event.event_type, (unsigned long)event.chunk_id, event.file,
    (unsigned long)event.start_frame, (unsigned long)event.end_frame,
    (unsigned long)event.start_ts_ms, (unsigned long)event.end_ts_ms,
    (unsigned long)event.sample_rate, (unsigned long)event.bits,
    (unsigned long)event.channels, (unsigned long long)event.byte_size,
    (unsigned long long)event.cumulative_bytes, (unsigned long)event.duration_ms,
    (unsigned long)event.crc32);

  Serial.println(buf);
  if (sd_available) {
    session_store_append_json_line(buf);
  }
}

void emit_battery_status() {
  PowerStatus ps = power_read(PIN_BATTERY_ADC, PIN_CHARGE_STATUS, PIN_STANDBY_STATUS);
  latest_power_status = ps;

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
  update_status_snapshot();
}

void set_last_audio_error(const char* message) {
  if (!message) {
    last_audio_error[0] = '\0';
    return;
  }
  snprintf(last_audio_error, sizeof(last_audio_error), "%s", message);
}

void set_recording_state(const char* state) {
  recording_state = state ? state : "unknown";
  update_status_snapshot();
}

void stop_audio_capture(const char* event_type, const char* next_state) {
  bool stopped_input = false;
  if (audio_active) {
    audio_store_close_chunk();
    audio_stop();
    audio_active = false;
    stopped_input = true;
    emit_event("audio_input_stopped");
  }
  if (event_type &&
      (!stopped_input || strcmp(event_type, "audio_input_stopped") != 0)) {
    emit_event(event_type);
  }
  set_recording_state(next_state ? next_state : (recording_enabled ? "armed" : "idle"));
}

bool start_new_session(const char* reason) {
  if (!sd_available || !session_store_is_ready()) {
    set_last_audio_error("sd_unavailable");
    update_status_snapshot();
    return false;
  }

  session_generation++;
  snprintf(session_id, sizeof(session_id), "D1-%lu-%02lu",
           (unsigned long)millis(), (unsigned long)session_generation);

  if (!session_store_start(session_id)) {
    set_last_audio_error("session_store_start_failed");
    update_status_snapshot();
    return false;
  }

  audio_store_set_chunk_event_callback(emit_audio_chunk_event);
  if (!audio_store_begin(session_id)) {
    set_last_audio_error("audio_store_begin_failed");
  } else {
    set_last_audio_error("");
  }

  set_recording_state(recording_enabled ? "armed" : "idle");
  emit_event_with_status("session_started", "started", reason ? reason : "");
  update_status_snapshot();
  return true;
}

void finish_current_session(const char* reason) {
  bool had_recording_request = recording_enabled || audio_active;
  recording_enabled = false;
  stop_audio_capture(had_recording_request ? "recording_stopped" : nullptr, "session_ended");
  emit_event_with_status("session_ended", "ended", reason ? reason : "");
  audio_store_stop();
  session_store_close();
  set_recording_state("idle");
  update_status_snapshot();
}

// ─── Privacy ───

bool privacy_audio_enabled() {
  return digitalRead(PIN_PRIVACY_SWITCH) == HIGH;
}

void update_status_snapshot() {
  StatusSnapshot snapshot = {};
  AudioStoreSummary audio_summary = {};
  bool has_audio_summary = audio_store_summarize_session(session_id, &audio_summary);

  snapshot.device_id = DEVICE_ID;
  snapshot.session_id = session_id;
  snapshot.privacy_audio = privacy_audio_enabled();
  snapshot.battery_adc_raw = latest_power_status.adc_raw;
  snapshot.battery_vbat = latest_power_status.vbat;
  snapshot.battery_percent = latest_power_status.percent_bucket;
  snapshot.storage_status = sd_available ? "ready" : "unavailable";
  snapshot.recording_state = recording_state;
  snapshot.audio_active = audio_active;
  snapshot.sample_rate = AUDIO_SAMPLE_RATE;
  snapshot.bits = AUDIO_BITS;
  snapshot.channels = AUDIO_CHANNELS;
  snapshot.audio_chunk_count = has_audio_summary ? audio_summary.chunk_count : 0;
  snapshot.audio_bytes_total = has_audio_summary ? audio_summary.bytes_total : 0;
  snapshot.last_audio_error = last_audio_error;
  status_server_update(snapshot);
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
      stop_audio_capture(nullptr, recording_enabled ? "blocked_privacy" : "idle");
      if (recording_enabled) {
        emit_event_with_status("recording_blocked", "blocked_privacy", "privacy_switch");
      }
    }
    update_status_snapshot();
    if (current && recording_enabled && !audio_active) {
      try_start_audio();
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
    recording_enabled = !recording_enabled;
    if (recording_enabled) {
      set_last_audio_error("");
      emit_event_with_status("recording_start_requested", "requested", "double_click");
      try_start_audio();
    } else {
      emit_event_with_status("recording_stop_requested", "requested", "double_click");
      stop_audio_capture("recording_stopped", "idle");
    }
    apply_privacy_led();
    oled_show_button_event(recording_enabled ? "REC ON" : "REC OFF");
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
      finish_current_session("button");
      start_new_session("button");
    }
  }

  if (click_count > 0 && now - last_release_ms > DOUBLE_CLICK_MS) {
    emit_click_action(click_count);
    click_count = 0;
  }
}

// ─── Audio management ───

void try_start_audio() {
  if (!recording_enabled || audio_active) {
    return;
  }
  if (!privacy_audio_enabled()) {
    set_recording_state("blocked_privacy");
    emit_event_with_status("recording_blocked", "blocked_privacy", "privacy_switch");
    return;
  }
  if (!sd_available || !session_store_is_ready() || !audio_store_is_active()) {
    recording_enabled = false;
    set_last_audio_error("sd_or_audio_store_unavailable");
    set_recording_state("blocked_storage");
    emit_event_with_status("recording_blocked", "blocked_storage", "audio_store");
    return;
  }
  if (audio_begin(PIN_I2S_BCLK, PIN_I2S_LRCLK, PIN_I2S_DATA, PIN_I2S_SPK_DATA, PIN_AUDIO_AMP_SD)) {
    audio_active = true;
    set_last_audio_error("");
    set_recording_state("recording");
    emit_event("audio_input_started");
    emit_event("audio_output_ready");
    emit_event("recording_started");
  } else {
    recording_enabled = false;
    set_last_audio_error("audio_begin_failed");
    set_recording_state("failed");
    emit_event_with_status("recording_failed", "audio_begin_failed", "audio_begin");
  }
}

void poll_audio() {
  if (!audio_active) return;

  AudioStats stats;
  int samples = audio_read_raw(raw_audio_buffer, 256, &stats);
  if (samples > 0) {
    emit_event_with_audio_level("audio_level", stats.frame_index, stats.peak, stats.rms);
    // Normalize peak to 0-255 for display (peak is 14-bit shifted, typical 0-500)
    uint8_t level = (stats.peak > 255) ? 255 : (uint8_t)stats.peak;
    oled_set_audio_level(level, (uint16_t)stats.peak);

    // Write raw PCM to audio store (SD card)
    if (audio_store_is_active()) {
      if (!audio_store_write_frame(raw_audio_buffer, samples,
                                   stats.frame_index, (uint32_t)millis())) {
        recording_enabled = false;
        set_last_audio_error("audio_store_write_failed");
        emit_event_with_status("audio_write_error", "audio_store_write_failed", "audio_store");
        stop_audio_capture("recording_stopped", "failed");
      }
    }
  }
}

bool run_status_selftest(StatusSelftestSnapshot* snapshot) {
  if (!snapshot) return false;
  memset(snapshot, 0, sizeof(StatusSelftestSnapshot));

  if (audio_active) {
    snapshot->i2s_readable = audio_is_running();
    snapshot->i2s_probe_skipped = true;
    snapshot->i2s_error = "already_recording";
    return true;
  }

  if (!privacy_audio_enabled()) {
    snapshot->i2s_error = "privacy_disabled";
    return true;
  }

  if (!audio_begin(PIN_I2S_BCLK, PIN_I2S_LRCLK, PIN_I2S_DATA, PIN_I2S_SPK_DATA, PIN_AUDIO_AMP_SD)) {
    snapshot->i2s_error = "audio_begin_failed";
    return true;
  }

  AudioStats stats = {};
  int samples = audio_read_raw(raw_audio_buffer, 256, &stats);
  audio_stop();

  snapshot->i2s_samples = samples;
  snapshot->i2s_peak = stats.peak;
  snapshot->i2s_rms = stats.rms;
  snapshot->i2s_readable = samples > 0;
  snapshot->i2s_error = samples > 0 ? "" : "audio_read_failed";
  return true;
}

bool handle_recording_control(const char* command, StatusRecordingControlResult* result) {
  if (!command || !result) return false;

  memset(result, 0, sizeof(StatusRecordingControlResult));
  bool accepted = true;

  if (strcmp(command, "start") == 0) {
    if (!recording_enabled) {
      emit_event_with_status("recording_start_requested", "requested", "http");
    }
    recording_enabled = true;
    set_last_audio_error("");
    try_start_audio();
  } else if (strcmp(command, "stop") == 0) {
    emit_event_with_status("recording_stop_requested", "requested", "http");
    recording_enabled = false;
    stop_audio_capture("recording_stopped", "idle");
  } else if (strcmp(command, "toggle") == 0) {
    if (recording_enabled || audio_active) {
      emit_event_with_status("recording_stop_requested", "requested", "http");
      recording_enabled = false;
      stop_audio_capture("recording_stopped", "idle");
    } else {
      emit_event_with_status("recording_start_requested", "requested", "http");
      recording_enabled = true;
      set_last_audio_error("");
      try_start_audio();
    }
  } else {
    accepted = false;
  }

  update_status_snapshot();
  result->accepted = accepted;
  result->recording_state = recording_state;
  result->error = last_audio_error;
  return accepted;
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

  last_privacy_state = privacy_audio_enabled();

  boot_animation();

  // Session store
  sd_available = session_store_begin();
  if (sd_available) {
    start_new_session("boot");
  }
  latest_power_status = power_read(PIN_BATTERY_ADC, PIN_CHARGE_STATUS, PIN_STANDBY_STATUS);
  update_status_snapshot();
  emit_boot_probe("storage_begin");
  oled_show_stage(sd_available ? "SD OK" : "No SD");

  // Wi-Fi status page: saved STA first, AP fallback for provisioning.
  status_server_set_selftest_provider(run_status_selftest);
  status_server_set_recording_control_provider(handle_recording_control);
  status_server_begin_network(AP_SSID, MDNS_NAME);
  emit_boot_probe("server_begin");
  oled_show_stage("WiFi");

  // BLE HID (optional)
  #ifdef BLE_HID_ENABLED
  ble_hid_begin("Cozmio Pebble D1");
  #endif
  emit_boot_probe("ble_begin");

  emit_event("firmware_ready");

  emit_boot_probe("audio_begin");
  oled_show_stage("Audio");
  if (last_privacy_state) {
    emit_event("privacy_audio_enabled");
  } else {
    emit_event("privacy_audio_disabled");
  }

  emit_boot_probe("setup_done");
  oled_show_stage("READY");
}

void loop() {
  static uint32_t last_battery_ms = 0;
  static uint32_t last_audio_status_ms = 0;

  handle_privacy_switch();
  handle_main_button();

  // Audio capture only when recording was explicitly requested.
  if (recording_enabled && privacy_audio_enabled() && !audio_active) {
    try_start_audio();
  }
  poll_audio();

  // Battery status every 30 seconds
  uint32_t now = millis();
  if (audio_active && now - last_audio_status_ms > STATUS_AUDIO_REFRESH_MS) {
    last_audio_status_ms = now;
    update_status_snapshot();
  }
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
