#!/usr/bin/env bash
# Lucidra perf harness (PLAN.md §2, §8 Phase 0 task 7). Linux + macOS. Windows: run.ps1.
#
# Runs a binary N times and prints min / median / p95 / max of:
#   wall_ms    process start -> exit (use the binary's own --exit-after-first-frame style flag)
#   rss_mb     peak resident set size of the process (needs /usr/bin/time; GNU or BSD)
#   <key>      every "PERF <key>=<number>" line the binary prints on stdout
#              (convention: first_frame_ms, first_paint_ms, open_ms ... measured in-process)
#
# Usage:
#   scripts/perf/run.sh [-n 20] [-w 2] [-i SECONDS] [-j out.json] [-l label] -- <binary> [args...]
#     -n  measured runs (default 20)     -w  warm-up runs, not counted (default 2)
#     -i  idle mode: let the process run SECONDS, sample its RSS, then kill it (idle RAM budget)
#     -j  also write a JSON summary      -l  label stored in the JSON (machine/build notes)
#
# Examples:
#   scripts/perf/run.sh -n 10 -- target/release/tiles img.jpg --exit-after 1
#   scripts/perf/run.sh -n 10 -- target/release/imgbench one preview-turbo-dct photo-24mp.jpg --iters 1
#   scripts/perf/run.sh -n 5 -i 5 -- target/release/lucidra photo.jpg      # idle RSS after 5 s
set -euo pipefail

N=20 WARM=2 IDLE="" JSON="" LABEL=""
while [ $# -gt 0 ]; do
  case "$1" in
    -n) N="$2"; shift 2 ;;
    -w) WARM="$2"; shift 2 ;;
    -i) IDLE="$2"; shift 2 ;;
    -j) JSON="$2"; shift 2 ;;
    -l) LABEL="$2"; shift 2 ;;
    --) shift; break ;;
    -h|--help) sed -n '2,20p' "$0"; exit 0 ;;
    *) echo "unknown option $1 (did you forget -- before the binary?)" >&2; exit 2 ;;
  esac
done
[ $# -ge 1 ] || { echo "usage: $0 [opts] -- <binary> [args...]" >&2; exit 2; }

OS="$(uname -s)"
TMPD="$(mktemp -d)"; trap 'rm -rf "$TMPD"' EXIT
now_ms() { if [ "$OS" = Darwin ]; then python3 -c 'import time;print(int(time.time()*1000))'; else echo $(( $(date +%s%N) / 1000000 )); fi; }

TIME_BIN=""
if [ -x /usr/bin/time ]; then
  if /usr/bin/time -v true 2>/dev/null; then TIME_BIN="gnu"; elif /usr/bin/time -l true 2>/dev/null; then TIME_BIN="bsd"; fi
fi
[ -n "$TIME_BIN" ] || echo "note: /usr/bin/time not found, rss_mb will be missing (apt install time)" >&2

rss_of_pid() { # current RSS (MB) of a running pid
  if [ -r "/proc/$1/status" ]; then awk '/VmRSS/ {printf "%.1f", $2/1024}' "/proc/$1/status"
  else ps -o rss= -p "$1" | awk '{printf "%.1f", $1/1024}'; fi
}

# One file per metric (no associative arrays: macOS ships bash 3.2).
mkdir -p "$TMPD/series"
add() { [ -n "$2" ] && echo "$2" >> "$TMPD/series/$1"; return 0; }

run_once() { # run_once <cmd...>; records samples when REC=1
  local out="$TMPD/out" err="$TMPD/err" t0 t1
  if [ -n "$IDLE" ]; then
    "$@" >"$out" 2>"$err" & local pid=$!
    sleep "$IDLE"; local rss; rss="$(rss_of_pid $pid || true)"
    kill "$pid" 2>/dev/null || true; wait "$pid" 2>/dev/null || true
    [ "$REC" = 1 ] && [ -n "$rss" ] && add idle_rss_mb "$rss"
  else
    t0=$(now_ms)
    case "$TIME_BIN" in
      gnu) /usr/bin/time -v -o "$TMPD/time" "$@" >"$out" 2>"$err" || true ;;
      bsd) /usr/bin/time -l "$@" >"$out" 2>"$TMPD/time" || true ;;
      *) "$@" >"$out" 2>"$err" || true ;;
    esac
    t1=$(now_ms)
    if [ "$REC" = 1 ]; then
      add wall_ms $(( t1 - t0 ))
      case "$TIME_BIN" in
        gnu) add rss_mb "$(awk -F: '/Maximum resident set size/ {printf "%.1f", $2/1024}' "$TMPD/time")" ;;
        bsd) add rss_mb "$(awk '/maximum resident set size/ {printf "%.1f", $1/1048576}' "$TMPD/time")" ;;
      esac
    fi
  fi
  if [ "$REC" = 1 ]; then
    while IFS='=' read -r k v; do add "$k" "$v"; done < <(sed -n 's/^PERF \([A-Za-z0-9_]*\)=\([0-9.]*\).*/\1=\2/p' "$out")
  fi
}

REC=0; for _ in $(seq 1 "$WARM"); do run_once "$@"; done
REC=1; for i in $(seq 1 "$N"); do run_once "$@"; printf '\rrun %d/%d' "$i" "$N" >&2; done; echo >&2

stats() { # stats <file> -> "min median p95 max count"
  sort -g "$1" | awk '{a[NR]=$1} END {
    if (NR==0) exit; m=(NR%2)?a[(NR+1)/2]:(a[NR/2]+a[NR/2+1])/2; p=a[int(0.95*(NR-1)+1.5)]; if(p=="")p=a[NR];
    printf "%.2f %.2f %.2f %.2f %d", a[1], m, p, a[NR], NR }'
}

printf '%-18s %10s %10s %10s %10s %5s\n' metric min median p95 max n
JS=""
for f in "$TMPD"/series/*; do
  [ -e "$f" ] || continue
  k="$(basename "$f")"
  read -r mn md p9 mx c <<<"$(stats "$f")"
  printf '%-18s %10s %10s %10s %10s %5s\n' "$k" "$mn" "$md" "$p9" "$mx" "$c"
  JS="$JS${JS:+,}\"$k\":{\"min\":$mn,\"median\":$md,\"p95\":$p9,\"max\":$mx,\"n\":$c}"
done
if [ -n "$JSON" ]; then
  cmd="$(printf '%s ' "$@" | sed 's/\\/\\\\/g; s/"/\\"/g')"
  printf '{"tool":"scripts/perf/run.sh","date":"%s","os":"%s","arch":"%s","label":"%s","cmd":"%s","runs":%s,"metrics":{%s}}\n' \
    "$(date -u +%Y-%m-%dT%H:%M:%SZ)" "$OS" "$(uname -m)" "$LABEL" "${cmd% }" "$N" "$JS" > "$JSON"
  echo "wrote $JSON" >&2
fi
