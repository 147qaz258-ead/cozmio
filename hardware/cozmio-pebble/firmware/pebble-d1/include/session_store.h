#pragma once

#include <Arduino.h>
#include <FS.h>

enum SessionStoreError {
  SESSION_STORE_OK = 0,
  SESSION_STORE_SD_UNAVAILABLE,
  SESSION_STORE_INVALID_SESSION_ID,
  SESSION_STORE_SESSION_NOT_FOUND,
  SESSION_STORE_EVENTS_NOT_FOUND,
  SESSION_STORE_OPEN_FAILED
};

struct SessionSummary {
  char session_id[80];
  char storage_path[128];
  uint64_t started_at_ms;
  uint64_t duration_ms;
  uint32_t event_count;
  uint32_t audio_chunk_count;
  uint64_t bytes_total;
};

struct SessionStoreStorageStats {
  bool mounted;
  uint64_t total_bytes;
  uint64_t used_bytes;
  uint64_t free_bytes;
};

typedef bool (*SessionSummaryCallback)(const SessionSummary& summary, void* context);

bool session_store_begin();
bool session_store_start(const char* session_id);
bool session_store_append_json_line(const char* line);
bool session_store_close();
bool session_store_is_ready();
bool session_store_get_storage_stats(SessionStoreStorageStats* stats);
bool session_store_write_probe();
bool session_store_is_valid_session_id(const char* session_id);
SessionStoreError session_store_for_each_session(SessionSummaryCallback callback, void* context);
SessionStoreError session_store_open_events(const char* session_id, File& events_file);
