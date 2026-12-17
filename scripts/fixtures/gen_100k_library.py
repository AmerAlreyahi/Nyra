#!/usr/bin/env python3
"""Synthetic 100k-item media library + hostile-input generator (stdlib only).

Generates a realistic folder tree (photos by year/place, videos, audio tracks)
plus a `hostile/` subfolder matching AGENTS.md "Break" cases (0-byte, truncated,
pixel-bomb JPEG header, Arabic/mixed-RTL/emoji filenames, and on POSIX a
non-UTF-8 filename) without any external dependencies.

Usage:
  python3 scripts/fixtures/gen_100k_library.py [--out DIR] [--count 100000] [--no-hostile] [--force]
"""
from __future__ import annotations

import argparse
import os
import struct
import time
import zlib
from pathlib import Path

PLACES = ["Wadi Rum", "Amman", "Petra", "Aqaba", "Jerash", "Dead Sea", "Madaba", "Ajloun"]
ARTISTS = ["Fairuz", "Umm Kulthum", "Marcel Khalife", "Sabah Fakhri", "Mashrou Leila", "Julia Boutros"]

# Valid 8x8 grayscale baseline JPEG (SOF0 8x8, valid DHT/DQT/SOS/EOI).
# Unique items inject a COM segment (FF FE) immediately before EOI (FF D9).
TINY_JPEG_HEAD = bytes.fromhex(
    "ffd8ffe000104a46494600010100000100010000"
    "ffdb004300" + "08" * 64 +
    "ffc0000b080008000801011100"
    "ffc4001f0000010501010101010100000000000000000102030405060708090a0b"
    "ffc400b5100002010303020403050504040000017d"
    "01020300041105122131410613516107227114328191a1082342b1c11552d1f02433627282"
    "090a161718191a25262728292a3435363738393a434445464748494a535455565758595a63"
    "6465666768696a737475767778797a838485868788898a92939495969798999aa2a3a4a5a6"
    "a7a8a9aab2b3b4b5b6b7b8b9bac2c3c4c5c6c7c8c9cad2d3d4d5d6d7d8d9dae1e2e3e4e5e6"
    "e7e8e9eaf1f2f3f4f5f6f7f8f9fa"
    "ffda0008010100003f00fb28a280"
)
JPEG_EOI = b"\xff\xd9"


def make_png(w: int, h: int, tag: int) -> bytes:
    def chunk(kind: bytes, data: bytes) -> bytes:
        body = kind + data
        return struct.pack(">I", len(data)) + body + struct.pack(">I", zlib.crc32(body) & 0xFFFFFFFF)

    ihdr = struct.pack(">IIBBBBB", w, h, 8, 2, 0, 0, 0)
    r, g, b = (tag * 37) & 255, (tag * 73) & 255, (tag * 139) & 255
    row = b"\x00" + bytes([r, g, b]) * w
    idat = zlib.compress(row * h, level=1)
    text = f"nyra-id={tag}".encode("ascii")
    return b"\x89PNG\r\n\x1a\n" + chunk(b"IHDR", ihdr) + chunk(b"tEXt", b"Comment\x00" + text) + chunk(b"IDAT", idat) + chunk(b"IEND", b"")


def make_wav(tag: int) -> bytes:
    # 0.05 s silent 8 kHz mono 8-bit PCM + unique INFO chunk so BLAKE3 quick_id differs.
    pcm = b"\x80" * 400
    info_txt = f"NYRA{tag:08x}\x00".encode("ascii")
    if len(info_txt) % 2:
        info_txt += b"\x00"
    info_sub = b"ICMT" + struct.pack("<I", len(info_txt)) + info_txt
    list_chunk = b"LIST" + struct.pack("<I", 4 + len(info_sub)) + b"INFO" + info_sub
    fmt = struct.pack("<HHIIHH", 1, 1, 8000, 8000, 1, 8)
    riff_body = (
        b"WAVE"
        + b"fmt " + struct.pack("<I", len(fmt)) + fmt
        + b"data" + struct.pack("<I", len(pcm)) + pcm
        + list_chunk
    )
    return b"RIFF" + struct.pack("<I", len(riff_body)) + riff_body


def make_mp4_stub(tag: int) -> bytes:
    # Minimal ISO-BMFF ftyp + mvhd (duration 42 s, timescale 1000) + free box with unique tag.
    def box(kind: bytes, payload: bytes) -> bytes:
        return struct.pack(">I", 8 + len(payload)) + kind + payload

    ftyp = box(b"ftyp", b"isom\x00\x00\x02\x00isomiso2mp41")
    mvhd_body = bytearray(96)
    struct.pack_into(">I", mvhd_body, 8, 1000)   # timescale
    struct.pack_into(">I", mvhd_body, 12, 42000) # duration = 42 s
    struct.pack_into(">I", mvhd_body, 16, 0x00010000)  # rate 1.0
    struct.pack_into(">H", mvhd_body, 20, 0x0100)      # volume 1.0
    struct.pack_into(">I", mvhd_body, 92, 2)           # next_track_ID
    moov = box(b"moov", box(b"mvhd", bytes(mvhd_body)))
    free = box(b"free", struct.pack("<Q", tag))
    return ftyp + moov + free


def make_jpeg(tag: int) -> bytes:
    payload = struct.pack("<Q", tag)
    com = b"\xff\xfe" + struct.pack(">H", 2 + len(payload)) + payload
    return TINY_JPEG_HEAD + com + JPEG_EOI


def make_pixel_bomb_jpeg(w: int = 16000, h: int = 16000) -> bytes:
    # Patches SOF0 width/height in TINY_JPEG_HEAD to claim huge dimensions in < 1 KiB.
    buf = bytearray(TINY_JPEG_HEAD + JPEG_EOI)
    sof = buf.index(b"\xff\xc0")
    struct.pack_into(">HH", buf, sof + 5, h, w)
    return bytes(buf)


def write_hostile(root: Path) -> int:
    hdir = root / "hostile"
    hdir.mkdir(parents=True, exist_ok=True)
    files: list[tuple[Path, bytes]] = [
        (hdir / "00-empty.jpg", b""),
        (hdir / "01-empty.png", b""),
        (hdir / "02-empty.mp4", b""),
        (hdir / "03-empty.flac", b""),
        (hdir / "04-trunc.jpg", TINY_JPEG_HEAD[:32]),
        (hdir / "05-trunc.png", make_png(8, 8, 1)[:24]),
        (hdir / "06-trunc.mp4", make_mp4_stub(1)[:20]),
        (hdir / "07-bomb-16k.jpg", make_pixel_bomb_jpeg(16000, 16000)),
        (hdir / "08-مرحبا-عربي-2026.jpg", make_jpeg(9_000_001)),
        (hdir / "09-mixed-\u202eRTL-test\u202c-صورة.png", make_png(16, 12, 9_000_002)),
        (hdir / "10-emoji-🏜️-wadi.png", make_png(12, 16, 9_000_003)),
        (hdir / "deep" / "a" / "b" / "c" / "d" / "nested-photo.jpg", make_jpeg(9_000_004)),
    ]
    for path, data in files:
        path.parent.mkdir(parents=True, exist_ok=True)
        path.write_bytes(data)

    written = len(files)
    if os.name == "posix":
        raw_name = os.fsencode(hdir) + b"/11-nonutf8-\xff\xfe.jpg"
        with open(raw_name, "wb") as fh:
            fh.write(make_jpeg(9_000_005))
        written += 1
    return written


def main() -> None:
    ap = argparse.ArgumentParser(description=__doc__)
    ap.add_argument("--out", default="tests/fixtures/stress-100k", help="Output library root")
    ap.add_argument("--count", type=int, default=100_000, help="Total normal media items")
    ap.add_argument("--no-hostile", action="store_true", help="Skip hostile/ subfolder")
    ap.add_argument("--force", action="store_true", help="Regenerate even if manifest matches")
    args = ap.parse_args()

    out = Path(args.out)
    marker = out / ".nyra-stress-manifest"
    want = f"count={args.count};hostile={int(not args.no_hostile)}\n"
    if not args.force and marker.exists() and marker.read_text() == want:
        print(f"kept existing {args.count}-item library at {out}")
        return

    t0 = time.monotonic()
    out.mkdir(parents=True, exist_ok=True)

    # Pre-create leaf directories in bulk so the main loop does zero mkdir syscalls per file.
    photo_dirs: list[Path] = []
    for year in range(2017, 2026):
        for place in PLACES:
            d = out / "photos" / str(year) / place
            d.mkdir(parents=True, exist_ok=True)
            photo_dirs.append(d)

    music_dirs: list[Path] = []
    for artist in ARTISTS:
        for album_idx in range(10):
            d = out / "music" / artist / f"Album {album_idx}"
            d.mkdir(parents=True, exist_ok=True)
            music_dirs.append(d)

    video_dir = out / "videos"
    video_dir.mkdir(parents=True, exist_ok=True)

    png_shapes = [(16, 12), (12, 16), (16, 9), (16, 16), (32, 9)]
    # Reuse a small pool of PNG bodies and vary only the trailing tEXt chunk? No, PNG IEND must be last;
    # 16x12 zlib compresses in ~10 us, and only 1 in 11 images is PNG.
    for i in range(args.count):
        mod = i % 20
        if mod in (0, 1):
            p = video_dir / f"VID_{i:06d}.mp4"
            data = make_mp4_stub(i)
        elif mod == 2:
            d = music_dirs[(i // 20) % len(music_dirs)]
            p = d / f"{(i % 17):02d} - Track {i:06d}.wav"
            data = make_wav(i)
        elif i % 11 == 0:
            d = photo_dirs[(i // 7) % len(photo_dirs)]
            w, h = png_shapes[i % len(png_shapes)]
            p = d / f"IMG_{i:06d}.png"
            data = make_png(w, h, i)
        else:
            d = photo_dirs[(i // 7) % len(photo_dirs)]
            p = d / f"IMG_{i:06d}.jpg"
            data = make_jpeg(i)
        with open(p, "wb") as fh:
            fh.write(data)

    hostile_n = 0 if args.no_hostile else write_hostile(out)
    marker.write_text(want)
    dt = time.monotonic() - t0
    rate = args.count / max(dt, 1e-6)
    print(f"generated {args.count} items (+{hostile_n} hostile) at {out} in {dt:.2f} s ({rate:.0f} files/s)")


if __name__ == "__main__":
    main()
