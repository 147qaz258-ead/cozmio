#pragma once

#include <Arduino.h>
#include <FS.h>

enum AudioStoreError {
  AUDIO_STORE_OK = 0,
  AUDIO_STORE_SD_UNAVAILABLE,
  AUDIO_STORE_INVALID_SESSION_ID,
  AUDIO_STORE_SESSION_NOT_FOUND,
  AUDIO_STORE_MANIFEST_NOT_FOUND,
  AUDIO_STORE_INVALID_CHUNK_FILE,
  AUDIO_STORE_CHUNK_NOT_FOUND,
  AUDIO_STORE_OPEN_FAILED
};

struct AudioStoreSummary {
  uint32_t chunk_count;
  uint64_t bytes_total;
  uint64_t first_ts_ms;
  uint64_t last_ts_ms;
  bool has_time_range;
};

struct AudioStoreChunkEvent {
  const char* event_type;
  uint32_t chunk_id;
  char file[64];
  uint32_t start_frame;
  uint32_t end_frame;
  uint32_t start_ts_ms;
  uint32_t end_ts_ms;
  uint32_t sample_rate;
  uint32_t bits;
  uint32_t channels;
  uint64_t byte_size;
  uint64_t cumulative_bytes;
  uint32_t duration_ms;
  uint32_t crc32;
};

struct AudioStoreReadbackStatus {
  bool summary_available;
  bool manifest_readable;
  bool last_chunk_readable;
  uint32_t chunk_count;
  uint64_t bytes_total;
  char last_chunk_file[64];
  uint64_t last_chunk_bytes;
};

typedef void (*AudioStoreChunkEventCallback)(const AudioStoreChunkEvent& event);

/// Begin audio storage for a session.
/// Creates /sessions/{session_id}/audio/ directory on SD.
bool audio_store_begin(const char* session_id);

/// Register a synchronous callback for chunk lifecycle evidence events.
void audio_store_set_chunk_event_callback(AudioStoreChunkEventCallback callback);

/// Write one frame of raw PCM samples to the current chunk.
/// Automatically rotates to a new chunk every FRAMES_PER_CHUNK frames.
/// Returns false if SD write fails.
bool audio_store_write_frame(const int32_t* samples, int count,
                             uint32_t frame_index, uint32_t ts_ms);

/// Close the current chunk and flush the manifest line.
void audio_store_close_chunk();

/// Stop audio storage and close all files.
void audio_store_stop();

/// Query whether audio storage is active.
bool audio_store_is_active();

/// Validate a raw PCM chunk filename for HTTP read-back.
bool audio_store_is_valid_chunk_file(const char* chunk_file);

/// Summarize SD-backed audio files for a session without scanning /status.
bool audio_store_summarize_session(const char* session_id, AudioStoreSummary* summary);

/// Probe manifest and latest chunk read-back for selftest/diagnostics.
bool audio_store_readback_selftest(const char* session_id, AudioStoreReadbackStatus* status);

/// Open the JSONL audio manifest for HTTP read-back.
AudioStoreError audio_store_open_manifest(const char* session_id, File& manifest_file);

/// Open one raw PCM chunk for HTTP read-back.
AudioStoreError audio_store_open_chunk(const char* session_id,
                                       const char* chunk_file,
                                       File& out_file);
