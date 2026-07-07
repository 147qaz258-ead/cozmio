#include "audio_store.h"
#include "session_store.h"
#include <SD.h>
#include <inttypes.h>
#include <string.h>

namespace {

constexpr uint32_t FRAMES_PER_CHUNK = 625;  // ~10 seconds at 16 kHz / 256 samples
constexpr uint32_t SAMPLES_PER_FRAME = 256;
constexpr int SAMPLE_RATE = 16000;
constexpr int BITS_PER_SAMPLE = 32;
constexpr int CHANNELS = 1;

bool active = false;
char audio_dir[160] = {0};
char manifest_path[180] = {0};

File chunk_file;
File manifest_file;
AudioStoreChunkEventCallback chunk_event_callback = nullptr;
uint32_t chunk_id = 0;
uint32_t chunk_start_frame = 0;
uint32_t chunk_start_ts_ms = 0;
uint32_t frames_in_chunk = 0;
uint64_t chunk_bytes_written = 0;
uint64_t cumulative_audio_bytes = 0;
uint32_t chunk_crc32 = 0xFFFFFFFF;
bool chunk_open_event_emitted = false;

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

bool build_audio_dir_path(const char* session_id, char* out, size_t out_size) {
  if (!session_store_is_valid_session_id(session_id) || out_size == 0) {
    return false;
  }
  int written = snprintf(out, out_size, "/sessions/%s/audio", session_id);
  return written > 0 && (size_t)written < out_size;
}

bool build_manifest_path(const char* session_id, char* out, size_t out_size) {
  if (!session_store_is_valid_session_id(session_id) || out_size == 0) {
    return false;
  }
  int written = snprintf(out, out_size,
                         "/sessions/%s/audio/audio_manifest.jsonl",
                         session_id);
  return written > 0 && (size_t)written < out_size;
}

bool build_chunk_path(const char* session_id,
                      const char* chunk_file,
                      char* out,
                      size_t out_size) {
  if (!session_store_is_valid_session_id(session_id) ||
      !audio_store_is_valid_chunk_file(chunk_file) ||
      out_size == 0) {
    return false;
  }
  int written = snprintf(out, out_size,
                         "/sessions/%s/audio/%s",
                         session_id, chunk_file);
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

uint32_t crc32_update(uint32_t crc, const uint8_t* data, size_t len) {
  while (len--) {
    crc ^= *data++;
    for (uint8_t i = 0; i < 8; i++) {
      crc = (crc >> 1) ^ (0xEDB88320UL & (uint32_t)-(int32_t)(crc & 1));
    }
  }
  return crc;
}

uint32_t crc32_final(uint32_t crc) {
  return crc ^ 0xFFFFFFFFUL;
}

uint32_t chunk_duration_ms(uint32_t frame_count) {
  return (uint32_t)(((uint64_t)frame_count * SAMPLES_PER_FRAME * 1000ULL) /
                    SAMPLE_RATE);
}

uint32_t chunk_end_ts_ms(uint32_t start_ts_ms, uint32_t frame_count) {
  return start_ts_ms + chunk_duration_ms(frame_count);
}

void include_summary_time_range(AudioStoreSummary* summary,
                                uint64_t first_ts_ms,
                                uint64_t last_ts_ms) {
  if (!summary) return;

  if (!summary->has_time_range || first_ts_ms < summary->first_ts_ms) {
    summary->first_ts_ms = first_ts_ms;
  }
  if (!summary->has_time_range || last_ts_ms > summary->last_ts_ms) {
    summary->last_ts_ms = last_ts_ms;
  }
  summary->has_time_range = true;
}

void emit_chunk_event(const char* event_type,
                      uint32_t event_chunk_id,
                      uint32_t start_frame,
                      uint32_t end_frame,
                      uint32_t start_ts_ms,
                      uint32_t end_ts_ms,
                      uint64_t byte_size,
                      uint64_t cumulative_bytes,
                      uint32_t duration_ms,
                      uint32_t crc32) {
  if (!chunk_event_callback || !event_type) return;

  AudioStoreChunkEvent event = {};
  event.event_type = event_type;
  event.chunk_id = event_chunk_id;
  snprintf(event.file, sizeof(event.file), "chunk_%04lu.raw", (unsigned long)event_chunk_id);
  event.start_frame = start_frame;
  event.end_frame = end_frame;
  event.start_ts_ms = start_ts_ms;
  event.end_ts_ms = end_ts_ms;
  event.sample_rate = SAMPLE_RATE;
  event.bits = BITS_PER_SAMPLE;
  event.channels = CHANNELS;
  event.byte_size = byte_size;
  event.cumulative_bytes = cumulative_bytes;
  event.duration_ms = duration_ms;
  event.crc32 = crc32;
  chunk_event_callback(event);
}

bool session_dir_exists(const char* session_id) {
  char path[128];
  if (!build_session_path(session_id, path, sizeof(path))) {
    return false;
  }

  File session_dir = SD.open(path, FILE_READ);
  if (!session_dir) {
    return false;
  }
  bool is_dir = session_dir.isDirectory();
  session_dir.close();
  return is_dir;
}

void flush_active_audio_files() {
  if (chunk_file) {
    chunk_file.flush();
  }
  if (manifest_file) {
    manifest_file.flush();
  }
}

void scan_manifest(File& manifest, AudioStoreSummary* summary) {
  char line[512];

  while (manifest.available()) {
    size_t n = manifest.readBytesUntil('\n', line, sizeof(line) - 1);
    if (n == 0) continue;

    line[n] = '\0';
    size_t start = 0;
    while (line[start] == ' ' || line[start] == '\t' || line[start] == '\r') {
      start++;
    }
    if (line[start] == '\0') continue;

    summary->chunk_count++;

    uint64_t start_ts_ms = 0;
    uint64_t end_ts_ms = 0;
    bool has_start = parse_u64_json_field(line + start, "\"start_ts_ms\"", &start_ts_ms);
    bool has_end = parse_u64_json_field(line + start, "\"end_ts_ms\"", &end_ts_ms);
    if (has_start || has_end) {
      uint64_t first = has_start ? start_ts_ms : end_ts_ms;
      uint64_t last = has_end ? end_ts_ms : first;
      include_summary_time_range(summary, first, last);
    }

    uint64_t byte_size = 0;
    if (parse_u64_json_field(line + start, "\"byte_size\"", &byte_size)) {
      summary->bytes_total += byte_size;
    }

    if (n == sizeof(line) - 1) {
      while (manifest.available()) {
        int c = manifest.read();
        if (c == '\n' || c < 0) break;
      }
    }
  }
}

void open_new_chunk() {
  if (chunk_file) {
    chunk_file.close();
  }

  char path[200];
  snprintf(path, sizeof(path), "%s/chunk_%04lu.raw", audio_dir, (unsigned long)chunk_id);
  chunk_file = SD.open(path, FILE_WRITE);
  if (!chunk_file) {
    Serial.printf("{\"event_type\":\"audio_store_error\",\"msg\":\"open chunk %lu\"}\n",
                  (unsigned long)chunk_id);
  }
  frames_in_chunk = 0;
  chunk_bytes_written = 0;
  chunk_crc32 = 0xFFFFFFFF;
  chunk_open_event_emitted = false;
}

void close_current_chunk() {
  if (!chunk_file) return;

  uint32_t end_frame = chunk_start_frame + frames_in_chunk - 1;
  uint32_t duration_ms = chunk_duration_ms(frames_in_chunk);
  uint32_t end_ts_ms = chunk_start_ts_ms + duration_ms;
  uint32_t final_crc32 = crc32_final(chunk_crc32);

  chunk_file.flush();
  chunk_file.close();

  // Append manifest line
  if (manifest_file) {
    char line[416];
    snprintf(line, sizeof(line),
      "{\"chunk_id\":%lu,\"file\":\"chunk_%04lu.raw\""
      ",\"start_frame\":%lu,\"end_frame\":%lu"
      ",\"start_ts_ms\":%lu,\"end_ts_ms\":%lu"
      ",\"sample_rate\":%d,\"bits\":%d,\"channels\":%d"
      ",\"byte_size\":%" PRIu64 ",\"cumulative_bytes\":%" PRIu64
      ",\"duration_ms\":%lu,\"crc32\":\"%08lx\"}",
      (unsigned long)chunk_id, (unsigned long)chunk_id,
      (unsigned long)chunk_start_frame, (unsigned long)end_frame,
      (unsigned long)chunk_start_ts_ms, (unsigned long)end_ts_ms,
      SAMPLE_RATE, BITS_PER_SAMPLE, CHANNELS,
      chunk_bytes_written, cumulative_audio_bytes,
      (unsigned long)duration_ms, (unsigned long)final_crc32);
    manifest_file.println(line);
    manifest_file.flush();
  }

  emit_chunk_event("audio_chunk_closed", chunk_id, chunk_start_frame, end_frame,
                   chunk_start_ts_ms, end_ts_ms, chunk_bytes_written,
                   cumulative_audio_bytes, duration_ms, final_crc32);

  chunk_id++;
  frames_in_chunk = 0;
  chunk_bytes_written = 0;
  chunk_crc32 = 0xFFFFFFFF;
  chunk_open_event_emitted = false;
  chunk_file = File();
}

}  // namespace

bool audio_store_begin(const char* session_id) {
  if (!session_store_is_valid_session_id(session_id)) {
    Serial.println("{\"event_type\":\"audio_store_error\",\"msg\":\"invalid session\"}");
    return false;
  }
  if (!build_audio_dir_path(session_id, audio_dir, sizeof(audio_dir))) {
    Serial.println("{\"event_type\":\"audio_store_error\",\"msg\":\"audio path\"}");
    return false;
  }
  SD.mkdir(audio_dir);

  if (!build_manifest_path(session_id, manifest_path, sizeof(manifest_path))) {
    Serial.println("{\"event_type\":\"audio_store_error\",\"msg\":\"manifest path\"}");
    return false;
  }
  manifest_file = SD.open(manifest_path, FILE_WRITE);
  if (!manifest_file) {
    Serial.println("{\"event_type\":\"audio_store_error\",\"msg\":\"open manifest\"}");
    return false;
  }

  chunk_id = 0;
  chunk_start_frame = 0;
  chunk_start_ts_ms = 0;
  frames_in_chunk = 0;
  chunk_bytes_written = 0;
  cumulative_audio_bytes = 0;
  active = true;
  Serial.println("{\"event_type\":\"audio_store_started\"}");
  return true;
}

void audio_store_set_chunk_event_callback(AudioStoreChunkEventCallback callback) {
  chunk_event_callback = callback;
}

bool audio_store_write_frame(const int32_t* samples, int count,
                             uint32_t frame_index, uint32_t ts_ms) {
  if (!active) return false;
  if (!chunk_file) {
    open_new_chunk();
  }
  if (!chunk_file) return false;

  // Record start of chunk
  if (frames_in_chunk == 0) {
    chunk_start_frame = frame_index;
    chunk_start_ts_ms = ts_ms;
    if (!chunk_open_event_emitted) {
      emit_chunk_event("audio_chunk_opened", chunk_id, frame_index, frame_index,
                       ts_ms, ts_ms, 0, cumulative_audio_bytes, 0, 0);
      chunk_open_event_emitted = true;
    }
  }

  // Write raw int32 samples
  size_t bytes = count * sizeof(int32_t);
  size_t written = chunk_file.write((const uint8_t*)samples, bytes);
  if (written != bytes) {
    Serial.println("{\"event_type\":\"audio_store_write_failed\"}");
    return false;
  }
  chunk_bytes_written += written;
  cumulative_audio_bytes += written;
  chunk_crc32 = crc32_update(chunk_crc32, (const uint8_t*)samples, written);

  frames_in_chunk++;

  // Rotate chunk if needed
  if (frames_in_chunk >= FRAMES_PER_CHUNK) {
    close_current_chunk();
  }

  return true;
}

void audio_store_close_chunk() {
  if (frames_in_chunk > 0) {
    close_current_chunk();
  }
}

void audio_store_stop() {
  if (!active) return;
  audio_store_close_chunk();
  if (chunk_file) {
    chunk_file.close();
    chunk_file = File();
  }
  if (manifest_file) {
    manifest_file.close();
  }
  active = false;
  Serial.println("{\"event_type\":\"audio_store_stopped\"}");
}

bool audio_store_is_active() {
  return active;
}

bool audio_store_is_valid_chunk_file(const char* chunk_file) {
  if (!chunk_file || chunk_file[0] == '\0') return false;

  size_t len = strlen(chunk_file);
  if (len >= 64) return false;
  if (strcmp(chunk_file, ".") == 0 || strcmp(chunk_file, "..") == 0) return false;
  if (len <= strlen("chunk_.raw")) return false;
  if (strncmp(chunk_file, "chunk_", 6) != 0) return false;
  if (strcmp(chunk_file + len - 4, ".raw") != 0) return false;

  for (size_t i = 6; i < len - 4; i++) {
    if (chunk_file[i] < '0' || chunk_file[i] > '9') {
      return false;
    }
  }

  return true;
}

bool audio_store_summarize_session(const char* session_id, AudioStoreSummary* summary) {
  if (!summary) return false;
  memset(summary, 0, sizeof(AudioStoreSummary));

  if (!session_store_is_ready() || !session_store_is_valid_session_id(session_id)) {
    return false;
  }

  flush_active_audio_files();

  char manifest[180];
  if (build_manifest_path(session_id, manifest, sizeof(manifest))) {
    File manifest_file_read = SD.open(manifest, FILE_READ);
    if (manifest_file_read) {
      scan_manifest(manifest_file_read, summary);
      manifest_file_read.close();
    }
  }

  char dir_path[160];
  if (!build_audio_dir_path(session_id, dir_path, sizeof(dir_path))) {
    return true;
  }

  File dir = SD.open(dir_path, FILE_READ);
  if (!dir || !dir.isDirectory()) {
    if (dir) dir.close();
    if (active && strcmp(dir_path, audio_dir) == 0 && frames_in_chunk > 0) {
      include_summary_time_range(summary,
                                 chunk_start_ts_ms,
                                 chunk_end_ts_ms(chunk_start_ts_ms, frames_in_chunk));
      if (chunk_id + 1 > summary->chunk_count) {
        summary->chunk_count = chunk_id + 1;
      }
      if (cumulative_audio_bytes > summary->bytes_total) {
        summary->bytes_total = cumulative_audio_bytes;
      }
    }
    return true;
  }

  uint32_t chunk_files = 0;
  uint64_t chunk_file_bytes = 0;
  File entry = dir.openNextFile();
  while (entry) {
    if (!entry.isDirectory()) {
      const char* name = base_name(entry.name());
      if (audio_store_is_valid_chunk_file(name)) {
        chunk_files++;
        chunk_file_bytes += entry.size();
      }
    }
    entry.close();
    entry = dir.openNextFile();
  }

  dir.close();

  if (chunk_files > summary->chunk_count) {
    summary->chunk_count = chunk_files;
  }
  if (chunk_files > 0) {
    summary->bytes_total = chunk_file_bytes;
  }

  if (active && strcmp(dir_path, audio_dir) == 0 && frames_in_chunk > 0) {
    include_summary_time_range(summary,
                               chunk_start_ts_ms,
                               chunk_end_ts_ms(chunk_start_ts_ms, frames_in_chunk));
    if (chunk_id + 1 > summary->chunk_count) {
      summary->chunk_count = chunk_id + 1;
    }
    if (cumulative_audio_bytes > summary->bytes_total) {
      summary->bytes_total = cumulative_audio_bytes;
    }
  }

  return true;
}

bool audio_store_readback_selftest(const char* session_id, AudioStoreReadbackStatus* status) {
  if (!status) return false;
  memset(status, 0, sizeof(AudioStoreReadbackStatus));

  AudioStoreSummary summary = {};
  status->summary_available = audio_store_summarize_session(session_id, &summary);
  if (!status->summary_available) {
    return false;
  }
  status->chunk_count = summary.chunk_count;
  status->bytes_total = summary.bytes_total;

  File manifest;
  AudioStoreError manifest_error = audio_store_open_manifest(session_id, manifest);
  status->manifest_readable = manifest_error == AUDIO_STORE_OK;
  if (manifest) {
    manifest.close();
  }

  if (summary.chunk_count == 0) {
    return true;
  }

  uint32_t last_chunk_id = summary.chunk_count - 1;
  snprintf(status->last_chunk_file, sizeof(status->last_chunk_file),
           "chunk_%04lu.raw", (unsigned long)last_chunk_id);

  File chunk;
  AudioStoreError chunk_error = audio_store_open_chunk(session_id, status->last_chunk_file, chunk);
  status->last_chunk_readable = chunk_error == AUDIO_STORE_OK;
  if (chunk) {
    status->last_chunk_bytes = chunk.size();
    chunk.close();
  }

  return true;
}

AudioStoreError audio_store_open_manifest(const char* session_id, File& out_file) {
  if (!session_store_is_valid_session_id(session_id)) return AUDIO_STORE_INVALID_SESSION_ID;
  if (!session_store_is_ready()) return AUDIO_STORE_SD_UNAVAILABLE;

  flush_active_audio_files();

  if (!session_dir_exists(session_id)) {
    return AUDIO_STORE_SESSION_NOT_FOUND;
  }

  char path[180];
  if (!build_manifest_path(session_id, path, sizeof(path))) {
    return AUDIO_STORE_INVALID_SESSION_ID;
  }
  if (!SD.exists(path)) {
    return AUDIO_STORE_MANIFEST_NOT_FOUND;
  }

  out_file = SD.open(path, FILE_READ);
  if (!out_file) {
    return AUDIO_STORE_OPEN_FAILED;
  }
  return AUDIO_STORE_OK;
}

AudioStoreError audio_store_open_chunk(const char* session_id,
                                       const char* chunk_file_name,
                                       File& out_file) {
  if (!session_store_is_valid_session_id(session_id)) return AUDIO_STORE_INVALID_SESSION_ID;
  if (!audio_store_is_valid_chunk_file(chunk_file_name)) return AUDIO_STORE_INVALID_CHUNK_FILE;
  if (!session_store_is_ready()) return AUDIO_STORE_SD_UNAVAILABLE;

  flush_active_audio_files();

  if (!session_dir_exists(session_id)) {
    return AUDIO_STORE_SESSION_NOT_FOUND;
  }

  char path[220];
  if (!build_chunk_path(session_id, chunk_file_name, path, sizeof(path))) {
    return AUDIO_STORE_INVALID_CHUNK_FILE;
  }
  if (!SD.exists(path)) {
    return AUDIO_STORE_CHUNK_NOT_FOUND;
  }

  out_file = SD.open(path, FILE_READ);
  if (!out_file) {
    return AUDIO_STORE_OPEN_FAILED;
  }
  return AUDIO_STORE_OK;
}
