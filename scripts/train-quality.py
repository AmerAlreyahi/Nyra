#!/usr/bin/env python3
# SPDX-License-Identifier: GPL-3.0-or-later
"""Fits the numbers in `crates/lucidra-media/src/image/quality/model.rs` (docs/specs/sorting.md,
AC-SO-11). Not part of the build: run it only to change what the measure learned from.

    python3 scripts/train-quality.py make DATA.pkl PHOTO...    # the features, about 10 minutes
    python3 scripts/train-quality.py fit DATA.pkl              # how well it does, on photos it never saw
    python3 scripts/train-quality.py write DATA.pkl MODEL.rs   # the numbers
    python3 scripts/train-quality.py see                       # what it reads from the picture quality/tests.rs makes

Each photo (sharp, well saved, 1536 x 1024 or larger) is saved many ways: well, compressed too far
(and then saved well), enlarged from a smaller one, with grain, in fog, with its color crushed; a
third of them with only a part of it sharp, before a blurred background. What each version is worth
is found by comparing it with the photo it came from: the width at which a clean, smaller copy of
that photo would look as close to it. The model then learns to tell that from the version alone: a few
small nets, each from its own start, of which the mean is taken.

Needs numpy, scipy, Pillow and scikit-learn.
"""
import os

os.environ.setdefault("OMP_NUM_THREADS", "1")
os.environ.setdefault("OPENBLAS_NUM_THREADS", "1")
import io
import pickle
import random
import sys
from multiprocessing import Pool

import numpy as np
from PIL import Image, ImageDraw, ImageFilter

Image.MAX_IMAGE_PIXELS = None
CROP = (1536, 1024)
EACH = 52
CELLS = 8
NETS = 4
KINDS = ("good",) * 3 + ("pressed",) * 2 + ("larger",) * 3 + ("small", "grain", "color", "fog", "again")

# --- what is read from a picture (the same as quality/mod.rs: change both) ---

_k = np.arange(8)
DCT = np.cos((2 * _k[None] + 1) * _k[:, None] * np.pi / 16) * 0.5
DCT[0] /= np.sqrt(2)
DCT = DCT.astype(np.float32)
_ring = np.maximum.outer(_k, _k)
BANDS = np.stack([(_ring == b) * b * b / (2 * b + 1) for b in range(1, 8)])
BANDS = BANDS.reshape(7, 64).astype(np.float32)
NOISE = 0.15 * np.arange(1, 8) ** 2
TEXTURE = 40.0
LEAST_TILES = 20


def planes(im):
    a = np.asarray(im, np.float32)
    y = a @ np.array([0.299, 0.587, 0.114], np.float32)
    return y, (a[..., 2] - y) * 0.564, (a[..., 0] - y) * 0.713


def half(p):
    h, w = p.shape[0] // 2 * 2, p.shape[1] // 2 * 2
    return p[:h, :w].reshape(h // 2, 2, w // 2, 2).mean((1, 3))


def detail(y):
    """Per band 3..7, how much is left against the coarse detail: the sharpest tenth of the
    picture, then its middle. And how many tiles had anything to read, and how much."""
    h, w = y.shape[0] // 64, y.shape[1] // 64
    if h * w == 0:
        return 0, None, 0.0
    c = DCT @ y[: h * 64, : w * 64].reshape(h * 8, 8, w * 8, 8).transpose(0, 2, 1, 3) @ DCT.T
    e = ((c * c).reshape(-1, 64) @ BANDS.T).reshape(h, 8, w, 8, 7).mean((1, 3)) - NOISE
    low = e[..., :2].mean(-1)
    e, low = e[low > TEXTURE], low[low > TEXTURE]
    if len(low) < LEAST_TILES // 2:
        return len(low), None, 0.0
    r = np.clip(e / low[:, None], 0, None)[:, 2:]
    return len(low), np.log10(np.percentile(r, (90, 50), axis=0) + 0.003), np.log10(np.median(low))


def blocks(p):
    """The height of the 8-pixel grid a hard compression leaves, in levels."""
    found = []
    for a in (p, p.T):
        d = np.abs(np.diff(a, axis=1))
        c = np.clip(d[:, 1:-1] - (d[:, :-2] + d[:, 2:]) / 2, -4, 4).mean(0)
        n, x, c = len(c), np.arange(len(c)), c - c.mean()
        at = lambda f: 2 * abs(np.exp(-2j * np.pi * f * x) @ c) / n
        floor = np.median([at(1 / 8 + d / n) for d in (-12, -9, -6, 6, 9, 12)])
        found.append(max(min(at(1 / 8), at(3 / 8)) - floor, 0) * 4)
    return np.sqrt(min(found))


def features(im, size):
    y, cb, cr = planes(im)
    tiles, fine, much = detail(y)
    if tiles < LEAST_TILES:
        return None
    small = detail(half(y))[1]
    small = np.log10(1.003) * np.ones(5) if small is None else small[0]
    bytes_ = np.log2(np.clip(size / (im.width * im.height), 0.005, 0.5))
    return [*fine[0], *fine[1], *small, blocks(y), max(blocks(half(cb)), blocks(half(cr))), much, bytes_]


# --- what a version is worth ---


def ssim(a, b):
    from scipy.ndimage import uniform_filter as mean

    m, n = mean(a, 7), mean(b, 7)
    va, vb = mean(a * a, 7) - m * m, mean(b * b, 7) - n * n
    c = mean(a * b, 7) - m * n
    return float(((2 * c + 58.5) / (va + vb + 58.5) * ((2 * m * n + 6.5) / (m * m + n * n + 6.5))).mean())


def likeness(small, im):
    if im.size != CROP:
        im = im.resize(CROP, Image.BICUBIC)
    v = [half(p) for p in planes(im)]
    return [ssim(small[0], v[0]), ssim(half(small[0]), half(v[0])), (ssim(small[1], v[1]) + ssim(small[2], v[2])) / 2]


WIDTHS = (0.04, 0.08, 0.125, 0.167, 0.25, 0.333, 0.5, 0.667, 0.85)


def worth(curve, im, small):
    """The share of the photo's width whose clean copy is as close: in light, and in color."""
    got = likeness(small, im)
    out = []
    for i in range(3):
        y = np.maximum.accumulate([c[i] for c in curve] + [1.0])
        out.append(float(np.exp(np.interp(got[i], y, np.log((*WIDTHS, 1.0))))))
    return float(np.sqrt(out[0] * out[1])), out[2]


def save(im, rng, low, high, whole=0.0):
    """The picture as it comes back from a file of some quality, and the file's size. `whole`: how
    often it is a format that loses nothing. (WebP keeps the same picture in three quarters of the
    bytes: what it took is told as a JPEG's.)"""
    if rng.random() < whole:
        return im, im.width * im.height
    b, q = io.BytesIO(), round(rng.uniform(low, high))
    if rng.random() < 0.3:
        im.save(b, "WEBP", quality=q, method=2)
    else:
        im.save(b, "JPEG", quality=q, subsampling=rng.choice((0, 2, 2, 2)))
    got = Image.open(io.BytesIO(b.getvalue()))
    return got.convert("RGB"), b.tell() * (1.3 if got.format == "WEBP" else 1)


def scale(im, f, how=Image.LANCZOS):
    return im.resize((round(CROP[0] * f), round(CROP[1] * f)), how)


def soft(im, rng):
    """The photo with a round part of it sharp, before a blurred background."""
    far = im.filter(ImageFilter.GaussianBlur(rng.uniform(8, 40)))
    w, h = (CROP[0] * rng.uniform(0.2, 0.38), CROP[1] * rng.uniform(0.2, 0.38))
    x, y = (rng.uniform(w, CROP[0] - w), rng.uniform(h, CROP[1] - h))
    near = Image.new("L", CROP, 0)
    ImageDraw.Draw(near).ellipse((x - w, y - h, x + w, y + h), fill=255)
    return Image.composite(im, far, near.filter(ImageFilter.GaussianBlur(20)))


def version(im, kind, rng):
    """`im` made into a version of this kind: the picture, what its file took, and the widths (of
    the photo's) it has and it was made from."""
    if kind == "pressed":
        return *save(im, rng, 5, 80), 1.0, 1.0
    if kind == "again":
        return *save(save(im, rng, 4, 45)[0], rng, 82, 97, 0.1), 1.0, 1.0
    if kind == "small":
        width = rng.uniform(0.35, 0.75)
        return *save(scale(im, width), rng, 10, 97), width, 1.0
    if kind == "color":
        b = io.BytesIO()
        quant = lambda q: [min(255, max(1, round(v * (5000 / q if q < 50 else 200 - 2 * q) / 100))) for v in BASE]
        im.save(b, "JPEG", qtables=[quant(rng.uniform(75, 95)), quant(rng.uniform(4, 15))], subsampling=2)
        return Image.open(io.BytesIO(b.getvalue())).convert("RGB"), b.tell(), 1.0, 1.0
    if kind != "larger":
        return *save(im, rng, 80, 97, 0.2), 1.0, 1.0
    least = 2 ** rng.uniform(-2.7, -0.4)
    s = scale(im, least)
    if rng.random() < 0.6:
        s, _ = save(s, rng, 15, 92)
    got = s.resize(CROP, rng.choice((Image.BICUBIC, Image.BICUBIC, Image.BILINEAR, Image.LANCZOS)))
    if rng.random() < 0.2:
        got = got.filter(ImageFilter.UnsharpMask(rng.uniform(1, 4), rng.randint(50, 150), 0))
    return *save(got, rng, 15, 97, 0.1), 1.0, least


def versions(path):
    rng = random.Random(os.path.basename(path))
    im = Image.open(path).convert("RGB")
    if im.width > 3840 and rng.random() < 0.5:
        im = im.resize((3840, round(im.height * 3840 / im.width)), Image.LANCZOS)
    x, y = (im.width - CROP[0]) // 2, (im.height - CROP[1]) // 2
    if x < 0 or y < 0:
        return path, []
    im = im.crop((x, y, x + CROP[0], y + CROP[1]))

    def judge(ref):
        small = [half(p) for p in planes(ref)]
        return small, [likeness(small, scale(ref, f)) for f in WIDTHS]

    plain = judge(im)
    out = []
    for n in range(EACH):
        ref, known, kind = im, plain, KINDS[n % len(KINDS)]
        if kind == "grain":
            a = np.asarray(im, np.float32)
            g = np.random.default_rng(n).normal(0, rng.uniform(2, 8), a.shape[:2])[..., None]
            ref = Image.fromarray(np.clip(a + g, 0, 255).astype(np.uint8))
        elif kind == "fog":
            ref = Image.blend(im, Image.new("RGB", CROP, (200, 205, 210)), rng.uniform(0.3, 0.75))
        if ref is not im:
            known = judge(ref)
        before = soft(ref, rng) if rng.random() < 0.33 else None
        same = rng.getstate()
        got, size, width, least = version(ref, kind, rng)
        light, color = worth(known[1], got, known[0])
        if before is not None:
            # (saved in the very same way, and worth what its sharp part is)
            rng.setstate(same)
            got, size, _, _ = version(before, kind, rng)
        f = features(got, size)
        if f is None:
            continue
        # (0.8: a picture saved well is worth all of its width; an enlarged one never more than
        # the picture it was made from; color gone costs up to half)
        t = light / width / 0.8
        t = min(t, 0.8 * least) if kind == "larger" else min(t, 1.0)
        t *= float(np.clip((color / width / 0.15) ** 0.5, 0.5, 1))
        kind = kind if before is None else "soft " + kind
        out.append((kind, least, f, float(np.log2(max(t, 0.05)))))
    return path, out


# (the JPEG standard's table for light)
BASE = [16, 11, 10, 16, 24, 40, 51, 61, 12, 12, 14, 19, 26, 58, 60, 55]
BASE += [14, 13, 16, 24, 40, 57, 69, 56, 14, 17, 22, 29, 51, 87, 80, 62]
BASE += [18, 22, 37, 56, 68, 109, 103, 77, 24, 35, 55, 64, 81, 104, 113, 92]
BASE += [49, 64, 78, 87, 103, 121, 120, 101, 72, 92, 95, 98, 112, 100, 103, 99]


# --- the fit ---


def table(data):
    rows = [(p, *r) for p, rs in data for r in rs]
    return (
        np.array([r[0] for r in rows]),
        np.array([r[1] for r in rows]),
        np.array([r[2] for r in rows]),
        np.array([r[3] for r in rows], float),
        np.array([r[4] for r in rows]),
    )


def learn(x, y, seed):
    """NETS small nets, each from its own start. Their mean is steadier than any one of them."""
    from sklearn.neural_network import MLPRegressor

    mid, spread = x.mean(0), x.std(0)
    nets = [
        MLPRegressor(
            hidden_layer_sizes=(CELLS,), activation="tanh", solver="lbfgs", alpha=3, max_iter=3000, random_state=s
        ).fit((x - mid) / spread, y)
        for s in range(seed * NETS, (seed + 1) * NETS)
    ]
    return mid, spread, nets


def answer(model, x):
    mid, spread, nets = model
    return np.mean([m.predict((x - mid) / spread) for m in nets], 0)


def check(data, seed):
    """Every photo judged by a model that never saw it (five folds)."""
    photo, kind, least, x, y = table(data)
    names = sorted(set(photo))
    random.Random(1).shuffle(names)
    got = np.zeros(len(y))
    for i in range(5):
        out = np.isin(photo, names[i::5])
        got[out] = answer(learn(x[~out], y[~out], seed), x[out])
    return photo, kind, least, y, got


def fit(data):
    with Pool(4) as pool:
        runs = pool.starmap(check, [(data, s) for s in range(4)])
    for s, (_, _, _, y, got) in enumerate(runs):
        print(f"seed {s}: off by {2 ** np.sqrt(((y - got) ** 2).mean()):.2f}x, r = {np.corrcoef(y, got)[0, 1]:.3f}")
    photo, kind, least, y, got = runs[0]
    print(f"{len(y)} versions of {len(set(photo))} photos")
    for k in sorted(set(kind)):
        for lo, hi in ((0, 0.15), (0.15, 0.25), (0.25, 0.4), (0.4, 0.7), (0.7, 1.1)):
            i = (kind == k) & (2**y >= lo) & (2**y < hi)
            if i.sum() > 2:
                p = " ".join(f"{2**v:.2f}" for v in np.percentile(got[i], (5, 25, 50, 75, 95)))
                print(f"  {k:12s} worth {lo:.2f} to {hi:.2f} ({i.sum():4d}): says {p}")


def write(data, path):
    _, _, _, x, y = table(data)
    mid, spread, nets = learn(x, y, 0)
    row = lambda v: "[" + ", ".join(f"{a:.5}" if "e" not in f"{a:.5}" else f"{a:.8f}" for a in v) + "]"
    # The mean of the nets is one wider net. (The spread is folded in, so the picture's numbers are only multiplied
    # and moved.)
    w = np.concatenate([m.coefs_[0].T / spread for m in nets])
    b = np.concatenate([m.intercepts_[0] for m in nets]) - w @ mid
    out = np.concatenate([m.coefs_[1][:, 0] for m in nets]) / NETS
    n, cells = x.shape[1], len(w)
    with open(path, "w") as f:
        f.write("// SPDX-License-Identifier: GPL-3.0-or-later\n")
        f.write(f"//! What `scripts/train-quality.py` learned: {cells} cells over the numbers of [`super::read`], then\n")
        f.write("//! one over them. Written by that script; do not edit by hand.\n\n")
        f.write(f"pub const CELLS: [[f32; {n}]; {cells}] = [\n")
        f.writelines(f"    {row(r)},\n" for r in w.tolist())
        f.write(f"];\npub const CELL_AT: [f32; {cells}] = {row(b.tolist())};\n")
        f.write(f"pub const OUT: [f32; {cells}] = {row(out.tolist())};\n")
        f.write(f"pub const OUT_AT: f32 = {np.mean([m.intercepts_[1][0] for m in nets]):.5};\n")


def see():
    x, y = np.meshgrid(np.arange(640), np.arange(384))
    patch = x // 40 * 7 + y // 40 * 13
    fine = 2 + patch % 9
    light = 60 + np.where((x + 2 * y) // fine % 2 == 0, 20 + patch % 50, 0) + patch * 11 % 80
    red = light + np.where((x // 16 + y // 16) % 2 == 0, 24, 0)
    im = Image.fromarray(np.stack([red, light, light + patch % 30], -1).astype(np.uint8))
    print(", ".join(f"{v:.4f}" for v in features(im, 0.125 * 640 * 384)))


def main():
    if sys.argv[1:] == ["see"]:
        return see()
    what, file, *rest = sys.argv[1:]
    if what == "make":
        with Pool(4) as pool:
            data = sorted(pool.imap_unordered(versions, rest, 1))
        with open(file, "wb") as f:
            pickle.dump(data, f)
        return
    with open(file, "rb") as f:
        data = pickle.load(f)
    fit(data) if what == "fit" else write(data, rest[0])


if __name__ == "__main__":
    main()
