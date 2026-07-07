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
  const char* recording_state;
  bool audio_active;
  int sample_rate;
  int bits;
  int channels;
  uint32_t audio_chunk_count;
  uint64_t audio_bytes_total;
  const char* last_audio_error;
};

struct StatusSelftestSnapshot {
  bool i2s_readable;
  bool i2s_probe_skipped;
  int i2s_samples;
  int32_t i2s_peak;
  float i2s_rms;
  const char* i2s_error;
};

struct StatusRecordingControlResult {
  bool accepted;
  const char* recording_state;
  const char* error;
};

typedef bool (*StatusSelftestProvider)(StatusSelftestSnapshot* snapshot);
typedef bool (*StatusRecordingControlProvider)(const char* command,
                                               StatusRecordingControlResult* result);

bool status_server_begin_network(const char* fallback_ap_ssid, const char* mdns_name);
void status_server_update(const StatusSnapshot& snapshot);
void status_server_set_selftest_provider(StatusSelftestProvider provider);
void status_server_set_recording_control_provider(StatusRecordingControlProvider provider);
void status_server_poll();
bool status_server_is_running();
