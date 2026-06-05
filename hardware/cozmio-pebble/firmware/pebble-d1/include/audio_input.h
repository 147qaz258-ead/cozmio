#pragma once

#include <Arduino.h>
#include <driver/i2s.h>

struct AudioStats {
  uint32_t frame_index;
  int32_t peak;
  float rms;
};

bool audio_begin(int pin_bclk, int pin_lrclk, int pin_mic_data, int pin_spk_data, int pin_amp_sd);
bool audio_poll(AudioStats* stats);
bool audio_play_tone(uint16_t freq_hz, uint16_t duration_ms);
void audio_stop();
bool audio_is_running();
