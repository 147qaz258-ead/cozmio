#include "audio_input.h"

namespace {

bool i2s_running = false;
uint32_t frame_counter = 0;
int16_t buffer[256];

}  // namespace

bool audio_begin(int pin_bclk, int pin_lrclk, int pin_data) {
  i2s_config_t i2s_config = {};
  i2s_config.mode = (i2s_mode_t)(I2S_MODE_MASTER | I2S_MODE_RX);
  i2s_config.sample_rate = 16000;
  i2s_config.bits_per_sample = I2S_BITS_PER_SAMPLE_16BIT;
  i2s_config.channel_format = I2S_CHANNEL_FMT_ONLY_LEFT;
  i2s_config.communication_format = I2S_COMM_FORMAT_STAND_I2S;
  i2s_config.intr_alloc_flags = ESP_INTR_FLAG_LEVEL1;
  i2s_config.dma_buf_count = 4;
  i2s_config.dma_buf_len = 256;
  i2s_config.use_apll = false;
  i2s_config.tx_desc_auto_clear = false;
  i2s_config.fixed_mclk = 0;

  i2s_pin_config_t pin_config = {};
  pin_config.bck_io_num = pin_bclk;
  pin_config.ws_io_num = pin_lrclk;
  pin_config.data_out_num = I2S_PIN_NO_CHANGE;
  pin_config.data_in_num = pin_data;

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
  return true;
}

bool audio_poll(AudioStats* stats) {
  if (!i2s_running || !stats) return false;

  size_t bytes_read = 0;
  esp_err_t err = i2s_read(I2S_NUM_0, buffer, sizeof(buffer), &bytes_read, pdMS_TO_TICKS(100));
  if (err != ESP_OK || bytes_read == 0) {
    return false;
  }

  int samples = bytes_read / sizeof(int16_t);
  int64_t sum_sq = 0;
  int32_t peak = 0;

  for (int i = 0; i < samples; i++) {
    int32_t val = buffer[i];
    sum_sq += (int64_t)val * val;
    int32_t abs_val = val < 0 ? -val : val;
    if (abs_val > peak) peak = abs_val;
  }

  stats->frame_index = frame_counter++;
  stats->peak = peak;
  stats->rms = sqrtf((float)sum_sq / samples);

  return true;
}

void audio_stop() {
  if (i2s_running) {
    i2s_stop(I2S_NUM_0);
    i2s_driver_uninstall(I2S_NUM_0);
    i2s_running = false;
  }
}

bool audio_is_running() {
  return i2s_running;
}
