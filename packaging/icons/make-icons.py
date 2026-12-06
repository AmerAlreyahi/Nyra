#!/usr/bin/env python3
# SPDX-License-Identifier: GPL-3.0-or-later
"""Makes the app icons from the kit's PLACEHOLDER mark (crates/lucidra-kit/assets/logo/tones.png).

The mark is drawn in the Sapphire accent (Iris #b197ff) the way `lucidra_kit::logo` mixes its
16-tone ramp, on a rounded Sapphire plate (#091224), so it reads on light and dark taskbars.

Writes (committed, so CI needs no image tools):
  packaging/icons/lucidra-<size>.png   16 … 512 (Linux AppImage / hicolor, sources for the rest)
  packaging/icons/lucidra.ico          16, 24, 32, 48, 64, 128, 256 (exe resource, Inno Setup)
  packaging/icons/lucidra.icns         16 … 512 (macOS .app)
  packaging/msix/Assets/*.png          the MSIX manifest's logos

Run from the repository root: python3 packaging/icons/make-icons.py (needs Pillow).
ponytail: placeholder art; rerun with the owner's real logo (PLAN.md §16, design/brand/README.md).
"""
from pathlib import Path

from PIL import Image, ImageDraw

ROOT = Path(__file__).resolve().parents[2]
ACCENT = (0xB1, 0x97, 0xFF)  # Sapphire accent (Iris)
PLATE = (0x09, 0x12, 0x24)   # Sapphire pane
RIM = (0x2A, 0x3B, 0x5C)


def ramp(accent):
    """`lucidra_kit::logo::ramp`: t0-t7 mixed with black, t8 the accent, t9-t15 with white."""
    dark = [26, 36, 46, 57, 68, 79, 89, 97]
    light = [88, 77, 66, 54, 42, 28, 14]
    mix = lambda pct, to: tuple((c * pct + to * (100 - pct) + 50) // 100 for c in accent)
    return [mix(p, 0) for p in dark] + [accent] + [mix(p, 255) for p in light]


def mark(side):
    tones = Image.open(ROOT / "crates/lucidra-kit/assets/logo/tones.png").convert("LA")
    r = ramp(ACCENT)
    out = Image.new("RGBA", tones.size)
    px, src = out.load(), tones.load()
    for y in range(tones.height):
        for x in range(tones.width):
            v, a = src[x, y]
            i = min(v // 17, 14)
            u = (v - i * 17) / 17
            c = tuple(round(r[i][k] * (1 - u) + r[i + 1][k] * u) for k in range(3))
            px[x, y] = (*c, a)
    return out.resize((side, side), Image.LANCZOS)


def icon(side):
    big = 1024
    img = Image.new("RGBA", (big, big), (0, 0, 0, 0))
    d = ImageDraw.Draw(img)
    inset = big * 0.06
    d.rounded_rectangle(
        (inset, inset, big - inset, big - inset), radius=big * 0.22, fill=PLATE, outline=RIM,
        width=max(1, big // 128),
    )
    m = int(big * 0.62)
    img.alpha_composite(mark(m), ((big - m) // 2, (big - m) // 2))
    return img.resize((side, side), Image.LANCZOS)


def main():
    icons = ROOT / "packaging/icons"
    sizes = [16, 24, 32, 48, 64, 128, 256, 512]
    made = {s: icon(s) for s in sizes}
    for s, im in made.items():
        im.save(icons / f"lucidra-{s}.png", optimize=True)
    made[256].save(icons / "lucidra.ico", sizes=[(s, s) for s in sizes if s <= 256])
    made[512].save(icons / "lucidra.icns")
    # MSIX logos (AppxManifest.xml): name -> size; scale-100 is the plain name
    assets = ROOT / "packaging/msix/Assets"
    assets.mkdir(parents=True, exist_ok=True)
    for name, (w, h) in {
        "StoreLogo.png": (50, 50),
        "Square44x44Logo.png": (44, 44),
        "Square44x44Logo.targetsize-256.png": (256, 256),
        "Square150x150Logo.png": (150, 150),
        "Wide310x150Logo.png": (310, 150),
    }.items():
        canvas = Image.new("RGBA", (w, h), (0, 0, 0, 0))
        side = min(w, h)
        canvas.alpha_composite(icon(side), ((w - side) // 2, (h - side) // 2))
        canvas.save(assets / name, optimize=True)


if __name__ == "__main__":
    main()
