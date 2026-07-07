#include "pebble_wifi.h"
#include <ESPmDNS.h>
#include <Preferences.h>
#include <WiFi.h>
#include <string.h>

namespace {

constexpr const char* PREF_NAMESPACE = "cozmio_wifi";
constexpr const char* PREF_SSID = "ssid";
constexpr const char* PREF_PASS = "pass";
constexpr uint32_t STA_CONNECT_TIMEOUT_MS = 9000;
constexpr uint32_t STA_RETRY_INTERVAL_MS = 15000;

Preferences prefs;

char configured_ssid[33] = {0};
char configured_password[65] = {0};
char fallback_ap_ssid[33] = {0};
char mdns_host[32] = {0};
char status_text[48] = "not_started";
bool sta_configured = false;
bool ap_active = false;
bool mdns_active = false;
uint32_t last_reconnect_ms = 0;

void copy_cstr(char* out, size_t out_size, const char* value) {
  if (!out || out_size == 0) return;
  snprintf(out, out_size, "%s", value ? value : "");
}

bool has_text(const char* value) {
  return value && value[0] != '\0';
}

void load_saved_credentials() {
  memset(configured_ssid, 0, sizeof(configured_ssid));
  memset(configured_password, 0, sizeof(configured_password));
  sta_configured = false;

  if (!prefs.begin(PREF_NAMESPACE, true)) {
    copy_cstr(status_text, sizeof(status_text), "prefs_open_failed");
    return;
  }

  String ssid = prefs.getString(PREF_SSID, "");
  String password = prefs.getString(PREF_PASS, "");
  prefs.end();

  if (!ssid.isEmpty() && ssid.length() < sizeof(configured_ssid)) {
    ssid.toCharArray(configured_ssid, sizeof(configured_ssid));
    password.toCharArray(configured_password, sizeof(configured_password));
    sta_configured = true;
  }
}

bool save_credentials(const char* ssid, const char* password) {
  if (!prefs.begin(PREF_NAMESPACE, false)) {
    copy_cstr(status_text, sizeof(status_text), "prefs_open_failed");
    return false;
  }
  bool ok = prefs.putString(PREF_SSID, ssid ? ssid : "") > 0;
  prefs.putString(PREF_PASS, password ? password : "");
  prefs.end();
  return ok;
}

void clear_saved_credentials() {
  if (!prefs.begin(PREF_NAMESPACE, false)) {
    copy_cstr(status_text, sizeof(status_text), "prefs_open_failed");
    return;
  }
  prefs.remove(PREF_SSID);
  prefs.remove(PREF_PASS);
  prefs.end();
}

bool start_mdns() {
  if (!has_text(mdns_host) || WiFi.status() != WL_CONNECTED) {
    return false;
  }
  if (mdns_active) {
    MDNS.end();
    mdns_active = false;
  }

  if (!MDNS.begin(mdns_host)) {
    copy_cstr(status_text, sizeof(status_text), "mdns_failed");
    return false;
  }

  MDNS.addService("http", "tcp", 80);
  MDNS.addServiceTxt("http", "tcp", "device", "cozmio-pebble-d1");
  mdns_active = true;
  return true;
}

bool start_ap() {
  if (!has_text(fallback_ap_ssid)) {
    copy_cstr(status_text, sizeof(status_text), "ap_ssid_missing");
    return false;
  }

  bool ok = WiFi.softAP(fallback_ap_ssid);
  ap_active = ok;
  copy_cstr(status_text, sizeof(status_text), ok ? "ap_ready" : "ap_failed");
  return ok;
}

bool connect_sta(uint32_t timeout_ms) {
  if (!sta_configured || !has_text(configured_ssid)) {
    copy_cstr(status_text, sizeof(status_text), "sta_not_configured");
    return false;
  }

  WiFi.begin(configured_ssid, configured_password);
  uint32_t started = millis();
  while (WiFi.status() != WL_CONNECTED && millis() - started < timeout_ms) {
    delay(150);
  }

  bool connected = WiFi.status() == WL_CONNECTED;
  copy_cstr(status_text, sizeof(status_text), connected ? "sta_connected" : "sta_connect_failed");
  if (connected) {
    start_mdns();
  }
  return connected;
}

void fill_ip(char* out, size_t out_size, IPAddress ip) {
  String text = ip.toString();
  text.toCharArray(out, out_size);
}

}  // namespace

bool pebble_wifi_begin(const char* ap_ssid, const char* mdns_name) {
  copy_cstr(fallback_ap_ssid, sizeof(fallback_ap_ssid), ap_ssid);
  copy_cstr(mdns_host, sizeof(mdns_host), mdns_name);
  load_saved_credentials();

  WiFi.persistent(false);
  WiFi.setSleep(false);

  if (sta_configured) {
    WiFi.mode(WIFI_STA);
    if (connect_sta(STA_CONNECT_TIMEOUT_MS)) {
      copy_cstr(status_text, sizeof(status_text), "sta_connected");
      return true;
    }
  }

  WiFi.mode(WIFI_AP_STA);
  bool ok = start_ap();
  if (sta_configured) {
    connect_sta(3000);
  }
  return ok;
}

bool pebble_wifi_configure_sta(const char* ssid, const char* password, bool remember) {
  if (!has_text(ssid) || strlen(ssid) >= sizeof(configured_ssid)) {
    copy_cstr(status_text, sizeof(status_text), "invalid_ssid");
    return false;
  }
  if (password && strlen(password) >= sizeof(configured_password)) {
    copy_cstr(status_text, sizeof(status_text), "invalid_password");
    return false;
  }

  copy_cstr(configured_ssid, sizeof(configured_ssid), ssid);
  copy_cstr(configured_password, sizeof(configured_password), password);
  sta_configured = true;

  if (remember && !save_credentials(configured_ssid, configured_password)) {
    return false;
  }

  WiFi.mode(ap_active ? WIFI_AP_STA : WIFI_STA);
  bool connected = connect_sta(STA_CONNECT_TIMEOUT_MS);
  if (!connected && !ap_active) {
    WiFi.mode(WIFI_AP_STA);
    start_ap();
  }
  return connected;
}

bool pebble_wifi_clear_sta() {
  clear_saved_credentials();
  configured_ssid[0] = '\0';
  configured_password[0] = '\0';
  sta_configured = false;
  if (mdns_active) {
    MDNS.end();
    mdns_active = false;
  }
  WiFi.disconnect(false, true);
  WiFi.mode(WIFI_AP);
  return start_ap();
}

void pebble_wifi_poll() {
  if (!sta_configured) return;
  if (WiFi.status() == WL_CONNECTED) return;

  uint32_t now = millis();
  if (now - last_reconnect_ms < STA_RETRY_INTERVAL_MS) {
    return;
  }
  last_reconnect_ms = now;

  if (!ap_active) {
    WiFi.mode(WIFI_AP_STA);
    start_ap();
  }
  connect_sta(3000);
}

void pebble_wifi_snapshot(PebbleWifiSnapshot* snapshot) {
  if (!snapshot) return;
  memset(snapshot, 0, sizeof(PebbleWifiSnapshot));

  snapshot->sta_configured = sta_configured;
  snapshot->sta_connected = WiFi.status() == WL_CONNECTED;
  snapshot->ap_active = ap_active;
  snapshot->mdns_active = mdns_active;
  snapshot->rssi = snapshot->sta_connected ? WiFi.RSSI() : 0;
  copy_cstr(snapshot->status, sizeof(snapshot->status), status_text);
  copy_cstr(snapshot->sta_ssid, sizeof(snapshot->sta_ssid), configured_ssid);
  copy_cstr(snapshot->ap_ssid, sizeof(snapshot->ap_ssid), fallback_ap_ssid);
  copy_cstr(snapshot->mdns_name, sizeof(snapshot->mdns_name), mdns_host);

  if (snapshot->sta_connected) {
    fill_ip(snapshot->sta_ip, sizeof(snapshot->sta_ip), WiFi.localIP());
  }
  if (ap_active) {
    fill_ip(snapshot->ap_ip, sizeof(snapshot->ap_ip), WiFi.softAPIP());
  }

  if (snapshot->sta_connected && ap_active) {
    copy_cstr(snapshot->mode, sizeof(snapshot->mode), "ap_sta");
  } else if (snapshot->sta_connected) {
    copy_cstr(snapshot->mode, sizeof(snapshot->mode), "sta");
  } else if (ap_active) {
    copy_cstr(snapshot->mode, sizeof(snapshot->mode), "ap");
  } else {
    copy_cstr(snapshot->mode, sizeof(snapshot->mode), "offline");
  }
}
