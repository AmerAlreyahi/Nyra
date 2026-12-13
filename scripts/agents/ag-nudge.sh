#!/usr/bin/env bash
# Nudge an Antigravity worker that has gone quiet (its 5-hour limit reset, or it stopped).
# Usage: ag-nudge.sh <conversation-id> <worktree> [idle-minutes]
# Prints one line: "busy", "nudged", "done", or "limit: <message>". Never prints the CSRF token.
set -euo pipefail
conv="$1"; tree="$2"; idle="${3:-60}"
note=$(ls "$tree"/docs/sessions/*slideshow*.md 2>/dev/null | head -1 || true)
if [ -n "$note" ] && grep -qi "^## Done\|gate.*green\|all .*criteria .*pass" "$note" 2>/dev/null && ! grep -qi "^## Handover" "$note"; then echo done; exit 0; fi
# newest change in the worktree (files and commits), ignoring the build dir
newest=$(find "$tree" -path "$tree/target-*" -prune -o -path "$tree/.git" -prune -o -type f -newermt "-${idle} minutes" -print -quit 2>/dev/null)
last_commit=$(git -C "$tree" log -1 --format=%ct 2>/dev/null || echo 0)
if [ -n "$newest" ] || [ $(( $(date +%s) - last_commit )) -lt $(( idle * 60 )) ]; then echo busy; exit 0; fi
H=$(ls -t ~/.gemini/antigravity/daemon/hub_*.json | head -1)
export ANTIGRAVITY_LS_ADDRESS=127.0.0.1:$(python3 -c "import json,sys;print(json.load(open(sys.argv[1]))['httpPort'])" "$H")
export ANTIGRAVITY_CSRF_TOKEN=$(python3 -c "import json,sys;d=json.load(open(sys.argv[1]));print(d.get('csrfToken') or d.get('csrf_token'))" "$H")
out=$(~/.gemini/antigravity/bin/agentapi send-message "$conv" 'Continue the task in your brief (BRIEF-SLIDESHOW.md in your worktree) from where you stopped. Re-read the brief rules first; keep commits small; run the gate before reporting.' 2>&1 || true)
if echo "$out" | grep -qiE "quota|rate.?limit|exhaust|weekly|resource_exhausted"; then
  echo "limit: $(echo "$out" | grep -oiE '.{0,80}(quota|limit|exhaust|weekly).{0,80}' | head -1)"; exit 0
fi
if echo "$out" | grep -qi '"error": *"[^"]'; then echo "error: $(echo "$out" | grep -o '"error": *"[^"]*' | head -1 | cut -c1-160)"; exit 0; fi
echo nudged
