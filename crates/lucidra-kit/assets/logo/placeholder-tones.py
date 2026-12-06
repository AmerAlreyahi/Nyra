#!/usr/bin/env python3
# SPDX-License-Identifier: GPL-3.0-or-later
"""Writes tones.png: Lucidra's PLACEHOLDER mark (a lens: a ring and a pupil) in the
format logo.rs reads (512x512 grey+alpha; grey 0..255 = tone 0..15 of the accent's
ramp, alpha = coverage). Replace with the owner's chosen logo (PLAN.md §16)."""
import math, struct, zlib, pathlib

N, SS = 512, 4  # size, supersamples per axis
c = N / 2


def sample(x, y):
    dx, dy = x - c, y - c
    r = math.hypot(dx, dy)
    ring = 150 <= r <= 236
    pupil = r <= 78
    if not (ring or pupil):
        return None
    # light from the top-left: tone 13 there, 4 at the bottom-right
    t = (dx + dy) / (2 * 236)
    tone = (8.5 - 4.5 * t) if ring else (10.5 - 2.0 * t)
    return max(0.0, min(15.0, tone)) * 17


rows = []
for y in range(N):
    row = bytearray([0])
    for x in range(N):
        v, a = 0.0, 0
        for sy in range(SS):
            for sx in range(SS):
                s = sample(x + (sx + 0.5) / SS, y + (sy + 0.5) / SS)
                if s is not None:
                    v += s
                    a += 1
        row += bytes([int(v / a) if a else 0, round(255 * a / (SS * SS))])
    rows.append(bytes(row))


def chunk(kind, data):
    body = kind + data
    return struct.pack(">I", len(data)) + body + struct.pack(">I", zlib.crc32(body))


png = b"\x89PNG\r\n\x1a\n" + chunk(b"IHDR", struct.pack(">IIBBBBB", N, N, 8, 4, 0, 0, 0))
png += chunk(b"IDAT", zlib.compress(b"".join(rows), 9)) + chunk(b"IEND", b"")
pathlib.Path(__file__).with_name("tones.png").write_bytes(png)
