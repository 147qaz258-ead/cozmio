#pragma once

#include <Arduino.h>

// Call once in setup() after I2C is ready.
bool oled_begin(int sda_pin, int scl_pin);

// Boot stage updates (shown large, centered).
void oled_show_stage(const char* stage);

// Privacy state.
void oled_set_privacy(bool enabled);

// Button event flash (shows for ~2 seconds then reverts).
void oled_show_button_event(const char* event_name);

// Audio level bar (0-255 normalized).
void oled_set_audio_level(uint8_t level, uint16_t peak);

// Battery percent (0-100, or 255 = unknown).
void oled_set_battery(uint8_t percent, bool charging);

// Call every loop tick to refresh display and handle timeouts.
void oled_update();
