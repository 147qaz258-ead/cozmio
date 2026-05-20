#!/usr/bin/env bash
# Wait for box-display HTTP to be ready, then launch Chromium in full kiosk mode.
# Deployed to /opt/cozmio/bin/cozmio-kiosk.sh on the Raspberry Pi.
# Invoked from ~/.config/lxsession/LXDE-pi/autostart so it inherits the LXDE X session.
set -u

LOG=/opt/cozmio/logs/kiosk.log
CHROMIUM_LOG=/opt/cozmio/logs/chromium.log
mkdir -p /opt/cozmio/logs

echo "[$(date -Is)] kiosk: waiting for http://127.0.0.1:8080 ..." >>"$LOG"
for i in $(seq 1 60); do
    if curl -s -o /dev/null -w "%{http_code}" http://127.0.0.1:8080/ | grep -q "^200$"; then
        echo "[$(date -Is)] kiosk: display server ready" >>"$LOG"
        break
    fi
    sleep 1
done

# Clear any stale Chromium singleton locks left by a previous crash/reboot.
rm -f /home/pi/.cozmio-chromium/Singleton* 2>/dev/null || true

# No screen sleep / blanking
xset s off
xset -dpms
xset s noblank
# Hide mouse cursor if unclutter is available
command -v unclutter >/dev/null 2>&1 && (unclutter -idle 0.5 -root &)

echo "[$(date -Is)] kiosk: launching chromium" >>"$LOG"
exec chromium-browser \
    --kiosk \
    --noerrdialogs \
    --disable-infobars \
    --disable-session-crashed-bubble \
    --disable-features=TranslateUI \
    --no-first-run \
    --no-default-browser-check \
    --fast \
    --fast-start \
    --disable-extensions \
    --disable-background-networking \
    --disable-sync \
    --check-for-update-interval=31536000 \
    --overscroll-history-navigation=0 \
    --autoplay-policy=no-user-gesture-required \
    --user-data-dir=/home/pi/.cozmio-chromium \
    --disable-gpu \
    --no-sandbox \
    http://127.0.0.1:8080 >>"$CHROMIUM_LOG" 2>&1
