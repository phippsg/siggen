#!/bin/sh
# Build and flash ESP32-C3. Uses stable toolchain directly (bypasses rustup proxy).
# Run: ./build-esp.sh          — build + flash + monitor
#      ./build-esp.sh --build  — build only (no flash)
CARGO="$HOME/.rustup/toolchains/stable-x86_64-unknown-linux-gnu/bin/cargo"
case "$1" in
  --build) shift; exec "$CARGO" build --release "$@" ;;
  *)       exec "$CARGO" run --release -- "$@" ;;
esac
