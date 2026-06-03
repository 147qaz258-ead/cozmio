#pragma once

#include <Arduino.h>
#include <driver/i2s.h>

struct AudioStats {
  uint32_t frame_index;
  int32_t peak;
  float rms;
};

bool audio_begin(int pin_bclk, int pin_lrclk, int pin_data);
bool audio_poll(AudioStats* stats);
void audio_stop();
bool audio_is_running();
