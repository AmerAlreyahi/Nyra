#!/usr/bin/env python3
# SPDX-License-Identifier: GPL-3.0-or-later
"""Makes every brand raster from the owner's art (packaging/icons/source/).

  icon.jpeg  2048², the arched window on a navy square: the APP ICON.
  logo.png   2048² RGBA, the same window on transparency: the IN-APP LOGO (optional input; the
             6.8 MB original is not committed, pass its path as argv[1] to rebuild the logo).

Writes (committed, so CI needs no image tools):
  packaging/icons/nyra-<size>.png   16 … 512, Linux hicolor (AppImage)
  packaging/icons/nyra.ico          16, 24, 32, 48, 64, 128, 256: rounded square, transparent corners
  packaging/icons/nyra.icns         16 … 512: Apple grid, art inset 10 %, squircle-like radius
  packaging/msix/Assets/*.png          the MSIX manifest's logos
  crates/lucidra-kit/assets/logo/logo-<32|64|128|256>.png   the in-app logo (only with argv[1])
  design/brand/icon-sizes.png          preview: every size at 1x and 2x on a light and a dark taskbar

Every size shows the whole window (owner, 2026-12-15); sizes <= 32 px are sharpened a little.
Run from the repository root: python3 packaging/icons/make-icons.py [logo.png]  (needs Pillow).
"""
import struct
import sys
from io import BytesIO
from pathlib import Path

from PIL import Image, ImageChops, ImageDraw, ImageFilter, ImageFont

ROOT = Path(__file__).resolve().parents[2]
SRC = Image.open(ROOT / "packaging/icons/source/icon.jpeg").convert("RGB")
SMALL_MAX = 32      # at or under this, the simplified crop
WIN_RADIUS = 0.22   # Windows / Linux rounded square
MAC_RADIUS = 0.2237 # Apple's grid corner (close to the squircle)
MAC_INSET = 0.10
BIG = 1024          # masks are drawn at this size and scaled down (anti-aliased)

# crops of the 2048 source, as (left, top, right, bottom)
FULL = (0, 0, 2048, 2048)         # the whole picture (owner, 2026-12-17: zoomed out to 100 %)
SMALL = (500, 300, 1500, 1300)    # the arch, the moon and the first ridge


def crop_for(side):
    # (owner 2026-12-15: the whole window at every size; the small sizes only get sharpened)
    return SRC.crop(FULL)


def rounded(art, side, radius, shadow=False):
    """`art` as a rounded square `side` px with transparent corners."""
    big = art.resize((BIG, BIG), Image.LANCZOS).convert("RGBA")
    mask = Image.new("L", (BIG, BIG), 0)
    ImageDraw.Draw(mask).rounded_rectangle((0, 0, BIG - 1, BIG - 1), radius=BIG * radius, fill=255)
    big.putalpha(ImageChops.multiply(big.getchannel("A"), mask))
    out = big.resize((side, side), Image.LANCZOS)
    if side <= SMALL_MAX:  # crisp the arch edge and the moon
        rgb = out.convert("RGB").filter(ImageFilter.UnsharpMask(1, 90, 2))
        rgb.putalpha(out.getchannel("A"))
        out = rgb
    return out


def win_icon(side):
    return rounded(crop_for(side), side, WIN_RADIUS)


def mac_icon(side):
    """Art inset 10 % on a rounded square, with a soft shadow."""
    canvas = Image.new("RGBA", (BIG, BIG), (0, 0, 0, 0))
    inner = int(BIG * (1 - 2 * MAC_INSET))
    tile = rounded(crop_for(side), inner, MAC_RADIUS)
    off = (BIG - inner) // 2
    shade = Image.new("RGBA", (BIG, BIG), (0, 0, 0, 0))
    shade.paste((0, 0, 0, 90), (off, off + BIG // 64), tile.getchannel("A"))
    canvas.alpha_composite(shade.filter(ImageFilter.GaussianBlur(BIG / 80)))
    canvas.alpha_composite(tile, (off, off))
    return canvas.resize((side, side), Image.LANCZOS)


def png_bytes(im):
    b = BytesIO()
    im.save(b, "PNG", optimize=True)
    return b.getvalue()


def write_ico(path, images):
    """ICO of PNG entries (Pillow would resample one image; the small sizes are their own art)."""
    blobs = [png_bytes(im) for im in images]
    head = struct.pack("<HHH", 0, 1, len(blobs))
    offset = 6 + 16 * len(blobs)
    entries = b""
    for im, blob in zip(images, blobs):
        w = im.width % 256  # 256 is stored as 0
        entries += struct.pack("<BBBBHHII", w, w, 0, 0, 1, 32, len(blob), offset)
        offset += len(blob)
    path.write_bytes(head + entries + b"".join(blobs))


def write_icns(path, made):
    """ICNS of PNG entries; the @2x types reuse the next size up."""
    types = [("icp4", 16), ("icp5", 32), ("icp6", 64), ("ic07", 128), ("ic08", 256), ("ic09", 512),
             ("ic11", 32), ("ic12", 64), ("ic13", 256), ("ic14", 512)]
    body = b""
    for tag, px in types:
        blob = png_bytes(made[px])
        body += tag.encode() + struct.pack(">I", 8 + len(blob)) + blob
    path.write_bytes(b"icns" + struct.pack(">I", 8 + len(body)) + body)


def logo_assets(source):
    """The in-app logo: the window on transparency, noise cleaned, cropped square, 4 sizes."""
    im = Image.open(source).convert("RGBA")
    r, g, b, a = im.split()
    a = a.point(lambda v: 0 if v < 24 else v)  # the hidden grey noise outside the art
    im = Image.merge("RGBA", (r, g, b, a))
    l, t, rt, bt = a.point(lambda v: 255 if v > 128 else 0).getbbox()
    side = max(rt - l, bt - t) + 40
    cx, cy = (l + rt) // 2, (bt + t) // 2
    box = (cx - side // 2, cy - side // 2, cx - side // 2 + side, cy - side // 2 + side)
    sq = im.crop(box)
    out = ROOT / "crates/lucidra-kit/assets/logo"
    for px in (32, 64, 128, 256):
        sq.resize((px, px), Image.LANCZOS).save(out / f"logo-{px}.png", optimize=True)


def preview():
    """design/brand/icon-sizes.png: each size at 1x and 2x on a light and a dark taskbar strip."""
    sizes = [16, 24, 32, 48, 64, 128]
    pad, font = 14, ImageFont.load_default()
    w = pad + sum(s * 3 + 6 + pad for s in sizes)
    h = 128 * 2 + 2 * pad + 14
    sheet = Image.new("RGB", (w, h * 2))
    for row, bg in enumerate([(243, 243, 243), (32, 32, 32)]):
        strip = Image.new("RGBA", (w, h), bg + (255,))
        d = ImageDraw.Draw(strip)
        x = pad
        for s in sizes:
            d.text((x, pad - 4), f"{s} 1x | 2x", fill=(20, 20, 20) if row == 0 else (230, 230, 230), font=font)
            strip.alpha_composite(win_icon(s), (x, pad + 14))
            strip.alpha_composite(win_icon(s * 2), (x + s + 6, pad + 14))
            x += s * 3 + 6 + pad
        sheet.paste(strip.convert("RGB"), (0, row * h))
    sheet.save(ROOT / "design/brand/icon-sizes.png", optimize=True)


def main():
    icons = ROOT / "packaging/icons"
    png_sizes = [16, 24, 32, 48, 64, 128, 256, 512]
    made = {s: win_icon(s) for s in png_sizes}
    for s, im in made.items():
        im.save(icons / f"nyra-{s}.png", optimize=True)
    write_ico(icons / "nyra.ico", [made[s] for s in (16, 24, 32, 48, 64, 128, 256)])
    write_icns(icons / "nyra.icns", {s: mac_icon(s) for s in (16, 32, 64, 128, 256, 512)})
    # MSIX logos (AppxManifest.xml): name -> size; scale-100 is the plain name
    assets = ROOT / "packaging/msix/Assets"
    assets.mkdir(parents=True, exist_ok=True)
    for name, (w, h) in {
        "StoreLogo.png": (50, 50),
        "Square44x44Logo.png": (44, 44),
        "Square150x150Logo.png": (150, 150),
        "Wide310x150Logo.png": (310, 150),
    }.items():
        canvas = Image.new("RGBA", (w, h), (0, 0, 0, 0))
        side = min(w, h)
        canvas.alpha_composite(win_icon(side), ((w - side) // 2, (h - side) // 2))
        canvas.save(assets / name, optimize=True)
    if len(sys.argv) > 1:
        logo_assets(Path(sys.argv[1]))
    preview()


if __name__ == "__main__":
    main()
