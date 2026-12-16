#!/usr/bin/env bash
# SPDX-License-Identifier: GPL-3.0-or-later
# File-structure check (AGENTS.md "File structure and reuse", ADR 0019): warns about any app-code
# `.rs` file over $LIMIT lines (default 1000). Test code does not count: `*_tests.rs`, `tests.rs`,
# `tests/`, `testing/` (the kit's test harness), `examples/`, `benches/`. Warns only, never fails.
set -u
cd "$(dirname "$0")/.."
LIMIT="${LIMIT:-1000}"
n=0
while read -r lines file; do
  [ "$file" = total ] && continue
  if [ "$lines" -gt "$LIMIT" ]; then
    n=$((n + 1))
    echo "::warning file=$file::$file has $lines lines (aim: under $LIMIT; split by job, ADR 0019)"
  fi
done < <(find crates -name '*.rs' \
  -not -name '*_tests.rs' -not -name 'tests.rs' \
  -not -path '*/tests/*' -not -path '*/testing/*' -not -path '*/examples/*' -not -path '*/benches/*' \
  -print0 | xargs -0 wc -l | sort -rn)
echo "file-size: $n app-code file(s) over $LIMIT lines (warning only)"
exit 0
