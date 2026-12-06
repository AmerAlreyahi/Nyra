# Next session

_Read with `AGENTS.md` and `PLAN.md`. Last session: `docs/sessions/2026-12-06-kickoff.md`._

## Status
Live status: `docs/STATUS.md` (read it first).
Phase D (design) and Phase 0 spikes in progress on branch `claude/sleepy-cannon-e4uhiu`.
Design review PR 1 (kit port, spec, brand options, Viewer + Player screens) opened for the owner.
No feature code until the owner approves the designs.

## Audio player (2026-12-06, builder)
- Done on the branch: spec `docs/specs/audio-player.md` (AC-AUDIO-1…12, test map), ADR 0010,
  `lucidra-player` (queue, runtime-loaded mpv engine, lofty tags), `lucidra-media::cover`, the app
  (Music = Now playing, docked bar, Settings › Player, keys, memory), kit `now_playing::dock`,
  goldens, CI (libmpv in gate + installers, `--self-test-audio` smokes), `docs/perf.md`,
  `docs/manual-tests/audio.md`.
- Next: reviewer + breaker on the audio PR; CI green on all OS; pin `MPV_WIN_SHA256`; owner's
  manual run; then media keys / MPRIS / SMTC (`souvlaki`) and the mini-player window.
- Owner decisions: ADR 0010 §2 (runtime loading) and §8 (AppImage without libmpv).

## Image viewer (2026-12-06, builder, branch `claude/image-viewer`)
- Done on the branch: spec `docs/specs/image-viewer.md` (AC-VIEW-1…12, out of scope, design
  differences, test map), ADR 0011 (pool, tickets, preview first, `image::allocate`, no tiles yet,
  sRGB assumed), `lucidra-media::image` (formats, natural sort, folder, decoders: libjpeg-turbo DCT,
  `image`, jxl-oxide, resvg, AVIF feature; EXIF orientation / preview / facts; pool; LRU), the app
  (`viewer.rs`, `viewer/zoom.rs`, `view/viewer.rs`, `view/photo.rs`; Ctrl+O for images and music,
  drops, `lucidra <file|folder>`, `--self-test-image`), `[viewer]` settings, Show in folder
  (`lucidra-platform::reveal`), goldens `viewer-*` vs `design/screens/viewer-*`, Open with in Inno +
  MSIX + the desktop file (test keeps them equal), CI nasm / AVIF test / image smokes, docs.
- Review + breaker done; every blocker / should-fix / breaker finding fixed with a named test
  (`docs/reviews/2026-12-06-image-viewer.md`, session log `docs/sessions/2026-12-06-image-viewer-fixes.md`);
  `claude/sleepy-cannon-e4uhiu` merged in (c668261). Gate green locally; numbers in `docs/perf.md`
  "Image viewer — review fixes".
- Next: push, CI green on all OS (first run of the pinned setup-nasm, Inno ChangesAssociations,
  Pillow pin); the owner's run of `docs/manual-tests/viewer.md` incl. step 7b (real-GPU upload
  burst, breaker 10).
- Known, not in this PR: folder refresh / file watching (spec out of scope 11), several CLI paths
  (12), HiDPI first decode at 1× (spec differences).
- Then (separate PRs): HEIC + AVIF bundled, RAW, ICC → sRGB (moxcms), animation, tiles > 64 MP,
  compare / slideshow / trash + Undo / rename / wallpaper, single-instance forwarding, macOS
  "Open with" (Apple events), Settings › Viewer.
- Owner decisions: ADR 0011 §6 (no tiles yet) and §7 (sRGB assumed); dimmed vs hidden toolbar
  actions; AVIF only once dav1d is bundled.

## Next
1. Apply the owner's picks (accent, logo, sidebar) to the kit, the canvas mockups and renders.
2. Iterate PR 1 on feedback; then PR 2: render Library, Organise, Settings, Sources screens with the
   kit (`cargo render-screens --group <g>`), matching the canvas mockups in `design/canvas/`.
3. Spikes: pin `MPV_WIN_SHA256` from the first green Windows run; mirror the shinchiro libmpv 7z;
   confirm macOS packaging; collect the owner's manual GPU results into each `RESULTS.md`.
4. Write the images ADR once the owner answers the decoder questions; MSIX ADR once the channel is chosen.

## Blockers / owner actions
- Create the "Lucidra Roadmap" Project board (steps in `docs/roadmap.md`); pin issue #32.
- Apply repo settings (`docs/repo-settings.md`).
- Run the spikes' `MANUAL_TEST.md` on Windows 11 and Ubuntu.
