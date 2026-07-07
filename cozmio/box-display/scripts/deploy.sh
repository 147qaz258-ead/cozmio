#!/usr/bin/env bash
# deploy.sh — Deploy cozmio-box-display + kiosk to Raspberry Pi
#
# Usage:
#   ./scripts/deploy.sh [user@host]
#
# Prerequisites:
#   - Cross-compiled binaries in target/aarch64-unknown-linux-gnu/release/
#   - SSH access to the Pi
#   - Pi user has sudo privileges

set -euo pipefail

PI_HOST="${1:-pi@cozmio-box}"
SCRIPT_DIR="$(cd "$(dirname "$0")" && pwd)"
PROJECT_DIR="$(cd "$SCRIPT_DIR/.." && pwd)"
WORKER_DIR="$(cd "$PROJECT_DIR/../cozmio-box-worker" && pwd)"

echo "==> Deploying Cozmio Box Display to $PI_HOST"

# Check binaries exist
BOX_DISPLAY_BIN="$PROJECT_DIR/target/aarch64-unknown-linux-gnu/release/box-display"
BOX_WORKER_BIN="$WORKER_DIR/target/aarch64-unknown-linux-gnu/release/box-worker"

if [[ ! -f "$BOX_DISPLAY_BIN" ]]; then
    echo "ERROR: box-display binary not found at $BOX_DISPLAY_BIN"
    echo "Run: cargo build --release --target aarch64-unknown-linux-gnu -p cozmio-box-display"
    exit 1
fi

# Create remote directories
echo "==> Creating remote directories..."
ssh "$PI_HOST" "sudo mkdir -p /opt/cozmio/{bin,static,logs,config} && sudo chown -R pi:pi /opt/cozmio"

# Copy binaries
echo "==> Uploading binaries..."
scp "$BOX_DISPLAY_BIN" "$PI_HOST:/opt/cozmio/bin/box-display"

if [[ -f "$BOX_WORKER_BIN" ]]; then
    scp "$BOX_WORKER_BIN" "$PI_HOST:/opt/cozmio/bin/box-worker"
    echo "    (box-worker binary also uploaded)"
fi

# Copy static files
echo "==> Uploading static files..."
scp -r "$PROJECT_DIR/static/"* "$PI_HOST:/opt/cozmio/static/"

# Copy systemd services
echo "==> Installing systemd services..."
scp "$PROJECT_DIR/deployment/cozmio-box-display.service" "$PI_HOST:/tmp/"
scp "$PROJECT_DIR/deployment/cozmio-kiosk.service" "$PI_HOST:/tmp/"

ssh "$PI_HOST" << 'REMOTE'
sudo mv /tmp/cozmio-box-display.service /etc/systemd/system/
sudo mv /tmp/cozmio-kiosk.service /etc/systemd/system/
sudo systemctl daemon-reload
REMOTE

# Copy worker service if deploying worker too
if [[ -f "$WORKER_DIR/deployment/cozmio-box-worker.service" ]]; then
    scp "$WORKER_DIR/deployment/cozmio-box-worker.service" "$PI_HOST:/tmp/"
    ssh "$PI_HOST" "sudo mv /tmp/cozmio-box-worker.service /etc/systemd/system/ && sudo systemctl daemon-reload"
fi

# Set permissions
echo "==> Setting permissions..."
ssh "$PI_HOST" "chmod +x /opt/cozmio/bin/box-display"

# Enable and start services
echo "==> Enabling services..."
ssh "$PI_HOST" << 'REMOTE'
sudo systemctl enable cozmio-box-worker.service
sudo systemctl enable cozmio-box-display.service
sudo systemctl enable cozmio-kiosk.service
REMOTE

echo ""
echo "==> Deploy complete!"
echo ""
echo "Services installed:"
echo "  - cozmio-box-worker.service   (inference worker)"
echo "  - cozmio-box-display.service  (HTTP/WS display server)"
echo "  - cozmio-kiosk.service        (Chromium kiosk)"
echo ""
echo "To start everything:"
echo "  ssh $PI_HOST 'sudo systemctl start cozmio-box-worker cozmio-box-display cozmio-kiosk'"
echo ""
echo "To check status:"
echo "  ssh $PI_HOST 'systemctl status cozmio-box-worker cozmio-box-display cozmio-kiosk'"
echo ""
echo "To view logs:"
echo "  ssh $PI_HOST 'journalctl -u cozmio-box-display -f'"
