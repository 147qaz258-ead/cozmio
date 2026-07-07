#include "local_status_server.h"
#include "audio_store.h"
#include "pebble_wifi.h"
#include "session_store.h"
#include <WebServer.h>
#include <string.h>

namespace {

WebServer server(80);
bool server_active = false;
StatusSnapshot current_snapshot = {};
StatusSelftestProvider selftest_provider = nullptr;
StatusRecordingControlProvider recording_control_provider = nullptr;

const char* safe_str(const char* value) {
  return value ? value : "";
}

void append_bool(String& json, bool value) {
  json += value ? "true" : "false";
}

void append_json_string(String& json, const char* value) {
  json += "\"";
  for (const char* cursor = safe_str(value); *cursor != '\0'; cursor++) {
    switch (*cursor) {
      case '"':
        json += "\\\"";
        break;
      case '\\':
        json += "\\\\";
        break;
      case '\n':
        json += "\\n";
        break;
      case '\r':
        json += "\\r";
        break;
      case '\t':
        json += "\\t";
        break;
      default:
        if ((unsigned char)*cursor < 0x20) {
          json += " ";
        } else {
          json += *cursor;
        }
        break;
    }
  }
  json += "\"";
}

void send_u64(uint64_t value) {
  char buf[24];
  snprintf(buf, sizeof(buf), "%llu", (unsigned long long)value);
  server.sendContent(buf);
}

void append_u64(String& json, uint64_t value) {
  char buf[24];
  snprintf(buf, sizeof(buf), "%llu", (unsigned long long)value);
  json += buf;
}

void append_storage_json(String& json, bool include_stats_available) {
  SessionStoreStorageStats storage_stats = {};
  bool has_storage_stats = session_store_get_storage_stats(&storage_stats);
  json += "\"storage\":{\"status\":";
  append_json_string(json, current_snapshot.storage_status);
  json += ",\"mounted\":";
  append_bool(json, storage_stats.mounted);
  if (include_stats_available) {
    json += ",\"stats_available\":";
    append_bool(json, has_storage_stats);
  }
  if (has_storage_stats) {
    json += ",\"total_bytes\":";
    append_u64(json, storage_stats.total_bytes);
    json += ",\"used_bytes\":";
    append_u64(json, storage_stats.used_bytes);
    json += ",\"free_bytes\":";
    append_u64(json, storage_stats.free_bytes);
  }
  json += "}";
}

void append_wifi_json(String& json) {
  PebbleWifiSnapshot wifi = {};
  pebble_wifi_snapshot(&wifi);

  json += "\"wifi\":{\"mode\":";
  append_json_string(json, wifi.mode);
  json += ",\"status\":";
  append_json_string(json, wifi.status);
  json += ",\"ip\":";
  append_json_string(json, wifi.sta_connected ? wifi.sta_ip : wifi.ap_ip);
  json += ",\"sta_ip\":";
  append_json_string(json, wifi.sta_ip);
  json += ",\"ap_ip\":";
  append_json_string(json, wifi.ap_ip);
  json += ",\"sta_ssid\":";
  append_json_string(json, wifi.sta_ssid);
  json += ",\"ap_ssid\":";
  append_json_string(json, wifi.ap_ssid);
  json += ",\"mdns\":";
  append_json_string(json, wifi.mdns_name);
  json += ",\"sta_configured\":";
  append_bool(json, wifi.sta_configured);
  json += ",\"sta_connected\":";
  append_bool(json, wifi.sta_connected);
  json += ",\"ap_active\":";
  append_bool(json, wifi.ap_active);
  json += ",\"mdns_active\":";
  append_bool(json, wifi.mdns_active);
  json += ",\"rssi\":";
  json += String(wifi.rssi);
  json += "}";
}

void send_error(int code, const char* error, const char* message) {
  String json = "{";
  json += "\"error\":\"";
  json += error;
  json += "\",\"message\":\"";
  json += message;
  json += "\"}";
  server.send(code, "application/json", json);
}

bool parse_json_string_field(const String& body, const char* key, char* out, size_t out_size) {
  if (!key || !out || out_size == 0) return false;
  out[0] = '\0';

  String pattern = "\"" + String(key) + "\"";
  int key_index = body.indexOf(pattern);
  if (key_index < 0) return false;

  int colon = body.indexOf(':', key_index + pattern.length());
  if (colon < 0) return false;

  int start = body.indexOf('"', colon + 1);
  if (start < 0) return false;
  start++;

  size_t written = 0;
  bool escaping = false;
  for (int i = start; i < body.length(); i++) {
    char c = body.charAt(i);
    if (escaping) {
      if (written < out_size - 1) {
        out[written++] = c;
      }
      escaping = false;
      continue;
    }
    if (c == '\\') {
      escaping = true;
      continue;
    }
    if (c == '"') {
      out[written] = '\0';
      return true;
    }
    if (written < out_size - 1) {
      out[written++] = c;
    }
  }

  out[written] = '\0';
  return written > 0;
}

void request_field(const char* key, char* out, size_t out_size) {
  if (!out || out_size == 0) return;
  out[0] = '\0';
  if (server.hasArg(key)) {
    server.arg(key).toCharArray(out, out_size);
    return;
  }
  parse_json_string_field(server.arg("plain"), key, out, out_size);
}

void handle_status() {
  String json = "{";
  json += "\"device_id\":";
  append_json_string(json, current_snapshot.device_id);
  json += ",\"session_id\":";
  append_json_string(json, current_snapshot.session_id);
  json += ",\"privacy_audio\":\"" + String(current_snapshot.privacy_audio ? "enabled" : "disabled") + "\"";
  json += ",\"recording_state\":";
  append_json_string(json, current_snapshot.recording_state);
  json += ",\"audio_active\":";
  append_bool(json, current_snapshot.audio_active);
  json += ",\"sample_rate\":" + String(current_snapshot.sample_rate);
  json += ",\"bits\":" + String(current_snapshot.bits);
  json += ",\"channels\":" + String(current_snapshot.channels);
  json += ",\"audio_chunk_count\":";
  append_u64(json, current_snapshot.audio_chunk_count);
  json += ",\"audio_bytes_total\":";
  append_u64(json, current_snapshot.audio_bytes_total);
  json += ",\"last_audio_error\":";
  append_json_string(json, current_snapshot.last_audio_error);
  json += ",\"battery\":{";
  json += "\"adc_raw\":" + String(current_snapshot.battery_adc_raw);
  json += ",\"vbat\":" + String(current_snapshot.battery_vbat, 2);
  json += ",\"percent\":" + String(current_snapshot.battery_percent);
  json += "}";
  json += ",";
  append_storage_json(json, false);
  json += ",";
  append_wifi_json(json);
  json += "}";
  server.send(200, "application/json", json);
}

void handle_diagnostics() {
  AudioStoreSummary audio_summary = {};
  bool has_audio_summary =
    audio_store_summarize_session(current_snapshot.session_id, &audio_summary);

  String json = "{";
  json += "\"status_server_running\":";
  append_bool(json, server_active);
  json += ",";
  append_storage_json(json, true);
  json += ",\"session_id\":";
  append_json_string(json, current_snapshot.session_id);
  json += ",\"audio_summary_available\":";
  append_bool(json, has_audio_summary);
  json += ",\"audio_chunk_count\":";
  append_u64(json, has_audio_summary ? audio_summary.chunk_count : 0);
  json += ",\"audio_bytes_total\":";
  append_u64(json, has_audio_summary ? audio_summary.bytes_total : 0);
  json += ",\"has_audio_time_range\":";
  append_bool(json, has_audio_summary && audio_summary.has_time_range);
  json += ",\"last_audio_error\":";
  append_json_string(json, current_snapshot.last_audio_error);
  json += "}";
  server.send(200, "application/json", json);
}

void handle_selftest() {
  AudioStoreReadbackStatus audio_readback = {};
  bool has_audio_readback =
    audio_store_readback_selftest(current_snapshot.session_id, &audio_readback);
  bool storage_write_ok = session_store_write_probe();
  StatusSelftestSnapshot i2s = {};
  bool has_i2s_probe = selftest_provider ? selftest_provider(&i2s) : false;

  String json = "{";
  json += "\"status_server_running\":";
  append_bool(json, server_active);
  json += ",";
  append_storage_json(json, true);
  json += ",\"storage_write_probe\":";
  append_bool(json, storage_write_ok);
  json += ",\"session_id\":";
  append_json_string(json, current_snapshot.session_id);
  json += ",\"audio_readback\":{\"available\":";
  append_bool(json, has_audio_readback);
  json += ",\"summary_available\":";
  append_bool(json, audio_readback.summary_available);
  json += ",\"manifest_readable\":";
  append_bool(json, audio_readback.manifest_readable);
  json += ",\"last_chunk_readable\":";
  append_bool(json, audio_readback.last_chunk_readable);
  json += ",\"chunk_count\":";
  append_u64(json, audio_readback.chunk_count);
  json += ",\"bytes_total\":";
  append_u64(json, audio_readback.bytes_total);
  json += ",\"last_chunk_file\":";
  append_json_string(json, audio_readback.last_chunk_file);
  json += ",\"last_chunk_bytes\":";
  append_u64(json, audio_readback.last_chunk_bytes);
  json += "}";
  json += ",\"i2s_probe\":{\"available\":";
  append_bool(json, has_i2s_probe);
  json += ",\"readable\":";
  append_bool(json, i2s.i2s_readable);
  json += ",\"skipped\":";
  append_bool(json, i2s.i2s_probe_skipped);
  json += ",\"samples\":";
  append_u64(json, i2s.i2s_samples < 0 ? 0 : (uint64_t)i2s.i2s_samples);
  json += ",\"peak\":";
  append_u64(json, i2s.i2s_peak < 0 ? 0 : (uint64_t)i2s.i2s_peak);
  json += ",\"rms\":";
  json += String(i2s.i2s_rms, 2);
  json += ",\"error\":";
  append_json_string(json, i2s.i2s_error);
  json += "}";
  json += ",\"last_audio_error\":";
  append_json_string(json, current_snapshot.last_audio_error);
  json += "}";
  server.send(200, "application/json", json);
}

void handle_recording_control(const char* command) {
  if (!recording_control_provider) {
    send_error(503, "recording_control_unavailable", "Recording control is not registered");
    return;
  }

  StatusRecordingControlResult result = {};
  bool ok = recording_control_provider(command, &result);
  String json = "{";
  json += "\"command\":";
  append_json_string(json, command);
  json += ",\"accepted\":";
  append_bool(json, ok && result.accepted);
  json += ",\"recording_state\":";
  append_json_string(json, result.recording_state ? result.recording_state
                                                   : current_snapshot.recording_state);
  json += ",\"audio_active\":";
  append_bool(json, current_snapshot.audio_active);
  json += ",\"last_audio_error\":";
  append_json_string(json, result.error ? result.error : current_snapshot.last_audio_error);
  json += "}";
  server.send(ok ? 200 : 409, "application/json", json);
}

void handle_wifi_status() {
  String json = "{";
  append_wifi_json(json);
  json += "}";
  server.send(200, "application/json", json);
}

void handle_wifi_configure() {
  char ssid[33] = {0};
  char password[65] = {0};
  request_field("ssid", ssid, sizeof(ssid));
  request_field("password", password, sizeof(password));

  if (ssid[0] == '\0') {
    send_error(400, "missing_ssid", "Wi-Fi SSID is required");
    return;
  }

  bool connected = pebble_wifi_configure_sta(ssid, password, true);

  String json = "{";
  json += "\"accepted\":";
  append_bool(json, true);
  json += ",\"connected\":";
  append_bool(json, connected);
  json += ",\"restart_recommended\":";
  append_bool(json, true);
  json += ",";
  append_wifi_json(json);
  json += "}";
  server.send(connected ? 200 : 202, "application/json", json);
}

void handle_wifi_clear() {
  bool ok = pebble_wifi_clear_sta();
  String json = "{";
  json += "\"accepted\":";
  append_bool(json, ok);
  json += ",";
  append_wifi_json(json);
  json += "}";
  server.send(ok ? 200 : 409, "application/json", json);
}

struct SessionsResponseContext {
  bool first;
};

bool send_session_summary(const SessionSummary& summary, void* context) {
  SessionsResponseContext* response = static_cast<SessionsResponseContext*>(context);
  if (!response->first) {
    server.sendContent(",");
  }
  response->first = false;

  server.sendContent("{\"session_id\":\"");
  server.sendContent(summary.session_id);
  server.sendContent("\",\"device_id\":\"");
  server.sendContent(safe_str(current_snapshot.device_id));
  server.sendContent("\",\"started_at_ms\":");
  send_u64(summary.started_at_ms);
  server.sendContent(",\"duration_ms\":");
  send_u64(summary.duration_ms);
  server.sendContent(",\"event_count\":");
  send_u64(summary.event_count);
  server.sendContent(",\"audio_chunk_count\":");
  send_u64(summary.audio_chunk_count);
  server.sendContent(",\"bytes_total\":");
  send_u64(summary.bytes_total);
  server.sendContent(",\"storage_path\":\"");
  server.sendContent(summary.storage_path);
  server.sendContent("\"}");

  return true;
}

void handle_sessions() {
  if (!session_store_is_ready()) {
    send_error(503, "sd_unavailable", "SD card is not ready");
    return;
  }

  server.setContentLength(CONTENT_LENGTH_UNKNOWN);
  server.send(200, "application/json", "");
  server.sendContent("{\"sessions\":[");

  SessionsResponseContext context = {true};
  SessionStoreError error = session_store_for_each_session(send_session_summary, &context);
  if (error != SESSION_STORE_OK) {
    server.sendContent("],\"warning\":\"session_scan_failed\"");
  } else {
    server.sendContent("]");
  }
  server.sendContent("}");
}

void send_store_error(SessionStoreError error) {
  switch (error) {
    case SESSION_STORE_SD_UNAVAILABLE:
      send_error(503, "sd_unavailable", "SD card is not ready");
      break;
    case SESSION_STORE_INVALID_SESSION_ID:
      send_error(400, "invalid_session_id", "Session id is invalid");
      break;
    case SESSION_STORE_SESSION_NOT_FOUND:
      send_error(404, "session_not_found", "Session does not exist");
      break;
    case SESSION_STORE_EVENTS_NOT_FOUND:
      send_error(404, "events_not_found", "Session events file does not exist");
      break;
    case SESSION_STORE_OPEN_FAILED:
      send_error(500, "open_failed", "Could not open session data");
      break;
    case SESSION_STORE_OK:
    default:
      send_error(500, "internal_error", "Unexpected session store state");
      break;
  }
}

void send_audio_error(AudioStoreError error) {
  switch (error) {
    case AUDIO_STORE_SD_UNAVAILABLE:
      send_error(503, "sd_unavailable", "SD card is not ready");
      break;
    case AUDIO_STORE_INVALID_SESSION_ID:
      send_error(400, "invalid_session_id", "Session id is invalid");
      break;
    case AUDIO_STORE_SESSION_NOT_FOUND:
      send_error(404, "session_not_found", "Session does not exist");
      break;
    case AUDIO_STORE_MANIFEST_NOT_FOUND:
      send_error(404, "audio_manifest_not_found", "Audio manifest does not exist");
      break;
    case AUDIO_STORE_INVALID_CHUNK_FILE:
      send_error(400, "invalid_chunk_file", "Audio chunk filename is invalid");
      break;
    case AUDIO_STORE_CHUNK_NOT_FOUND:
      send_error(404, "audio_chunk_not_found", "Audio chunk does not exist");
      break;
    case AUDIO_STORE_OPEN_FAILED:
      send_error(500, "open_failed", "Could not open audio data");
      break;
    case AUDIO_STORE_OK:
    default:
      send_error(500, "internal_error", "Unexpected audio store state");
      break;
  }
}

void send_buffered_char(char c, char* buffer, size_t* buffer_len, size_t buffer_size) {
  if (*buffer_len >= buffer_size - 1) {
    buffer[*buffer_len] = '\0';
    server.sendContent(buffer);
    *buffer_len = 0;
  }
  buffer[*buffer_len] = c;
  (*buffer_len)++;
}

void flush_buffer(char* buffer, size_t* buffer_len) {
  if (*buffer_len == 0) return;
  buffer[*buffer_len] = '\0';
  server.sendContent(buffer);
  *buffer_len = 0;
}

void stream_jsonl_records(File& jsonl_file) {
  bool first_record = true;
  bool in_line = false;
  char buffer[256];
  size_t buffer_len = 0;

  while (jsonl_file.available()) {
    int raw = jsonl_file.read();
    if (raw < 0) break;

    char c = (char)raw;
    if (c == '\r') {
      continue;
    }
    if (c == '\n') {
      in_line = false;
      continue;
    }

    if (!in_line) {
      if (c == ' ' || c == '\t') {
        continue;
      }
      if (!first_record) {
        send_buffered_char(',', buffer, &buffer_len, sizeof(buffer));
      }
      first_record = false;
      in_line = true;
    }

    send_buffered_char(c, buffer, &buffer_len, sizeof(buffer));
  }

  flush_buffer(buffer, &buffer_len);
}

void handle_session_events(const char* session_id) {
  File events_file;
  SessionStoreError error = session_store_open_events(session_id, events_file);
  if (error != SESSION_STORE_OK) {
    send_store_error(error);
    return;
  }

  server.setContentLength(CONTENT_LENGTH_UNKNOWN);
  server.send(200, "application/json", "");
  server.sendContent("{\"session_id\":\"");
  server.sendContent(session_id);
  server.sendContent("\",\"events\":[");
  stream_jsonl_records(events_file);
  server.sendContent("]}");
  events_file.close();
}

void handle_audio_manifest(const char* session_id) {
  File manifest_file;
  AudioStoreError error = audio_store_open_manifest(session_id, manifest_file);
  if (error != AUDIO_STORE_OK) {
    send_audio_error(error);
    return;
  }

  server.setContentLength(CONTENT_LENGTH_UNKNOWN);
  server.send(200, "application/json", "");
  server.sendContent("{\"session_id\":\"");
  server.sendContent(session_id);
  server.sendContent("\",\"manifest\":[");
  stream_jsonl_records(manifest_file);
  server.sendContent("]}");
  manifest_file.close();
}

void handle_audio_chunk(const char* session_id, const char* chunk_file_name) {
  File chunk_file;
  AudioStoreError error = audio_store_open_chunk(session_id, chunk_file_name, chunk_file);
  if (error != AUDIO_STORE_OK) {
    send_audio_error(error);
    return;
  }

  server.streamFile(chunk_file, "application/octet-stream");
  chunk_file.close();
}

void handle_not_found() {
  const String uri = server.uri();
  const char* prefix = "/sessions/";
  const char* suffix = "/events";
  const size_t prefix_len = strlen(prefix);
  const size_t suffix_len = strlen(suffix);
  const char* manifest_suffix = "/audio/manifest";
  const size_t manifest_suffix_len = strlen(manifest_suffix);

  if (server.method() == HTTP_GET &&
      uri.startsWith(prefix) &&
      uri.endsWith(suffix) &&
      uri.length() > prefix_len + suffix_len) {
    String session_id = uri.substring(prefix_len, uri.length() - suffix_len);
    char session_id_buf[80];
    if (session_id.length() >= sizeof(session_id_buf)) {
      send_error(400, "invalid_session_id", "Session id is invalid");
      return;
    }
    session_id.toCharArray(session_id_buf, sizeof(session_id_buf));
    handle_session_events(session_id_buf);
    return;
  }

  if (server.method() == HTTP_GET &&
      uri.startsWith(prefix) &&
      uri.endsWith(manifest_suffix) &&
      uri.length() > prefix_len + manifest_suffix_len) {
    String session_id = uri.substring(prefix_len, uri.length() - manifest_suffix_len);
    char session_id_buf[80];
    if (session_id.length() >= sizeof(session_id_buf)) {
      send_error(400, "invalid_session_id", "Session id is invalid");
      return;
    }
    session_id.toCharArray(session_id_buf, sizeof(session_id_buf));
    handle_audio_manifest(session_id_buf);
    return;
  }

  const char* audio_prefix = "/audio/";
  int audio_index = uri.indexOf(audio_prefix, prefix_len);
  if (server.method() == HTTP_GET &&
      uri.startsWith(prefix) &&
      audio_index > (int)prefix_len &&
      audio_index + (int)strlen(audio_prefix) < uri.length()) {
    String session_id = uri.substring(prefix_len, audio_index);
    String chunk_file = uri.substring(audio_index + strlen(audio_prefix));
    char session_id_buf[80];
    char chunk_file_buf[80];
    if (session_id.length() >= sizeof(session_id_buf)) {
      send_error(400, "invalid_session_id", "Session id is invalid");
      return;
    }
    if (chunk_file.length() >= sizeof(chunk_file_buf)) {
      send_error(400, "invalid_chunk_file", "Audio chunk filename is invalid");
      return;
    }
    session_id.toCharArray(session_id_buf, sizeof(session_id_buf));
    chunk_file.toCharArray(chunk_file_buf, sizeof(chunk_file_buf));
    handle_audio_chunk(session_id_buf, chunk_file_buf);
    return;
  }

  server.send(404, "application/json", "{\"error\":\"not_found\"}");
}

}  // namespace

bool status_server_begin_network(const char* fallback_ap_ssid, const char* mdns_name) {
  bool network_ok = pebble_wifi_begin(fallback_ap_ssid, mdns_name);

  server_active = true;
  server.on("/status", HTTP_GET, handle_status);
  server.on("/diagnostics", HTTP_GET, handle_diagnostics);
  server.on("/selftest", HTTP_GET, handle_selftest);
  server.on("/wifi/status", HTTP_GET, handle_wifi_status);
  server.on("/wifi/configure", HTTP_POST, handle_wifi_configure);
  server.on("/wifi/clear", HTTP_POST, handle_wifi_clear);
  server.on("/recording/start", HTTP_POST, []() { handle_recording_control("start"); });
  server.on("/recording/stop", HTTP_POST, []() { handle_recording_control("stop"); });
  server.on("/recording/toggle", HTTP_POST, []() { handle_recording_control("toggle"); });
  server.on("/sessions", HTTP_GET, handle_sessions);
  server.onNotFound(handle_not_found);
  server.begin();
  return network_ok;
}

void status_server_update(const StatusSnapshot& snapshot) {
  current_snapshot = snapshot;
}

void status_server_set_selftest_provider(StatusSelftestProvider provider) {
  selftest_provider = provider;
}

void status_server_set_recording_control_provider(StatusRecordingControlProvider provider) {
  recording_control_provider = provider;
}

void status_server_poll() {
  if (server_active) {
    pebble_wifi_poll();
    server.handleClient();
  }
}

bool status_server_is_running() {
  return server_active;
}
