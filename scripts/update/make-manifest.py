#!/usr/bin/env python3
# SPDX-License-Identifier: GPL-3.0-or-later
"""Writes nyra-update.json (ADR 0026 §3) for a release folder.

usage: make-manifest.py <version> <folder with the release files> [--only KEY ...]

One entry per update channel (key = <channel>-<os>-<arch>, the names lucidra-update looks up):
its file name, size and SHA-256. The manifest is then signed as a whole by release.yml. A missing
file is an error: a release that cannot update one of its channels must not be made.
"""
import hashlib
import json
import pathlib
import sys

ASSETS = {
    "setup-windows-x86_64": "Nyra-Setup-x64.exe",
    "msix-windows-x86_64": "Nyra-x64.msix",
    "zip-windows-x86_64": "nyra-windows-x64.tar.gz",
    "tar-linux-x86_64": "nyra-linux-x64.tar.gz",
    "appimage-linux-x86_64": "nyra-x86_64.AppImage",
    "dmg-macos-aarch64": "Nyra-macos-arm64.app.tar.gz",
}


def main(argv):
    if len(argv) < 3:
        sys.exit(__doc__)
    version, folder = argv[1], pathlib.Path(argv[2])
    keys = argv[4:] if len(argv) > 3 and argv[3] == "--only" else list(ASSETS)
    assets = {}
    for key in keys:
        f = folder / ASSETS[key]
        if not f.is_file():
            sys.exit(f"missing {f}: no update could be made for {key}")
        assets[key] = {
            "name": f.name,
            "size": f.stat().st_size,
            "sha256": hashlib.sha256(f.read_bytes()).hexdigest(),
        }
    manifest = {
        "version": version,
        "notes": f"https://github.com/AmerAlreyahi/Nyra/releases/tag/v{version}",
        "assets": assets,
    }
    (folder / "nyra-update.json").write_text(json.dumps(manifest, indent=2) + "\n")


if __name__ == "__main__":
    main(sys.argv)
