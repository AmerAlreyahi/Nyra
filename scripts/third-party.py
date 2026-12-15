#!/usr/bin/env python3
# SPDX-License-Identifier: GPL-3.0-or-later
"""Writes crates/lucidra-app/assets/third-party.txt: the Rust libraries Lucidra's crates depend on
directly (normal dependencies), one `name<TAB>licence` per line, sorted, from `cargo metadata`.
Settings > About lists the file; a test (`settings_pages` AC-SET-8) fails when it is out of date.
Run from the repository root: `python3 scripts/third-party.py` (add `--check` to only compare)."""
import json, subprocess, sys, pathlib

def lines():
    meta = json.loads(subprocess.check_output(
        ["cargo", "metadata", "--format-version", "1", "--offline"], text=True))
    members = {p["id"] for p in meta["packages"] if p["id"] in set(meta["workspace_members"])}
    by_name = {}
    for p in meta["packages"]:
        by_name.setdefault(p["name"], []).append(p)
    names = {}
    for p in meta["packages"]:
        if p["id"] not in members:
            continue
        for d in p["dependencies"]:
            if d["kind"] is None and d["name"] not in {m["name"] for m in meta["packages"] if m["id"] in members}:
                names[d["name"]] = None
    out = []
    for n in sorted(names, key=str.lower):
        lic = next((q.get("license") for q in by_name.get(n, []) if q.get("license")), None)
        out.append(f"{n}\t{(lic or 'see the crate').replace(chr(9), ' ')}")
    return "\n".join(out) + "\n"

if __name__ == "__main__":
    path = pathlib.Path(__file__).resolve().parent.parent / "crates/lucidra-app/assets/third-party.txt"
    text = lines()
    if "--check" in sys.argv:
        sys.exit(0 if path.read_text() == text else 1)
    path.write_text(text)
