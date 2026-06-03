#include "local_status_server.h"
#include <WiFi.h>
#include <WebServer.h>

namespace {

WebServer server(80);
bool ap_active = false;
StatusSnapshot current_snapshot = {};

void handle_status() {
  String json = "{";
  json += "\"device_id\":\"" + String(current_snapshot.device_id) + "\"";
  json += ",\"session_id\":\"" + String(current_snapshot.session_id) + "\"";
  json += ",\"privacy_audio\":\"" + String(current_snapshot.privacy_audio ? "enabled" : "disabled") + "\"";
  json += ",\"battery\":{";
  json += "\"adc_raw\":" + String(current_snapshot.battery_adc_raw);
  json += ",\"vbat\":" + String(current_snapshot.battery_vbat, 2);
  json += ",\"percent\":" + String(current_snapshot.battery_percent);
  json += "}";
  json += ",\"storage\":{\"status\":\"" + String(current_snapshot.storage_status) + "\"}";
  json += "}";
  server.send(200, "application/json", json);
}

void handle_sessions() {
  server.send(200, "application/json", "{\"sessions\":[],\"note\":\"session listing requires SD card\"}");
}

void handle_not_found() {
  server.send(404, "application/json", "{\"error\":\"not_found\"}");
}

}  // namespace

bool status_server_begin_ap(const char* ssid) {
  WiFi.mode(WIFI_AP);
  bool ok = WiFi.softAP(ssid);
  if (ok) {
    ap_active = true;
    server.on("/status", HTTP_GET, handle_status);
    server.on("/sessions", HTTP_GET, handle_sessions);
    server.onNotFound(handle_not_found);
    server.begin();
  }
  return ok;
}

void status_server_poll() {
  if (ap_active) {
    server.handleClient();
  }
}

bool status_server_is_running() {
  return ap_active;
}
