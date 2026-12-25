#!/usr/bin/env python3
# SPDX-License-Identifier: GPL-3.0-or-later
"""Writes CREDITS.md: what Nyra bundles (mpv, FFmpeg, fonts, icons, ...) and the Rust libraries its
crates depend on directly (normal dependencies, `name | licence`, sorted, from `cargo metadata`).
Settings > About opens it on GitHub; a test (`settings_pages` AC-SET-8) fails when it is out of date.
Run from the repository root: `python3 scripts/third-party.py` (add `--check` to only compare)."""
import json, subprocess, sys, pathlib

BUNDLED = [
    ("mpv", "Video and audio playback", "GPL-2.0-or-later"),
    ("FFmpeg", "Decoders inside mpv", "LGPL-2.1-or-later"),
    ("yt-dlp", "Finds what a YouTube link plays", "Unlicense"),
    ("QuickJS-ng", "Runs the scripts YouTube wants answered", "MIT"),
    ("OpenCircle kit", "Components and themes", "MIT"),
    ("Lucide icons", "Icons", "ISC"),
    ("Inter, JetBrains Mono, Noto Sans Arabic", "Fonts", "OFL-1.1"),
    ("libjpeg-turbo", "JPEG decoding", "BSD-3-Clause, IJG, Zlib"),
]

def libraries():
    meta = json.loads(subprocess.check_output(
        ["cargo", "metadata", "--format-version", "1", "--offline"], text=True))
    members = {p["id"] for p in meta["packages"] if p["id"] in set(meta["workspace_members"])}
    member_names = {m["name"] for m in meta["packages"] if m["id"] in members}
    by_name = {}
    for p in meta["packages"]:
        by_name.setdefault(p["name"], []).append(p)
    names = {}
    for p in meta["packages"]:
        if p["id"] not in members:
            continue
        for d in p["dependencies"]:
            if d["kind"] is None and d["name"] not in member_names:
                names[d["name"]] = None
    for n in sorted(names, key=str.lower):
        lic = next((q.get("license") for q in by_name.get(n, []) if q.get("license")), None)
        yield n, (lic or "see the crate").replace("|", "/")

def text():
    out = [
        "# Credits",
        "",
        "Nyra is GPL-3.0-or-later (see [LICENSE](LICENSE)). It bundles or uses the following under their own",
        "licences; the licence texts are in [`LICENSES/`](LICENSES/).",
        "This file is written by `python3 scripts/third-party.py`; do not edit it by hand.",
        "",
        "## Bundled",
        "",
        "| Name | Used for | Licence |",
        "|---|---|---|",
    ]
    out += [f"| {n} | {what} | {lic} |" for n, what, lic in BUNDLED]
    libs = list(libraries())
    out += ["", f"## Rust libraries ({len(libs)})", "", "Every library the crates depend on directly.", "",
            "| Library | Licence |", "|---|---|"]
    out += [f"| `{n}` | {lic} |" for n, lic in libs]
    return "\n".join(out) + "\n"

if __name__ == "__main__":
    path = pathlib.Path(__file__).resolve().parent.parent / "CREDITS.md"
    body = text()
    if "--check" in sys.argv:
        sys.exit(0 if path.read_text() == body else 1)
    path.write_text(body)
