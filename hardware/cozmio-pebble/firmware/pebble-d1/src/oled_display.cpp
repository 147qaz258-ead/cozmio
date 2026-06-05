#include "oled_display.h"
#include <Wire.h>
#include <Adafruit_GFX.h>
#include <Adafruit_SSD1306.h>

namespace {

#define SCREEN_WIDTH 128
#define SCREEN_HEIGHT 64
#define OLED_RESET -1
#define OLED_ADDR 0x3C

Adafruit_SSD1306 display(SCREEN_WIDTH, SCREEN_HEIGHT, &Wire, OLED_RESET);

bool display_ok = false;
bool privacy_on = true;
uint8_t audio_bar = 0;
uint16_t audio_peak = 0;
uint8_t bat_percent = 255;  // unknown
bool bat_charging = false;

char stage_text[32] = "booting...";
char button_text[32] = "";
uint32_t button_show_until_ms = 0;

uint32_t last_refresh_ms = 0;
constexpr uint32_t REFRESH_INTERVAL_MS = 100;  // 10 fps

// Audio bar smoothing
uint8_t audio_bar_smooth = 0;

void draw_header() {
  // Top line: "Pebble D1" left, privacy icon right
  display.setTextSize(1);
  display.setTextColor(SSD1306_WHITE);
  display.setCursor(0, 0);
  display.print(F("Pebble D1"));

  // Privacy indicator at top-right
  display.setCursor(104, 0);
  if (privacy_on) {
    display.print(F("[MIC]"));
  } else {
    display.print(F("[OFF]"));
  }
}

void draw_stage() {
  // Big text for current stage
  display.setTextSize(1);
  display.setCursor(0, 12);
  display.print(F("Stage:"));
  display.setTextSize(2);
  display.setCursor(0, 22);

  // Truncate if too long for 2x font (max ~10 chars)
  char buf[12];
  strncpy(buf, stage_text, 11);
  buf[11] = '\0';
  display.print(buf);
}

void draw_audio_bar() {
  // Audio level bar at bottom area
  display.setTextSize(1);
  display.setCursor(0, 42);
  display.print(F("Audio"));

  // Bar graph: 100 pixels wide, 8 pixels tall
  int bar_x = 36;
  int bar_w = 80;
  int bar_h = 8;
  int bar_y = 42;

  // Outline
  display.drawRect(bar_x, bar_y, bar_w, bar_h, SSD1306_WHITE);

  // Fill based on smoothed level
  int fill = (int)audio_bar_smooth * (bar_w - 2) / 255;
  if (fill > 0) {
    display.fillRect(bar_x + 1, bar_y + 1, fill, bar_h - 2, SSD1306_WHITE);
  }

  // Peak indicator number
  display.setCursor(120, 42);
  if (audio_peak > 999) display.print(F("!"));
  else display.print(audio_peak);
}

void draw_button_event() {
  uint32_t now = millis();
  if (button_text[0] != '\0' && now < button_show_until_ms) {
    display.setTextSize(2);
    display.setTextColor(SSD1306_WHITE);
    display.setCursor(0, 42);
    display.print(button_text);
  }
}

void draw_battery() {
  display.setTextSize(1);
  display.setCursor(0, 56);

  if (bat_percent == 255) {
    display.print(F("BAT: --"));
  } else {
    display.print(F("BAT:"));
    display.print(bat_percent);
    display.print(F("%"));
  }

  if (bat_charging) {
    display.print(F(" +"));
  }

  // Right side: audio peak as small number
  display.setCursor(80, 56);
  display.print(F("pk:"));
  display.print(audio_peak);
}

void full_redraw() {
  display.clearDisplay();
  display.setTextColor(SSD1306_WHITE);

  draw_header();

  // Divider line
  display.drawLine(0, 10, 127, 10, SSD1306_WHITE);

  draw_stage();

  // Divider line
  display.drawLine(0, 40, 127, 40, SSD1306_WHITE);

  // Show button event OR audio bar (button takes priority)
  uint32_t now = millis();
  if (button_text[0] != '\0' && now < button_show_until_ms) {
    draw_button_event();
  } else {
    draw_audio_bar();
  }

  draw_battery();
  display.display();
}

}  // namespace

bool oled_begin(int sda_pin, int scl_pin) {
  Wire.begin(sda_pin, scl_pin);
  display_ok = display.begin(SSD1306_SWITCHCAPVCC, OLED_ADDR);
  if (!display_ok) {
    Serial.println("{\"event_type\":\"boot_probe\",\"phase\":\"oled_failed\"}");
    return false;
  }
  display.clearDisplay();
  display.setTextSize(2);
  display.setTextColor(SSD1306_WHITE);
  display.setCursor(8, 8);
  display.print(F("Pebble D1"));
  display.setTextSize(1);
  display.setCursor(8, 32);
  display.print(F("Booting..."));
  display.display();
  return true;
}

void oled_show_stage(const char* stage) {
  strncpy(stage_text, stage, sizeof(stage_text) - 1);
  stage_text[sizeof(stage_text) - 1] = '\0';
}

void oled_set_privacy(bool enabled) {
  privacy_on = enabled;
}

void oled_show_button_event(const char* event_name) {
  strncpy(button_text, event_name, sizeof(button_text) - 1);
  button_text[sizeof(button_text) - 1] = '\0';
  button_show_until_ms = millis() + 2500;  // show for 2.5 seconds
}

void oled_set_audio_level(uint8_t level, uint16_t peak) {
  audio_bar = level;
  audio_peak = peak;
  // Exponential smoothing
  audio_bar_smooth = (audio_bar_smooth * 3 + level) / 4;
}

void oled_set_battery(uint8_t percent, bool charging) {
  bat_percent = percent;
  bat_charging = charging;
}

void oled_update() {
  if (!display_ok) return;
  uint32_t now = millis();
  if (now - last_refresh_ms < REFRESH_INTERVAL_MS) return;
  last_refresh_ms = now;
  full_redraw();
}
