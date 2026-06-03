#include "session_store.h"
#include <SD.h>
#include <SPI.h>

namespace {

bool sd_ready = false;
File current_file;
char session_path[128] = {0};

}  // namespace

bool session_store_begin() {
  sd_ready = SD.begin();
  return sd_ready;
}

bool session_store_is_ready() {
  return sd_ready;
}

bool session_store_start(const char* session_id) {
  if (!sd_ready) return false;

  snprintf(session_path, sizeof(session_path), "/sessions/%s", session_id);
  SD.mkdir(session_path);

  char events_path[160];
  snprintf(events_path, sizeof(events_path), "%s/events.jsonl", session_path);

  current_file = SD.open(events_path, FILE_WRITE);
  if (!current_file) {
    Serial.println("{\"event_type\":\"storage_status\",\"status\":\"failed\"}");
    return false;
  }

  Serial.println("{\"event_type\":\"storage_status\",\"status\":\"ready\"}");
  return true;
}

bool session_store_append_json_line(const char* line) {
  if (!sd_ready || !current_file) return false;

  size_t written = current_file.println(line);
  current_file.flush();

  if (written == 0) {
    Serial.println("{\"event_type\":\"storage_write_failed\"}");
    return false;
  }
  return true;
}

bool session_store_close() {
  if (current_file) {
    current_file.close();
  }
  return true;
}
