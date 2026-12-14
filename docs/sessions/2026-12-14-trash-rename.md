# 2026-12-14 — Move to Trash with Undo, and rename (TR)

Branch `feat/trash-rename`. Spec `docs/specs/trash-rename.md` (AC-TR-1..5). Design
`design/screens/viewer-trash-undo/`.

## Built

- `lucidra-platform`: `trash` (OS trash, restore), `rename` (in place, refuses an existing target),
  `names` (what an OS allows, `Refusal`), `fileop::Failure`, `testing` (feature `testing`: scratch folder,
  trash probe). New dependency `trash` 5.4 (MIT), `default-features = false`, features `freedesktop`,
  `coinit_apartmentthreaded`; no `jiff`. Size impact was not measured here (CI release builds will show it).
- `lucidra-library`: `edit.rs`, a catalog copy without an item / with a new name (indices remapped).
- `lucidra-app`: `viewer/files/` (trash, rename, undo, jobs, words), Del / F2 / Ctrl+Z, toolbar Trash button
  (own segment, minimal for the slideshow merge), Undo toast (the existing notes system + kit toast),
  rename field in the title pill, menu rows Rename + Move to trash, shortcut-sheet rows,
  `library/files.rs` (patched catalog off-thread + root rescan), EN + AR strings.

## Decisions / differences

- Undo restores the whole trailing run of trashes the toast counts ("3 moved to trash"), newest first; a rename
  is undone alone.
- macOS: the crate cannot list or restore there; restore searches `~/.Trash` (`ponytail:` in `trash.rs`, untested here).
- Bidi override characters are refused on every OS (hardening); RLM / LRM / ALM are allowed.
- Design is silent on the rename field and its refusal line: minimal (kit field in the pill, kit error toast below it).
- The design's `⋯` button is still hidden (AC-UXF-7), so Trash is the only button of its group.
- `ponytail:` upgrade paths: a whole-root rescan per change; TOCTOU between the exists check and the rename;
  stem selection counts chars, not graphemes.

## Verified

Platform 54 tests, app lib 301, viewer goldens (all new ones looked at, Daylight LTR against the design render),
trash round trip with `LUCIDRA_REQUIRE_TRASH=1` on WSL (real freedesktop trash).

## Dependency numbers (measured 2026-12-14)

- Linux x64 release binary (thin LTO, stripped): 33,514,008 -> 33,718,680 bytes, **+204,672 bytes (+0.61 %)**
  (built from the source before the feature, a6aa6bf, and from this branch). Windows and macOS sizes: CI's
  app-build summary; the `windows` 0.62.2 crate is already in the tree (lucidra-kit), so Windows adds only `trash`.
- Cargo.lock gained two crates: `trash` 5.4.2 (MIT) and `urlencoding` 2.1.3 (MIT).
- COM (Windows): every job runs on a fresh thread (`jobs::blocking`); the crate initialises COM
  apartment-threaded on that thread and uninitialises it after; the UI thread never touches COM.
- `cargo deny check` (cargo-deny 0.22.3, run locally): advisories ok, bans ok, licenses ok, sources ok.

## Review fixes (all 12 items) done; see `git log` on the branch, one commit each.

macOS is not compiled or run here: renamex_np, the NSFileManager delete and the NoRestore path wait for CI's
macOS job and a manual test.
