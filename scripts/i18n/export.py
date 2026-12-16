#!/usr/bin/env python3
# SPDX-License-Identifier: GPL-3.0-or-later
"""Writes docs/translations/nyra-strings-en.json from the English table (crates/lucidra-app/src/i18n/en.rs).

A translator returns the same file with every value translated (nyra-strings-<code>.json).
Run from the repo root: python3 scripts/i18n/export.py
"""
import json
import re

SRC = "crates/lucidra-app/src/i18n/en.rs"
OUT = "docs/translations/nyra-strings-en.json"

src = open(SRC, encoding="utf-8").read()
pairs = re.findall(r'^\s+(\w+):\s*"((?:[^"\\]|\\.)*)",\s*$', src, re.M)
fields = re.findall(r"^\s+(\w+):", src, re.M)
assert len(pairs) == len(fields), "a string the export cannot read (multi-line?)"
strings = {k: json.loads(f'"{v}"') for k, v in pairs}
json.dump(strings, open(OUT, "w", encoding="utf-8"), ensure_ascii=False, indent=2)
open(OUT, "a").write("\n")
print(f"{len(strings)} strings -> {OUT}")
