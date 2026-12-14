#!/usr/bin/env python3
"""Makes quadrants-irot1.heic and quadrants-irot2.heic from quadrants.heic (spec HC, AC-HC-7).

An `irot` property (ISO 23008-12 6.5.10) is added to the primary item of the committed fixture:
angle 1 = 90 degrees counter-clockwise, 2 = 180. Pixels are untouched; only the container grows
(ipco +9 bytes, ipma +1 byte, every iloc offset + delta). Plain Python, no libraries:

    python3 scripts/make-heic-rotated-fixtures.py crates/lucidra-media/tests/fixtures
"""
import struct
import sys
from pathlib import Path


def boxes(b, start=0, end=None):
    end = len(b) if end is None else end
    i = start
    while i + 8 <= end:
        size, kind = struct.unpack(">I4s", b[i : i + 8])
        yield i, size, kind
        i += size


def find(b, kind, start=0, end=None):
    return next((i, s) for i, s, k in boxes(b, start, end) if k == kind)


def add_irot(src, angle, items=(1,)):
    b = bytearray(src)
    meta, msize = find(b, b"meta")
    iprp, psize = find(b, b"iprp", meta + 12, meta + msize)
    ipco, csize = find(b, b"ipco", iprp + 8, iprp + psize)
    ipma, asize = find(b, b"ipma", iprp + 8, iprp + psize)
    n_props = sum(1 for _ in boxes(b, ipco + 8, ipco + csize))
    # ipma (version 0, flags 0): entry_count, then item_id u16, count u8, count x u8
    assert b[ipma + 8] == 0 and b[ipma + 11] == 0, "only the simple ipma"
    p = ipma + 16
    entries = []
    for _ in range(struct.unpack(">I", b[ipma + 12 : ipma + 16])[0]):
        item, count = struct.unpack(">HB", b[p : p + 3])
        entries.append((item, bytes(b[p + 3 : p + 3 + count])))
        p += 3 + count
    assert p == ipma + asize
    body = b""
    added = 0
    for item, assoc in entries:
        if item in items:
            assoc += bytes([0x80 | (n_props + 1)])
            added += 1
        body += struct.pack(">HB", item, len(assoc)) + assoc
    b[ipma + 16 : ipma + asize] = body
    struct.pack_into(">I", b, ipma, asize + added)
    irot = struct.pack(">I4sB", 9, b"irot", angle)
    b[ipco + csize : ipco + csize] = irot
    delta = 9 + added
    struct.pack_into(">I", b, ipco, csize + 9)
    struct.pack_into(">I", b, iprp, psize + delta)
    struct.pack_into(">I", b, meta, msize + delta)
    # iloc (version 0/1, construction method 0): every extent offset moves by the added bytes
    iloc, _ = find(b, b"iloc", meta + 12, meta + msize + delta)
    ver = b[iloc + 8]
    sizes = b[iloc + 12]
    off_sz, len_sz = sizes >> 4, (sizes >> 0) & 15
    base_sz, idx_sz = b[iloc + 13] >> 4, b[iloc + 13] & 15
    assert off_sz == 4 and base_sz in (0, 4)
    q = iloc + 14
    count = struct.unpack(">H", b[q : q + 2])[0]
    q += 2
    for _ in range(count):
        q += 2 + (2 if ver in (1, 2) else 0) + 2  # item_id, [method], data_reference_index
        if base_sz:
            base = struct.unpack(">I", b[q : q + 4])[0]
            struct.pack_into(">I", b, q, base + delta)
            q += 4
        extents = struct.unpack(">H", b[q : q + 2])[0]
        q += 2
        for _ in range(extents):
            if ver in (1, 2) and idx_sz:
                q += idx_sz
            if not base_sz:
                off = struct.unpack(">I", b[q : q + 4])[0]
                struct.pack_into(">I", b, q, off + delta)
            q += 4 + len_sz
    return bytes(b)


out = Path(sys.argv[1])
src = (out / "quadrants.heic").read_bytes()
for angle in (1, 2):
    (out / f"quadrants-irot{angle}.heic").write_bytes(add_irot(src, angle))
# the thumbnail fixture (items: 1 = the image, 2 = its thmb thumbnail): the turn on both, and on
# the image only (a thumbnail the OS would show upside down against the image)
thmb = (out / "quadrants-thmb.heic").read_bytes()
(out / "quadrants-thmb-irot-both.heic").write_bytes(add_irot(thmb, 1, (1, 2)))
(out / "quadrants-thmb-irot-main.heic").write_bytes(add_irot(thmb, 1, (1,)))
