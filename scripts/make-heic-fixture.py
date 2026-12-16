#!/usr/bin/env python3
"""Makes crates/lucidra-media/tests/fixtures/quadrants.heic (spec HC, AC-HC-7).

A synthetic 64 x 48 picture (red / green / blue / white quadrants) with EXIF (Make, Model,
DateTimeOriginal, GPS), encoded by libheif's x265 through pillow-heif. Nothing but this
script's own pixels goes in: the file is licence-clean. Run once, commit the result:

    python3 -m venv /tmp/v && /tmp/v/bin/pip install pillow pillow-heif
    /tmp/v/bin/python scripts/make-heic-fixture.py crates/lucidra-media/tests/fixtures/quadrants.heic

Equivalent with the libheif-examples tool: save the quadrants as PNG and run
`heif-enc -q 60 quadrants.png -o quadrants.heic` (EXIF is then added by hand; the tests need it).
"""
import sys

import pillow_heif
from PIL import Image, ImageDraw

W, H = 64, 48
im = Image.new("RGB", (W, H))
d = ImageDraw.Draw(im)
d.rectangle([0, 0, W // 2 - 1, H // 2 - 1], fill=(230, 30, 30))
d.rectangle([W // 2, 0, W - 1, H // 2 - 1], fill=(30, 200, 30))
d.rectangle([0, H // 2, W // 2 - 1, H - 1], fill=(30, 30, 230))
d.rectangle([W // 2, H // 2, W - 1, H - 1], fill=(240, 240, 240))

exif = Image.Exif()
exif[0x010F] = "Lucidra"  # Make
exif[0x0110] = "Fixture 1"  # Model
exif.get_ifd(0x8769)[0x9003] = "2024:05:06 07:08:09"  # DateTimeOriginal
gps = exif.get_ifd(0x8825)
gps[1], gps[2] = "N", (48.0, 51.0, 24.0)
gps[3], gps[4] = "E", (2.0, 21.0, 7.0)

pillow_heif.register_heif_opener()
im.save(sys.argv[1], format="HEIF", quality=60, exif=exif.tobytes())
