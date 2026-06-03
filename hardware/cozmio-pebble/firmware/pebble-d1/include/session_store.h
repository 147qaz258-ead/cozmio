#pragma once

#include <Arduino.h>

bool session_store_begin();
bool session_store_start(const char* session_id);
bool session_store_append_json_line(const char* line);
bool session_store_close();
bool session_store_is_ready();
