#!/usr/bin/env python3
"""Analyse an idle/soak CSV produced by idle_soak.{sh,ps1} (OpenCircle soak-064-slope method).

Usage:
  python3 scripts/perf/soak_slope.py <samples.csv> [--warmup 10] [--max-idle-cpu 1.0] [--max-rss-mb 125]
"""
from __future__ import annotations

import argparse
import csv
import sys


def fit(pts: list[tuple[float, float]]) -> float:
    n = len(pts)
    if n < 2:
        return 0.0
    mx = sum(x for x, _ in pts) / n
    my = sum(y for _, y in pts) / n
    d = sum((x - mx) ** 2 for x, _ in pts)
    return sum((x - mx) * (y - my) for x, y in pts) / d if d else 0.0


def main() -> int:
    ap = argparse.ArgumentParser(description=__doc__)
    ap.add_argument("csv_path")
    ap.add_argument("--warmup", type=float, default=10.0, help="Warm-up seconds to ignore for slope")
    ap.add_argument("--max-idle-cpu", type=float, default=1.0, help="Fail if post-warmup median CPU %% exceeds this")
    ap.add_argument("--max-rss-mb", type=float, default=125.0, help="Fail if post-warmup rest/end RAM MB exceeds this")
    args = ap.parse_args()

    with open(args.csv_path, newline="", encoding="utf-8") as fh:
        rows = [r for r in csv.DictReader(fh) if r.get("elapsed_s")]
    if not rows:
        print("FAIL: no samples in", args.csv_path, file=sys.stderr)
        return 2

    if any(r.get("note") == "GONE" for r in rows):
        print("FAIL: target process exited/crashed during soak", file=sys.stderr)
        return 1

    rest = [r for r in rows if r.get("note", "").endswith("rest")]
    live = [r for r in rows if r not in rest]
    skip = {"time", "elapsed_s", "iter", "note", "helpers"}
    metrics = [k for k in rows[0] if k not in skip and rows[0][k] != ""]
    warm = [r for r in live if float(r["elapsed_s"]) >= args.warmup] or live
    t0 = float(warm[0]["elapsed_s"])

    print(
        f"samples {len(rows)} (live {len(live)}, after warm-up {len(warm)}), "
        f"span {(float(warm[-1]['elapsed_s']) - t0) / 60:.2f} min"
    )
    print("| metric | first | warm start | end | rest | slope/h | 1st half /h | 2nd half /h | verdict |")
    print("|---|---|---|---|---|---|---|---|---|")

    failed = False
    for m in metrics:
        pts = [((float(r["elapsed_s"]) - t0) / 3600.0, float(r[m])) for r in warm if r.get(m, "") != ""]
        if len(pts) < 2:
            continue
        h = len(pts) // 2
        s, s1, s2 = fit(pts), fit(pts[: h + 1]), fit(pts[h:])
        base = max(abs(pts[0][1]), 1e-9)
        span_h = pts[-1][0] or 1e-9
        grow = (pts[-1][1] - pts[0][1]) / base

        if m == "cpu_pct":
            vals = sorted(y for _, y in pts)
            med = vals[len(vals) // 2]
            verdict = "OK" if med <= args.max_idle_cpu else f"FAIL (> {args.max_idle_cpu}%)"
            if med > args.max_idle_cpu:
                failed = True
        elif abs(grow) < 0.03 or abs(s * span_h) / base < 0.03:
            verdict = "flat"
        elif s > 0 and s2 > 0.5 * s1 and s2 * span_h / base > 0.02:
            verdict = "LEAK?"
            failed = True
        elif s > 0:
            verdict = "rises, plateaus"
        else:
            verdict = "falls"

        if m in ("rss_mb", "private_mb", "ws_mb"):
            val = float(rest[-1][m]) if rest and rest[-1].get(m) else pts[-1][1]
            if val > args.max_rss_mb:
                verdict = f"{verdict} (OVER {args.max_rss_mb:g} MB)"
                failed = True

        rv = rest[-1][m] if rest else ""
        print(
            f"| {m} | {live[0][m]} | {pts[0][1]:g} | {pts[-1][1]:g} | {rv} | "
            f"{s:+.2f} | {s1:+.2f} | {s2:+.2f} | {verdict} |"
        )

    return 1 if failed else 0


if __name__ == "__main__":
    raise SystemExit(main())
