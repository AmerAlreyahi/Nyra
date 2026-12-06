#!/usr/bin/env python3
# SPDX-License-Identifier: GPL-3.0-or-later
"""A test photo for the image smoke (CI app-build, AC-VIEW-12): a 1600 x 1200 JPEG of smooth
gradients with an EXIF orientation tag (6: shown turned a quarter clockwise), so
`lucidra --self-test-image` exercises the turbo decoder, EXIF and orientation on every OS.
Needs Pillow (`python3 -m pip install pillow`). Usage: scripts/test-image.py out.jpg"""
import sys

try:
    from PIL import Image
except ImportError:
    sys.exit("test-image.py needs Pillow: python3 -m pip install pillow")

if len(sys.argv) != 2:
    sys.exit(__doc__)

w, h = 1600, 1200
r = Image.linear_gradient("L").resize((w, h))
g = Image.radial_gradient("L").resize((w, h))
b = r.transpose(Image.Transpose.ROTATE_90).resize((w, h))
img = Image.merge("RGB", (r, g, b))
exif = Image.Exif()
exif[0x0112] = 6  # Orientation
exif[0x0110] = "Lucidra test"  # Model
img.save(sys.argv[1], "JPEG", quality=90, exif=exif)
print(f"{sys.argv[1]}: {w} x {h} JPEG, EXIF orientation 6")
