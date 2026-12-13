#!/usr/bin/env python3
# SPDX-License-Identifier: GPL-3.0-or-later
"""Duplicate-code report (AGENTS.md "Do it twice -> share it", ADR 0019).

Reports runs of at least MIN identical non-blank, non-comment lines (whitespace ignored) that
appear in two or more places in app code (tests, examples and the kit's test harness excluded).
Prints GitHub `::warning` lines; always exits 0. Usage: scripts/duplicate-code.py [MIN]"""
import os, sys, hashlib, collections

MIN = int(sys.argv[1]) if len(sys.argv) > 1 else 10
MIN_CHARS = 250  # skip runs of brace/import boilerplate
root = os.path.join(os.path.dirname(os.path.abspath(__file__)), '..')
skip_dirs = {'tests', 'testing', 'examples', 'benches', 'target', 'spikes'}

files = []
for d, dirs, names in os.walk(os.path.join(root, 'crates')):
    dirs[:] = [x for x in dirs if x not in skip_dirs and not x.startswith('target')]
    for n in names:
        if n.endswith('.rs') and not n.endswith('_tests.rs') and n != 'tests.rs':
            files.append(os.path.join(d, n))

norm = {}
windows = collections.defaultdict(list)
for f in sorted(files):
    rows = []
    for i, l in enumerate(open(f, encoding='utf-8', errors='replace'), 1):
        t = l.strip()
        if t and not t.startswith('//') and not t.startswith('use ') and t not in ('}', '{', '};', '});'):
            rows.append((i, t))
    norm[f] = rows
    for k in range(len(rows) - MIN + 1):
        w = rows[k:k + MIN]
        text = '\n'.join(t for _, t in w)
        if len(text) >= MIN_CHARS:
            windows[hashlib.sha1(text.encode()).hexdigest()].append((f, w[0][0], w[-1][0], k))

covered = set()  # (file, row index) already reported: overlapping windows are one block
groups = 0
for h, locs in sorted(windows.items(), key=lambda kv: kv[1][0]):
    if len(locs) < 2 or any((f, k) in covered for f, _, _, k in locs):
        continue
    for f, _, _, k in locs:
        covered.update((f, k + j) for j in range(MIN))
    groups += 1
    where = '; '.join('%s:%d' % (os.path.relpath(f, root), a) for f, a, _, _ in locs)
    f0, a0 = os.path.relpath(locs[0][0], root), locs[0][1]
    print('::warning file=%s,line=%d::%d+ identical lines also at %s' % (f0, a0, MIN, where))
print('duplicate-code: %d duplicated block(s) of %d+ lines (warning only)' % (groups, MIN))
