# 2026-12-13 — File-structure refactor (ADR 0019), pure move

Branch `refactor/file-structure` from `claude/sleepy-cannon-e4uhiu` (19bfaa0). Not pushed, not merged.

## Done
1. Inline test modules of lucidra-app, then of every other crate, moved to sibling `*_tests.rs`.
2. Guards follow the files, not weakened: `motion_guard` (+ allow-list paths), `i18n::every_string_is_used` (now recursive), kit `architecture` (skip test files by name).
3. CI `structure` job: `scripts/check-file-size.sh`, `scripts/duplicate-code.py` (warn only).
4. `app.rs`, `viewer.rs`, `video.rs`, `player.rs`, `library.rs`, `view/settings.rs`, `view/library.rs` -> folders of small parts; kit `glass/gpu.rs`, `button.rs`, player `mpv/video.rs` split.
5. One shared `jobs::blocking(name, f)` instead of four copies (thread names unchanged).

## Verified
- Baseline 19bfaa0: 1,168 passed, 30 ignored, 0 failed (1,198 names).
- After the test-extraction commits: full workspace run identical names and counts.
- After all splits: clippy `-D warnings` and `fmt --check` clean on the workspace; lucidra-app (482 passed, 20 ignored), kit lib + architecture, workspace `--lib --bins` (844 passed) green.
- Only .rs, docs, CI and scripts changed (no golden PNG).
- `scripts/check-file-size.sh`: 0 app-code files over 1,000 lines (was 23).

## Handover (not done)
- The last full workspace run after all splits was cut short (285 passed, 0 failed so far). Next step: `CARGO_TARGET_DIR=<worktree>/target-fs cargo test --workspace --no-fail-fast`, compare sorted test names with the baseline, expect 1,168 / 30.
- Perf not measured (no codegen change expected): `cargo test --release -p lucidra-app --test library_perf -- --nocapture ac_lib_10` and `lucidra --measure-startup`, before (19bfaa0) vs after.
- Confirm `git diff --stat 19bfaa0.. -- '*.png'` is empty.
- Left in the ADR plan: kit `testing/gallery.rs` (3,025) and `testing/shot.rs` (test harness, not split); the 13 duplicate blocks listed in ADR 0019; narrowing the blanket `pub(super)`; `docs/STATUS.md` not updated.
