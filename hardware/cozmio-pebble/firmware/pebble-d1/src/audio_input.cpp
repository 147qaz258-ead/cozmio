#include "audio_input.h"
#include <math.h>

namespace {

bool i2s_running = false;
uint32_t frame_counter = 0;
int32_t rx_buffer[256];
int32_t tx_buffer[128];
int amp_sd_pin = -1;
int tone_phase = 0;
constexpr int SAMPLE_RATE = 16000;

}  // namespace

bool audio_begin(int pin_bclk, int pin_lrclk, int pin_mic_data, int pin_spk_data, int pin_amp_sd) {
  amp_sd_pin = pin_amp_sd;
  if (amp_sd_pin >= 0) {
    pinMode(amp_sd_pin, OUTPUT);
    digitalWrite(amp_sd_pin, HIGH);
  }

  i2s_config_t i2s_config = {};
  i2s_config.mode = (i2s_mode_t)(I2S_MODE_MASTER | I2S_MODE_RX | I2S_MODE_TX);
  i2s_config.sample_rate = SAMPLE_RATE;
  i2s_config.bits_per_sample = I2S_BITS_PER_SAMPLE_32BIT;
  i2s_config.channel_format = I2S_CHANNEL_FMT_ONLY_LEFT;
  i2s_config.communication_format = I2S_COMM_FORMAT_STAND_I2S;
  i2s_config.intr_alloc_flags = ESP_INTR_FLAG_LEVEL1;
  i2s_config.dma_buf_count = 4;
  i2s_config.dma_buf_len = 256;
  i2s_config.use_apll = false;
  i2s_config.tx_desc_auto_clear = true;
  i2s_config.fixed_mclk = 0;

  i2s_pin_config_t pin_config = {};
  pin_config.bck_io_num = pin_bclk;
  pin_config.ws_io_num = pin_lrclk;
  pin_config.data_out_num = pin_spk_data;
  pin_config.data_in_num = pin_mic_data;

  esp_err_t err = i2s_driver_install(I2S_NUM_0, &i2s_config, 0, NULL);
  if (err != ESP_OK) {
    Serial.printf("{\"event_type\":\"audio_begin_failed\",\"error\":\"i2s_driver_install: %d\"}\n", err);
    return false;
  }

  err = i2s_set_pin(I2S_NUM_0, &pin_config);
  if (err != ESP_OK) {
    Serial.printf("{\"event_type\":\"audio_begin_failed\",\"error\":\"i2s_set_pin: %d\"}\n", err);
    i2s_driver_uninstall(I2S_NUM_0);
    return false;
  }

  i2s_zero_dma_buffer(I2S_NUM_0);
  i2s_running = true;
  frame_counter = 0;
  audio_play_tone(880, 80);
  return true;
}

bool audio_poll(AudioStats* stats) {
  if (!i2s_running || !stats) return false;

  size_t bytes_read = 0;
  esp_err_t err = i2s_read(I2S_NUM_0, rx_buffer, sizeof(rx_buffer), &bytes_read, pdMS_TO_TICKS(40));
  if (err != ESP_OK || bytes_read == 0) {
    return false;
  }

  int samples = bytes_read / sizeof(int32_t);
  int64_t sum_sq = 0;
  int32_t peak = 0;

  for (int i = 0; i < samples; i++) {
    int32_t val = rx_buffer[i] >> 14;
    sum_sq += (int64_t)val * val;
    int32_t abs_val = val < 0 ? -val : val;
    if (abs_val > peak) peak = abs_val;
  }

  stats->frame_index = frame_counter++;
  stats->peak = peak;
  stats->rms = sqrtf((float)sum_sq / samples);

  return true;
}

int audio_read_raw(int32_t* out_buffer, int max_samples, AudioStats* stats) {
  if (!i2s_running || !out_buffer || !stats) return 0;

  size_t read_bytes = max_samples * sizeof(int32_t);
  if (read_bytes > sizeof(rx_buffer)) {
    read_bytes = sizeof(rx_buffer);
  }

  size_t bytes_read = 0;
  esp_err_t err = i2s_read(I2S_NUM_0, rx_buffer, read_bytes, &bytes_read, pdMS_TO_TICKS(40));
  if (err != ESP_OK || bytes_read == 0) {
    return 0;
  }

  int samples = bytes_read / sizeof(int32_t);
  int64_t sum_sq = 0;
  int32_t peak = 0;

  for (int i = 0; i < samples; i++) {
    int32_t val = rx_buffer[i] >> 14;
    sum_sq += (int64_t)val * val;
    int32_t abs_val = val < 0 ? -val : val;
    if (abs_val > peak) peak = abs_val;
    out_buffer[i] = rx_buffer[i];  // raw unshifted sample
  }

  stats->frame_index = frame_counter++;
  stats->peak = peak;
  stats->rms = sqrtf((float)sum_sq / samples);

  return samples;
}

bool audio_play_tone(uint16_t freq_hz, uint16_t duration_ms) {
  if (!i2s_running) return false;

  if (amp_sd_pin >= 0) {
    digitalWrite(amp_sd_pin, HIGH);
  }

  uint32_t total_samples = ((uint32_t)SAMPLE_RATE * duration_ms) / 1000;
  uint32_t written_samples = 0;

  while (written_samples < total_samples) {
    size_t count = min<uint32_t>(128, total_samples - written_samples);
    for (size_t i = 0; i < count; i++) {
      tone_phase += freq_hz;
      if (tone_phase >= SAMPLE_RATE) {
        tone_phase -= SAMPLE_RATE;
      }
      int32_t amp = tone_phase < (SAMPLE_RATE / 2) ? 9000000 : -9000000;
      tx_buffer[i] = amp;
    }

    size_t bytes_written = 0;
    esp_err_t err = i2s_write(
      I2S_NUM_0,
      tx_buffer,
      count * sizeof(int32_t),
      &bytes_written,
      pdMS_TO_TICKS(80));
    if (err != ESP_OK || bytes_written == 0) {
      return false;
    }
    written_samples += count;
  }

  return true;
}

void audio_stop() {
  if (i2s_running) {
    i2s_stop(I2S_NUM_0);
    i2s_driver_uninstall(I2S_NUM_0);
    i2s_running = false;
  }
  if (amp_sd_pin >= 0) {
    digitalWrite(amp_sd_pin, LOW);
  }
}

bool audio_is_running() {
  return i2s_running;
}
