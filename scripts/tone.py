#!/usr/bin/env python3
# SPDX-License-Identifier: GPL-3.0-or-later
"""Writes a short sine tone as a 16-bit mono WAV (the audio smoke's input; never committed media).

usage: python3 scripts/tone.py <out.wav> [seconds=1.0] [hz=440]
"""
import math
import struct
import sys
import wave


def main() -> None:
    out = sys.argv[1]
    secs = float(sys.argv[2]) if len(sys.argv) > 2 else 1.0
    hz = float(sys.argv[3]) if len(sys.argv) > 3 else 440.0
    rate = 44100
    frames = b"".join(
        struct.pack("<h", int(0.2 * 32767 * math.sin(2 * math.pi * hz * i / rate)))
        for i in range(int(secs * rate))
    )
    with wave.open(out, "wb") as w:
        w.setnchannels(1)
        w.setsampwidth(2)
        w.setframerate(rate)
        w.writeframes(frames)


if __name__ == "__main__":
    main()
