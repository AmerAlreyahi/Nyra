#!/usr/bin/env bash
# End-of-release stress suite runner for Nyra (OpenCircle HARDEN style).
#
# Runs the fast release stress & perf checks in minutes and prints a pass/fail summary.
# Usage:
#   scripts/perf/stress_suite.sh [--with-100k-disk] [--with-idle] [--out-dir DIR]
set -euo pipefail

ROOT="$(cd "$(dirname "${BASH_SOURCE[0]}")/../.." && pwd)"
cd "$ROOT"

WITH_100K=0
WITH_IDLE=0
OUT=""
while [ $# -gt 0 ]; do
  case "$1" in
    --with-100k-disk) WITH_100K=1; shift ;;
    --with-idle) WITH_IDLE=1; shift ;;
    --out-dir) OUT="$2"; shift 2 ;;
    -h|--help) sed -n '2,8p' "$0"; exit 0 ;;
    *) echo "unknown option $1" >&2; exit 2 ;;
  esac
done

TMPD=""
cleanup() { [ -n "$TMPD" ] && rm -rf "$TMPD"; }
trap cleanup EXIT
if [ -z "$OUT" ]; then
  TMPD="$(mktemp -d)"
  OUT="$TMPD"
else
  mkdir -p "$OUT"
fi

echo "== Nyra Release Stress Suite =="
echo "out: $OUT"

if [ "$WITH_100K" = 1 ]; then
  echo "-- Generating 100k synthetic library + hostile fixtures --"
  python3 scripts/fixtures/gen_100k_library.py --out "$OUT/stress-100k" --count 100000
fi

echo "-- Running ignored release stress_soak binary --"
cargo test --release -p lucidra-app --test stress_soak -- --ignored --nocapture

echo "-- Running existing release 100k & viewer budget checks --"
cargo test --release -p lucidra-library --test search_perf -- --ignored --nocapture --test-threads=1
cargo test --release -p lucidra-app --test viewer_perf -- --ignored --nocapture
cargo test --release -p lucidra-app --test motion_lively_grid -- --ignored --nocapture
cargo test --release -p lucidra-app --test timeline_zoom_perf -- --ignored --nocapture

if [ "$WITH_IDLE" = 1 ]; then
  echo "-- Building release nyra and sampling idle CPU/RAM --"
  cargo build --release -p lucidra-app --bin nyra
  BIN="${CARGO_TARGET_DIR:-target}/release/nyra"
  if [ -n "${DISPLAY:-}" ] || [ -n "${WAYLAND_DISPLAY:-}" ]; then
    scripts/perf/idle_soak.sh -d 30 -e 2 -w 8 -o "$OUT/idle-gpu" -- "$BIN" --no-settings
  else
    echo "note: no DISPLAY/WAYLAND_DISPLAY; skipping live window idle soak (run with xvfb-run for headless)"
  fi
fi

echo "== Stress Suite PASS =="
