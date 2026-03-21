#!/bin/sh
# Build and flash ESP32-C3. Uses scripts/esp-cargo (real toolchain cargo; bypasses rustup shim).
# Run: ./build-esp.sh          — build + flash + monitor
#      ./build-esp.sh --build  — build only (no flash)
SCRIPT_DIR=$(CDPATH= cd -- "$(dirname "$0")" && pwd)
CARGO="$SCRIPT_DIR/scripts/esp-cargo"
case "$1" in
  --build) shift; exec "$CARGO" build --release "$@" ;;
  *)       exec "$CARGO" run --release -- "$@" ;;
esac
