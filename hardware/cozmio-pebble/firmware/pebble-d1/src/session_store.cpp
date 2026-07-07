#include "session_store.h"
#include "audio_store.h"
#include <SD.h>
#include <SPI.h>
#include <string.h>

namespace {

bool sd_ready = false;
File current_file;
char session_path[128] = {0};

struct JsonlStats {
  uint32_t line_count;
  uint64_t first_ts_ms;
  uint64_t last_ts_ms;
  bool has_time_range;
};

bool is_safe_session_char(char c) {
  return (c >= 'A' && c <= 'Z') ||
         (c >= 'a' && c <= 'z') ||
         (c >= '0' && c <= '9') ||
         c == '-' || c == '_' || c == '.';
}

const char* base_name(const char* path) {
  if (!path) return "";
  const char* last = strrchr(path, '/');
  return last ? last + 1 : path;
}

bool build_session_path(const char* session_id, char* out, size_t out_size) {
  if (!session_store_is_valid_session_id(session_id) || out_size == 0) {
    return false;
  }
  int written = snprintf(out, out_size, "/sessions/%s", session_id);
  return written > 0 && (size_t)written < out_size;
}

bool build_events_path(const char* session_id, char* out, size_t out_size) {
  if (!session_store_is_valid_session_id(session_id) || out_size == 0) {
    return false;
  }
  int written = snprintf(out, out_size, "/sessions/%s/events.jsonl", session_id);
  return written > 0 && (size_t)written < out_size;
}

bool parse_u64_json_field(const char* line, const char* field_name, uint64_t* out) {
  if (!line || !field_name || !out) return false;

  const char* field = strstr(line, field_name);
  if (!field) return false;

  const char* colon = strchr(field, ':');
  if (!colon) return false;

  const char* cursor = colon + 1;
  while (*cursor == ' ' || *cursor == '\t') {
    cursor++;
  }
  if (*cursor < '0' || *cursor > '9') return false;

  uint64_t value = 0;
  while (*cursor >= '0' && *cursor <= '9') {
    value = value * 10 + (uint64_t)(*cursor - '0');
    cursor++;
  }

  *out = value;
  return true;
}

JsonlStats scan_event_jsonl(const char* path) {
  JsonlStats stats = {};
  File file = SD.open(path, FILE_READ);
  if (!file) return stats;

  char line[512];

  while (file.available()) {
    size_t n = file.readBytesUntil('\n', line, sizeof(line) - 1);
    if (n == 0) continue;

    line[n] = '\0';
    size_t start = 0;
    while (line[start] == ' ' || line[start] == '\t' || line[start] == '\r') {
      start++;
    }
    if (line[start] == '\0') continue;

    stats.line_count++;

    uint64_t ts_ms = 0;
    if (parse_u64_json_field(line + start, "\"ts_ms\"", &ts_ms)) {
      if (!stats.has_time_range || ts_ms < stats.first_ts_ms) {
        stats.first_ts_ms = ts_ms;
      }
      if (!stats.has_time_range || ts_ms > stats.last_ts_ms) {
        stats.last_ts_ms = ts_ms;
      }
      stats.has_time_range = true;
    }

    if (n == sizeof(line) - 1) {
      while (file.available()) {
        int c = file.read();
        if (c == '\n' || c < 0) break;
      }
    }
  }

  file.close();
  return stats;
}

uint64_t file_size_if_present(const char* path) {
  File file = SD.open(path, FILE_READ);
  if (!file) return 0;
  uint64_t size = file.size();
  file.close();
  return size;
}

void merge_time_range(uint64_t first_ts_ms,
                      uint64_t last_ts_ms,
                      bool has_time_range,
                      uint64_t* merged_first,
                      uint64_t* merged_last,
                      bool* merged_has_range) {
  if (!has_time_range || !merged_first || !merged_last || !merged_has_range) {
    return;
  }

  if (!*merged_has_range || first_ts_ms < *merged_first) {
    *merged_first = first_ts_ms;
  }
  if (!*merged_has_range || last_ts_ms > *merged_last) {
    *merged_last = last_ts_ms;
  }
  *merged_has_range = true;
}

bool fill_session_summary(const char* session_id, SessionSummary* summary) {
  if (!summary || !session_store_is_valid_session_id(session_id)) {
    return false;
  }

  char events_path[160];
  if (!build_events_path(session_id, events_path, sizeof(events_path))) {
    return false;
  }

  if (!SD.exists(events_path)) {
    return false;
  }

  memset(summary, 0, sizeof(SessionSummary));
  snprintf(summary->session_id, sizeof(summary->session_id), "%s", session_id);
  snprintf(summary->storage_path, sizeof(summary->storage_path), "/sessions/%s", session_id);

  JsonlStats event_stats = scan_event_jsonl(events_path);
  summary->event_count = event_stats.line_count;
  summary->bytes_total = file_size_if_present(events_path);

  uint64_t first_ts_ms = 0;
  uint64_t last_ts_ms = 0;
  bool has_time_range = false;
  merge_time_range(event_stats.first_ts_ms, event_stats.last_ts_ms,
                   event_stats.has_time_range,
                   &first_ts_ms, &last_ts_ms, &has_time_range);

  AudioStoreSummary audio_summary = {};
  if (audio_store_summarize_session(session_id, &audio_summary)) {
    summary->audio_chunk_count = audio_summary.chunk_count;
    summary->bytes_total += audio_summary.bytes_total;
    merge_time_range(audio_summary.first_ts_ms, audio_summary.last_ts_ms,
                     audio_summary.has_time_range,
                     &first_ts_ms, &last_ts_ms, &has_time_range);
  }

  summary->started_at_ms = has_time_range ? first_ts_ms : 0;
  summary->duration_ms = has_time_range && last_ts_ms >= first_ts_ms
    ? last_ts_ms - first_ts_ms
    : 0;

  return true;
}

}  // namespace

bool session_store_begin() {
  sd_ready = SD.begin();
  if (sd_ready) {
    SD.mkdir("/sessions");
  }
  return sd_ready;
}

bool session_store_is_ready() {
  return sd_ready;
}

bool session_store_get_storage_stats(SessionStoreStorageStats* stats) {
  if (!stats) return false;

  memset(stats, 0, sizeof(SessionStoreStorageStats));
  stats->mounted = sd_ready;
  if (!sd_ready) {
    return false;
  }

  stats->total_bytes = SD.totalBytes();
  stats->used_bytes = SD.usedBytes();
  stats->free_bytes = stats->total_bytes >= stats->used_bytes
    ? stats->total_bytes - stats->used_bytes
    : 0;
  return true;
}

bool session_store_write_probe() {
  if (!sd_ready) return false;

  SD.mkdir("/sessions");
  const char* probe_path = "/sessions/selftest_write.tmp";
  File file = SD.open(probe_path, FILE_WRITE);
  if (!file) {
    return false;
  }

  size_t written = file.println("{\"probe\":\"storage_write\"}");
  file.flush();
  file.close();
  if (written == 0) {
    return false;
  }

  SD.remove(probe_path);
  return true;
}

bool session_store_start(const char* session_id) {
  if (!sd_ready) return false;
  if (!session_store_is_valid_session_id(session_id)) return false;

  SD.mkdir("/sessions");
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

bool session_store_is_valid_session_id(const char* session_id) {
  if (!session_id || session_id[0] == '\0') return false;
  if (strcmp(session_id, ".") == 0 || strcmp(session_id, "..") == 0) return false;

  size_t len = 0;
  for (const char* cursor = session_id; *cursor != '\0'; cursor++) {
    if (!is_safe_session_char(*cursor)) return false;
    len++;
    if (len >= 80) return false;
  }

  return true;
}

SessionStoreError session_store_for_each_session(SessionSummaryCallback callback, void* context) {
  if (!sd_ready) return SESSION_STORE_SD_UNAVAILABLE;
  if (current_file) current_file.flush();

  File sessions_dir = SD.open("/sessions", FILE_READ);
  if (!sessions_dir) {
    return SESSION_STORE_OK;
  }
  if (!sessions_dir.isDirectory()) {
    sessions_dir.close();
    return SESSION_STORE_OPEN_FAILED;
  }

  File entry = sessions_dir.openNextFile();
  while (entry) {
    if (entry.isDirectory()) {
      const char* session_id = base_name(entry.name());
      SessionSummary summary = {};
      if (fill_session_summary(session_id, &summary)) {
        if (callback && !callback(summary, context)) {
          entry.close();
          sessions_dir.close();
          return SESSION_STORE_OK;
        }
      }
    }
    entry.close();
    entry = sessions_dir.openNextFile();
  }

  sessions_dir.close();
  return SESSION_STORE_OK;
}

SessionStoreError session_store_open_events(const char* session_id, File& events_file) {
  if (!session_store_is_valid_session_id(session_id)) return SESSION_STORE_INVALID_SESSION_ID;
  if (!sd_ready) return SESSION_STORE_SD_UNAVAILABLE;

  if (current_file) current_file.flush();

  char path[128];
  if (!build_session_path(session_id, path, sizeof(path))) {
    return SESSION_STORE_INVALID_SESSION_ID;
  }

  File session_dir = SD.open(path, FILE_READ);
  if (!session_dir || !session_dir.isDirectory()) {
    if (session_dir) session_dir.close();
    return SESSION_STORE_SESSION_NOT_FOUND;
  }
  session_dir.close();

  char events_path[160];
  if (!build_events_path(session_id, events_path, sizeof(events_path))) {
    return SESSION_STORE_INVALID_SESSION_ID;
  }
  if (!SD.exists(events_path)) {
    return SESSION_STORE_EVENTS_NOT_FOUND;
  }

  events_file = SD.open(events_path, FILE_READ);
  if (!events_file) {
    return SESSION_STORE_OPEN_FAILED;
  }

  return SESSION_STORE_OK;
}
