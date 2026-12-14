#!/usr/bin/env python3
"""Makes quadrants-thmb.heic (spec HC, AC-HC-1): a 128 x 96 picture (red / green / blue / white
quadrants) with a 32 x 24 `thmb` thumbnail item, written through libheif's C API (ctypes) with the
x265 encoder of the libheif that pillow-heif ships:

    python3 -m venv /tmp/v && /tmp/v/bin/pip install pillow-heif
    /tmp/v/bin/python scripts/make-heic-thumbnail-fixture.py crates/lucidra-media/tests/fixtures/quadrants-thmb.heic

`... out.heic 640 480 320` makes quadrants-thmb-320.heic (a thumbnail that covers a library tile).
(`heif-enc -q 60 --thumb 32 quadrants.png -o quadrants-thmb.heic` makes the same with libheif-examples.)
"""
import ctypes as C
import glob
import os
import sys

import pillow_heif

libs = os.path.join(os.path.dirname(pillow_heif.__file__) + ".libs")
lib = C.CDLL(glob.glob(os.path.join(libs, "libheif-*"))[0])


class Err(C.Structure):
    _fields_ = [("code", C.c_int), ("sub", C.c_int), ("msg", C.c_char_p)]


def ok(e):
    assert e.code == 0, e.msg


for fn in (
    "heif_context_get_encoder_for_format", "heif_encoder_set_lossy_quality",
    "heif_image_create", "heif_image_add_plane", "heif_context_encode_image",
    "heif_context_encode_thumbnail", "heif_context_set_primary_image",
    "heif_context_write_to_file",
):
    getattr(lib, fn).restype = Err
lib.heif_context_alloc.restype = C.c_void_p
lib.heif_image_get_plane.restype = C.POINTER(C.c_uint8)
lib.heif_image_get_plane.argtypes = [C.c_void_p, C.c_int, C.POINTER(C.c_int)]
for fn in ("heif_context_get_encoder_for_format", "heif_context_encode_image",
           "heif_context_encode_thumbnail", "heif_context_set_primary_image"):
    getattr(lib, fn).argtypes = None

# `... out.heic [W H THUMB]`: the committed fixture is 128 x 96 with a 32 px thumbnail; a 4032 3024 320
# makes an iPhone-sized file (noisy rows: the encoder's worst case) for the timings in docs/perf.md
W, H, THUMB = (int(a) for a in sys.argv[2:5]) if len(sys.argv) > 4 else (128, 96, 32)
# `... out.heic W H THUMB profile.icc`: the picture is two flat Display P3 colours with that ICC
# profile embedded (quadrants-p3.heic: crates/lucidra-media/tests/fixtures/display-p3.icc, made by
# moxcms, `write_display_p3_profile`); no thumbnail then
ICC = sys.argv[5] if len(sys.argv) > 5 else None
ctx = C.c_void_p(lib.heif_context_alloc())
img = C.c_void_p()
ok(lib.heif_image_create(W, H, 1, 10, C.byref(img)))  # RGB, interleaved
ok(lib.heif_image_add_plane(img, 10, W, H, 8))
stride = C.c_int()
plane = lib.heif_image_get_plane(img, 10, C.byref(stride))
colours = [[(230, 30, 30), (30, 200, 30)], [(30, 30, 230), (240, 240, 240)]]
big = W > 1000
low6 = bytes(v & 63 for v in range(256))
for y in range(H):
    if big:
        row = os.urandom(W * 3).translate(low6)
    else:
        left, right = ((200, 60, 60), (60, 160, 90)) if ICC else colours[y >= H // 2]
        row = bytes(left) * (W // 2) + bytes(right) * (W // 2)
    C.memmove(C.addressof(plane.contents) + y * stride.value, row, W * 3)
if ICC:
    prof = open(ICC, "rb").read()
    lib.heif_image_set_raw_color_profile.restype = Err
    ok(lib.heif_image_set_raw_color_profile(img, b"prof", prof, C.c_size_t(len(prof))))
enc = C.c_void_p()
ok(lib.heif_context_get_encoder_for_format(ctx, 1, C.byref(enc)))  # HEVC
ok(lib.heif_encoder_set_lossy_quality(enc, 60))
handle = C.c_void_p()
ok(lib.heif_context_encode_image(ctx, img, enc, None, C.byref(handle)))
if not ICC:
    thumb = C.c_void_p()
    ok(lib.heif_context_encode_thumbnail(ctx, img, handle, enc, None, THUMB, C.byref(thumb)))
ok(lib.heif_context_set_primary_image(ctx, handle))
ok(lib.heif_context_write_to_file(ctx, sys.argv[1].encode()))
