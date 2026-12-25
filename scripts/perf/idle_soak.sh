#!/usr/bin/env bash
# Idle CPU, RAM, FD/eventfd and thread sampler for Nyra (Linux; OpenCircle soak-064-u method).
#
# Usage:
#   scripts/perf/idle_soak.sh [-d SECONDS] [-e EVERY] [-w WARMUP] [-o OUT_DIR] [-m MAX_RSS_MB] [-- <nyra_bin> [args...]]
#   scripts/perf/idle_soak.sh -p PID [-d SECONDS] [-e EVERY] [-o OUT_DIR]
#
# Defaults: -d 60 (seconds), -e 2 (sample interval), -w 10 (warmup s), -m 160 (GPU budget, PLAN.md §2: 136–161 MB measured on a real DX12 GPU, ~100 MB the device; pass 80 for --tiny-skia).
set -euo pipefail

DUR=60 EVERY=2 WARMUP=10 OUT="" PID="" MAX_RSS=160 MAX_CPU=1.0
while [ $# -gt 0 ]; do
  case "$1" in
    -d) DUR="$2"; shift 2 ;;
    -e) EVERY="$2"; shift 2 ;;
    -w) WARMUP="$2"; shift 2 ;;
    -o) OUT="$2"; shift 2 ;;
    -p) PID="$2"; shift 2 ;;
    -m) MAX_RSS="$2"; shift 2 ;;
    -c) MAX_CPU="$2"; shift 2 ;;
    --) shift; break ;;
    -h|--help) sed -n '2,9p' "$0"; exit 0 ;;
    *) echo "unknown option $1" >&2; exit 2 ;;
  esac
done

TMPD=""
cleanup() {
  if [ -n "${SPAWNED_PID:-}" ]; then
    kill "$SPAWNED_PID" 2>/dev/null || true
    wait "$SPAWNED_PID" 2>/dev/null || true
  fi
  if [ -n "$TMPD" ] && [ -d "$TMPD" ]; then
    rm -rf "$TMPD"
  fi
}
trap cleanup EXIT

if [ -z "$OUT" ]; then
  TMPD="$(mktemp -d)"
  OUT="$TMPD"
else
  mkdir -p "$OUT"
fi

if [ -z "$PID" ]; then
  [ $# -ge 1 ] || { echo "need -p PID or -- <binary> [args...]" >&2; exit 2; }
  "$@" >"$OUT/app.out" 2>"$OUT/app.err" &
  SPAWNED_PID=$!
  PID="$SPAWNED_PID"
  sleep 1
fi

CLK_TCK=$(getconf CLK_TCK 2>/dev/null || echo 100)
CSV="$OUT/samples.csv"
echo "time,elapsed_s,rss_mb,cpu_pct,fds,eventfds,threads,helpers,note" > "$CSV"

proc_ticks() {
  awk '{print $14 + $15}' "/proc/$1/stat" 2>/dev/null || echo ""
}

now_ns() { date +%s%N; }
T_START=$(now_ns)
PREV_TICKS=$(proc_ticks "$PID")
PREV_NS="$T_START"

sample_one() {
  local note="${1:-}"
  if [ ! -r "/proc/$PID/status" ]; then
    echo "$(date -Iseconds),,,,,,,,GONE" >> "$CSV"
    return 1
  fi
  local cur_ns cur_ticks dt_s d_ticks cpu_pct rss_kb rss_mb fds evfds threads helpers
  cur_ns=$(now_ns)
  cur_ticks=$(proc_ticks "$PID")
  if [ -z "$cur_ticks" ]; then
    echo "$(date -Iseconds),,,,,,,,GONE" >> "$CSV"
    return 1
  fi
  rss_kb=$(awk '/^VmRSS:/{print $2}' "/proc/$PID/status" 2>/dev/null || echo 0)
  rss_mb=$(awk -v k="$rss_kb" 'BEGIN{printf "%.1f", k/1024}')
  threads=$(awk '/^Threads:/{print $2}' "/proc/$PID/status" 2>/dev/null || echo 0)
  fds=$(ls -1 "/proc/$PID/fd" 2>/dev/null | wc -l | tr -d ' ')
  evfds=$(ls -l "/proc/$PID/fd" 2>/dev/null | grep -c 'anon_inode:\[eventfd\]' || true)
  helpers=$(pgrep -P "$PID" -a 2>/dev/null | wc -l | tr -d ' ')

  dt_s=$(awk -v a="$cur_ns" -v b="$PREV_NS" 'BEGIN{d=(a-b)/1e9; print (d>0?d:1)}')
  d_ticks=$((cur_ticks - PREV_TICKS))
  cpu_pct=$(awk -v dt="$dt_s" -v tk="$d_ticks" -v hz="$CLK_TCK" 'BEGIN{printf "%.2f", (tk / hz / dt) * 100.0}')
  local el_s
  el_s=$(awk -v a="$cur_ns" -v b="$T_START" 'BEGIN{printf "%.1f", (a-b)/1e9}')
  PREV_TICKS="$cur_ticks"
  PREV_NS="$cur_ns"

  echo "$(date -Iseconds),$el_s,$rss_mb,$cpu_pct,$fds,$evfds,$threads,$helpers,$note" >> "$CSV"
}

END_TS=$(( $(date +%s) + DUR ))
while [ "$(date +%s)" -lt "$END_TS" ]; do
  sleep "$EVERY"
  sample_one "" || break
done

sleep 2
sample_one "rest" || true

SCRIPT_DIR="$(cd "$(dirname "${BASH_SOURCE[0]}")" && pwd)"
python3 "$SCRIPT_DIR/soak_slope.py" "$CSV" --warmup "$WARMUP" --max-rss-mb "$MAX_RSS" --max-idle-cpu "$MAX_CPU"
