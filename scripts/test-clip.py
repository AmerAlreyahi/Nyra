#!/usr/bin/env python3
# SPDX-License-Identifier: GPL-3.0-or-later
"""Writes a short YUV4MPEG2 clip (the video smoke's input, AC-VIDEO-14; never committed media).

A moving gradient, 4:2:0, no encoder needed: any FFmpeg demuxes it.
usage: python3 scripts/test-clip.py <out.y4m> [seconds=1.0] [width=320] [height=180] [fps=25]
"""
import sys


def main() -> None:
    out = sys.argv[1]
    secs = float(sys.argv[2]) if len(sys.argv) > 2 else 1.0
    w = int(sys.argv[3]) if len(sys.argv) > 3 else 320
    h = int(sys.argv[4]) if len(sys.argv) > 4 else 180
    fps = int(sys.argv[5]) if len(sys.argv) > 5 else 25
    cw, ch = (w + 1) // 2, (h + 1) // 2
    with open(out, "wb") as f:
        f.write(f"YUV4MPEG2 W{w} H{h} F{fps}:1 Ip A1:1 C420jpeg\n".encode())
        for n in range(round(secs * fps)):
            f.write(b"FRAME\n")
            f.write(bytes((x + y + n * 4) % 256 for y in range(h) for x in range(w)))
            f.write(bytes([(n * 8) % 256]) * (cw * ch))
            f.write(bytes([128]) * (cw * ch))


if __name__ == "__main__":
    main()
