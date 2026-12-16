#!/usr/bin/env python3
# SPDX-License-Identifier: GPL-3.0-or-later
"""Rebuilds crates/lucidra-kit/assets/fonts/Inter.ttf from the upstream InterVariable.ttf (OFL, v4.0).

Subset: the characters of the old file (Latin-1, punctuation, arrows) plus Latin Extended-A
(U+0100-017F: Turkish ğ İ ı Ş ş, œ, ...); optical size pinned at 14, weights 400-700.
Usage: python3 scripts/fonts/subset_inter.py <InterVariable.ttf>   (needs fonttools, brotli)
"""
import io
import sys
from fontTools.ttLib import TTFont
from fontTools.varLib import instancer
from fontTools import subset

OUT = "crates/lucidra-kit/assets/fonts/Inter.ttf"
old = set(TTFont(OUT).getBestCmap())
want = old | set(range(0x100, 0x180))
font = instancer.instantiateVariableFont(TTFont(sys.argv[1], lazy=False), {"opsz": 14, "wght": (400, 700)})
buf = io.BytesIO()
font.save(buf)
font = TTFont(io.BytesIO(buf.getvalue()), lazy=False)
opt = subset.Options()
opt.layout_features = ["calt", "dnom", "frac", "locl", "numr", "kern", "ccmp", "mark", "mkmk"]
opt.notdef_outline = True
opt.name_IDs = ["*"]
s = subset.Subsetter(opt)
s.populate(unicodes=want)
s.subset(font)
# the UI asks for the family "Inter" (text.rs BUNDLED); upstream's variable file calls itself "Inter Variable"
for nid, val in {1: "Inter", 4: "Inter Regular", 6: "Inter-Regular", 25: "Inter"}.items():
    font["name"].setName(val, nid, 3, 1, 0x409)
font.save(OUT)
print(OUT, len(want), "characters")
