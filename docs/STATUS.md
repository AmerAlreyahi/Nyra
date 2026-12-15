# Lucidra — live status

_The one place to see what is done, in progress and waiting. Updated by the agent after every
step (and at the end of every session). Last update: 2026-12-15 (sharp thumbnail tiers, branch `claude/thumb-tiers`)._
Detail per task: [issues](https://github.com/AmerAlreyahi/lucidra/issues) · plan: [PLAN.md](../PLAN.md) ·
roadmap: [roadmap.md](roadmap.md) · handover: [NEXT_SESSION.md](NEXT_SESSION.md).
Once the GitHub Project board exists (steps in roadmap.md), the board takes over and this page mirrors it.

## 📦 Latest test build

Theme clean-up (9 themes, Midnight OLED true black; reviewed + broken) + single instance (reviewed, broken, fixed) + media folders + Videos / Music + DX12 on Windows + everything before (commit `db9d6f1`, CI run [48990315658](https://github.com/AmerAlreyahi/lucidra/actions/runs/48990315658), all 11 jobs green):
[Windows x64](https://github.com/AmerAlreyahi/lucidra/actions/runs/48990315658/artifacts/16623737084) (Lucidra-Setup-x64.exe, Lucidra-x64.msix + test cert, portable zip) ·
[Linux x64](https://github.com/AmerAlreyahi/lucidra/actions/runs/48990315658/artifacts/16623951297) (AppImage + tarball) ·
[macOS arm64](https://github.com/AmerAlreyahi/lucidra/actions/runs/48990315658/artifacts/16624195638) (Lucidra.app in a .dmg)
(unsigned test builds, 14-day retention; what to test: `docs/manual-tests/`; Windows results so far: `docs/manual-tests/results-2026-12-12-windows.md`).

> 2026-12-13: file-structure split (ADR 0019, branch `refactor/file-structure`, pure move, ready to merge): tests in sibling `*_tests.rs`, the seven oversized app files and three kit/player files are folders of small parts, 0 app-code files over 1,000 lines, CI `structure` job (size check + duplicate report, warn only). Workspace tests 1,169 passed / 30 ignored / 0 failed (baseline 1,168 + the adapter-probe test), no golden PNG changed. Also merged: `fix/ci-platform-tests` (Windows trim test, macOS cover-fade race). Still open from ADR 0019: kit `testing/gallery.rs` and `testing/shot.rs`, 13 duplicate blocks, narrowing the blanket `pub(super)`.

> 2026-12-13: the Viewer's toolbar is ONE glass pill again (as before `d5e94af`), same face as the title pill, arrows and buttons; goldens regenerated (AC-UXF-9, branch `fix/toolbar-one-pill`).

## ✅ Done

- **Calm hover, no bounce** (branch `claude/calm-hover`, 2026-12-15): `ZETA` = 1 so no animation overshoots; nothing lifts, scales or shrinks on hover or press; a media tile's picture zooms 1.03 inside its still frame with an outline and a play icon. Spec `docs/specs/calm-hover.md`, session `docs/sessions/2026-12-15-calm-hover.md`.

- **Sharp thumbnails in three sizes** (branch `claude/thumb-tiers`, 2026-12-15): 320 / 640 / 1280 px tiers in `thumbs/<size>-v2/`, a tile on screen asks the smallest tier that covers it in device pixels (zoomed-in Timeline, Videos, high-DPI), shows the best smaller tier at once and swaps without a flash; nothing pre-made; trim and Clear cover every tier; the sharp 1280 tile of a 24 MP JPEG +10-60 ms over 320. Spec `docs/specs/thumb-tiers.md`, session `docs/sessions/2026-12-15-thumb-tiers.md`, numbers `docs/perf.md`.

- **Seek previews on the scrubber** (branch `claude/seek-previews`, 2026-12-15): lazy slots every 10 s / 20 s through the shared grab helper (no second decoder), nearest-made fallback, cache `seek-thumbs/` trimmed with the thumbnails, 64-texture LRU; first preview 162 ms on a heavy 1080p film (budget 250). Spec `docs/specs/seek-previews.md`, session `docs/sessions/2026-12-15-seek-previews.md`, numbers `docs/perf.md`.

- **Library search, first slice** (feat/search, 2026-12-13): FTS5 index, query language (types, dates, sizes, ratios, camera, `in:` …), title-bar search with Ctrl+K / Ctrl+F, results page, zero state; first results ≤ 23 ms p95 on 100k items. Session: `docs/sessions/2026-12-13-search.md`.

| What | Where |
|---|---|
| Plan, agent rules (incl. performance-first), ADRs 0001–0005 | `PLAN.md`, `AGENTS.md`, `docs/decisions/` |
| Workspace skeleton, CI on Windows / Ubuntu (latest + 22.04) / macOS, dependency-direction test | `crates/`, `.github/workflows/ci.yml` |
| Repo docs: README, contributing, security, privacy, code of conduct, changelog, architecture, query language | root, `docs/` |
| Tracking: 19 labels, 10 milestones, 51 issues, roadmap mirror | GitHub, `docs/roadmap.md` |
| Design kit ported from OpenCircle (both themes, Arabic RTL, 155 icons, media parts, goldens, design guards) | `crates/lucidra-kit` |
| Design spec, 10 component specs, 6 flows, "no sharp edges" rule | `docs/design/` |
| Kit-rendered screens: 16 Viewer + 19 Player | `design/screens/` |
| Whole-app mockups (canvas): 34 screens, sidebar options, rounded corners | `design/canvas/`, [canvas](https://claude.ai/artifact/WuusPdVmhMhJ97KFsEtHRY) |
| Spike A video (mpv-engine export + own wgpu import): Windows + Ubuntu CI green incl. packaging | `spikes/mpv-iced/` |
| Liquid Glass spike: works on iced/wgpu 27; owner approved (ADR 0008), frost 13, no shadow | `spikes/liquid-glass/` |
| Spike B images (decoder bench), Spike C grid (100k), perf harness, fixture generator | `spikes/images/`, `spikes/grid/`, `scripts/` |
| Design review PR 1 opened | [#50](https://github.com/AmerAlreyahi/lucidra/pull/50) |
| **App shell** ([#51](https://github.com/AmerAlreyahi/lucidra/issues/51)): window, sidebar A (collapsible), navigation + back/forward, Settings dialog with OpenCircle mode + 12 themes, EN/AR live, saved settings, shortcuts; 15.5 MB binary; idle CPU 0 | `crates/lucidra-app`, goldens `crates/lucidra-app/tests/fixtures/`, picture `design/screens/_sheets/shell.png` |

**Owner decisions taken:** app shell approved after a real install test (2026-12-06) · Liquid Glass for media chrome (ADR 0008) · Settings concept 2 (ADR 0007) · SIQE becomes AI-focused · spikes in parallel · staged review · adapted video path (ADR 0002) · sidebar A (ADR 0003) · Sources moved to Settings · Windows MSIX via Store + signed .msix + zip (ADR 0004) · image decoders (ADR 0005) · logo deferred (owner) · accent Iris for now · build order shell → audio → video → viewer → library · performance first · no sharp edges · 12 themes with OpenCircle's mode + per-mode theme logic.

## 🔄 In progress

| What | Status |
|---|---|
| **Audio player** (Phase 2 audio; spec `docs/specs/audio-player.md`, ADR 0010): open files / folders / drops, queue, transport, gapless, ReplayGain, tags + covers, Now playing on Music, docked bar, Settings › Player, memory; libmpv loaded at run time (error card when missing); libmpv in the Windows installers and the macOS .app | review + breaker findings fixed (`docs/reviews/2026-12-06-audio-player.md`: B1, B2, should-fix 1–20, design fidelity, CI); waveform + format line added; **CI green on all OS (run 47671685284)**; next: the owner's run of `docs/manual-tests/audio.md` |
| **Image viewer** (Phase 1 → v0.1; spec `docs/specs/image-viewer.md`, ADR 0011): open (CLI, Open with in Inno + MSIX, Ctrl+O, drop), folder in natural order with ±2 preloaded and cancelled decodes, EXIF preview → screen (libjpeg-turbo DCT) → full, zoom / pan / minimap, rotate / flip, zen, fullscreen, info panel, 11 formats (+ AVIF behind a feature), error card, EN + AR, goldens vs the design renders | review + breaker findings fixed (`docs/reviews/2026-12-06-image-viewer.md`: B1, B2, should-fix 1–11, breaker 1–9, nits; memory budget, bounded reads, SVG / JXL / JPEG / EXIF guards); merged into the branch; **CI green on all OS (run 47671685284)**; known: folder refresh, real-GPU upload burst (manual test 7b); next: the owner's run of `docs/manual-tests/viewer.md`; owner decisions in ADR 0011 §6–7 |
| **Video player** (Phase 2 video; spec `docs/specs/video-player.md`, ADR 0012): open films (CLI, Open with in Inno + MSIX + `.desktop`, Ctrl+O, drop), the Player per the kit renders (controls card, auto-hide 2 s, menus for speed / audio / subtitles, resume card, error card, `?` sheet), seek / frame step / speed / volume, subtitles beside the film and in `Subs/`, dropped `.srt`, resume in `settings.toml`, fullscreen, sleep hold (Windows, macOS), Settings › Player › Hardware decoding; frames through mpv's software renderer on the same runtime-loaded libmpv; `--self-test-video` in every installer smoke | reviewed + broken; every finding fixed with a test (`docs/reviews/2026-12-07-video-player.md`: reopen frame, hands-off resume, hand-over, network beacon, CPU renderer, long menus / subtitle cap, memory 273 → 80 MB after 50 closes, engine pile-up, self-test, FIFO / audio-only, should-fixes, nits); re-review fixes `70fe562`, `4e54a5b`, `4deaeb0`; **CI green on all OS (run 47753424614)**; next: the owner's `docs/manual-tests/video.md` on a real GPU; then the GPU zero-copy PR (ADR 0012 §5) |
| **Library, first slice** (Phase 3; spec `docs/specs/library-1.md` AC-LIB-1…14, ADR 0013): library folders in Settings › Library / the empty Timeline / a dropped folder (no copying); SQLite catalog (rusqlite bundled, WAL, migrations, change log per edit, quick check, kill-safe); parallel indexer (kinds by extension + content, EXIF, MP4 duration, audio tags, blake3 quick id, batched writes, incremental rescan on start + Rescan, offline drives kept and dimmed); Timeline (day sections, justified / square, virtualised 100k, year rail) and Folders (tree, breadcrumb, subfolders, grid); thumbnails visible first on a 3-thread pool, 320 px JPEG cache with LRU cap and Clear; tiles open the Viewer (Timeline order) / Player / music; title-bar indexing line; EN + AR | built on the branch; rusqlite 0.41 + MSRV 1.89 (owner OK); review + breaker "fix first" → all 19 findings and the Windows CI failure fixed with tests (`docs/reviews/2026-12-07-library-1.md`); perf in `docs/perf.md` "Library — first slice"; next: push + CI on all OS, re-check, the owner's `docs/manual-tests/library.md` |
| **Single instance + media folders + Videos / Music pages** (owner-approved 2026-12-12; ADR 0015, specs `docs/specs/single-instance.md` AC-SI-1…10, `docs/specs/media-folders.md` AC-MF-1…3, AC-VM-1…5): a second launch hands its paths to the running Lucidra and exits without a window; the empty states offer the OS's Pictures / Videos / Music folders; Videos by day; Music with All songs + Recently played | merged; **reviewed, broken, every finding fixed with a test, re-reviewed** (`docs/reviews/2026-12-12-single-instance-media-folders.md`; Windows pipe squatting blocker fixed: next instance before hand-off, `SECURITY_IDENTIFICATION`, server owner checked); songs sort 100k ≈ 500 → 60 ms; owner's-PC manual run passed (`docs/manual-tests/results-2026-12-12-windows.md`); next: CI green on the head, re-review low items |
| **Windows start-up and RAM on a real GPU** (owner's RTX 3090, 2026-12-12) | first real numbers ~600 ms / 177 MB (both DX12 + Vulkan loaded); now one API, **DX12 default (owner)**: ~514 ms / 120 MB; Vulkan 383 ms / 152 MB; CPU renderer 55 ms / 31 MB; the rest is iced_wgpu's eager engine + the driver (`docs/perf.md`) |
| **OLED mode** (fourth mode, owner 2026-12-12/13; spec `docs/specs/oled-mode.md` AC-OLED-1…8, branch `feat/oled-mode`): pure black everywhere, white accent, no outline, Smoked glass by default; built, reviewed + broken (`docs/reviews/2026-12-13-oled-mode.md`), every finding fixed with a test; waits for the merge and the owner's real-GPU look | `crates/lucidra-kit/src/oled.rs`, `docs/sessions/2026-12-13-oled-mode.md` |
| **Theme crossfade** (owner 2026-12-13, picked from a live demo; spec `docs/specs/theme-crossfade.md` AC-TCF-1…7, branch `feat/theme-crossfade`): a change of theme, mode or language fades the old frame (a one-time screenshot, cut into strips so iced draws it in its first frame; the old look is held until it lands) out over the new UI in 250 ms; replaces the flat-colour veil; reduced motion and the CPU renderer are instant; a new interface size is instant (the screenshot would be at the new scale); built with tests per AC and mid-fade goldens (Daylight → Sapphire, LTR + RTL); waits for review and the owner's real-GPU look | `crates/lucidra-app/src/look_fade.rs`, `docs/sessions/2026-12-13-theme-crossfade.md`, `docs/perf.md` "Theme crossfade" |
| **Timeline zoom** (owner 2026-12-13; spec `docs/specs/timeline-zoom.md` AC-TZ-1…8, branch `feat/timeline-zoom`): Ctrl + wheel / Windows touchpad pinch / Ctrl `+` `-` `0`, six levels Large · Medium · Small · Tiny · Months · Years, anchored glide, remembered per page, Density left unused; macOS and Linux pinch gestures are not delivered by iced / winit (Ctrl + scroll works) | built; goldens 36 (3 themes x LTR/RTL x 6 levels); perf in `docs/perf.md` "Timeline zoom"; waits for review, CI on all OS and the owner's real-touchpad run; differences from the design are listed in the spec; `docs/sessions/2026-12-13-timeline-zoom.md` |
| **Video frame thumbnails** (owner 2026-12-13; spec `docs/specs/video-thumbnails.md` AC-VT-1…6, branch `feat/video-thumbnails`): every film tile in the Timeline / Videos / Folders shows a frame (10 %, then 25 % / 50 % if nearly black) made by a headless, reused libmpv handle in a helper process (`--grab-helper`, ADR 0018: libmpv never loads into the app; three children, 5 s timeout, killed on a hang, cancelled on scroll), always decoded in software, cached like a photo; no libmpv: the placeholder stays, silently; hostile films (0-byte, truncated, audio-only, noise, 10 hours, 8K, deleted mid-grab) never hang | built; tests per AC (skip visibly without libmpv, fail under `LUCIDRA_REQUIRE_MPV=1`); goldens 6 (Daylight, Sapphire, OLED x LTR, RTL); perf in `docs/perf.md` "Video thumbnails"; review round 1 fixed (13 items, `docs/sessions/2026-12-13-video-thumbnails.md`), the plumbing shared with RAW in `lucidra-core::helper`; waits for push + CI (first run of the helper on Windows and macOS), review round 2, the owner's real-GPU look |
| **Move to Trash with Undo, and rename** (owner 2026-12-14; spec `docs/specs/trash-rename.md` AC-TR-1…5, branch `feat/trash-rename`): Del / the toolbar button / the menu send the shown photo to the OS trash (the `trash` crate, MIT, no `remove_file` anywhere in the feature, a test greps for it), the Viewer steps on, "Moved to trash · Undo" for 8 s (Ctrl+Z; Undo restores the whole run of trashes the toast counts, newest first); F2 renames in place on a field in the title pill, stem selected, names an OS refuses (Windows forbidden characters / reserved names / trailing dot, > 255 bytes, empty, control and bidi-override characters, an existing name) are refused with a line in EN and AR; the catalog follows at once (patched copy) and the root is rescanned | built; tests per AC (real-file trash round trip skips visibly without an OS trash, fails under `LUCIDRA_REQUIRE_TRASH=1`); goldens 24 (trash-undo, rename, rename-refused, 3-count; Daylight, Sapphire, OLED x LTR, RTL); macOS Undo is a `~/.Trash` heuristic (the crate cannot list the trash there), untested; waits for review, CI on all OS and the owner's look; `docs/sessions/2026-12-14-trash-rename.md` |
| **Song covers** (owner 2026-12-13, "no audio thumbnail"; spec `docs/specs/song-covers.md` AC-SC-1…6, branch `feat/song-covers`): All songs rows show covers through the library thumbnail pipeline (only rows on screen asked, stale asks cancelled, fade in); a folder picture (`cover` / `folder` / `front` / `album` / `albumart` / `albumartsmall`, jpg png webp, any case) is the fallback, one directory read per folder; one shared lookup (`covers.rs`) for Recently played, All songs, the stage, the mini player and the queue | built; 10k songs: frame 0.38–0.49 ms with covers (0.40–0.56 before), 500 reads for 500 folders; goldens 6 (Daylight, Sapphire, OLED x LTR, RTL); `docs/perf.md` "Song covers"; waits for review and the owner's real-library look; `docs/sessions/2026-12-13-song-covers.md` |
| **Timeline last-row fill** (owner 2026-12-13, "Timeline zoom look: as recommended"; AC-TZ-9, same branch): at Small and Tiny a day's short last row fills the width when its tiles stay within 1.5x of the target height, else it stays as is | built; Tiny goldens regenerated (6), Small unchanged (its short rows would exceed 1.5x); spec `docs/specs/timeline-zoom.md` |
| **Set as wallpaper** (owner 2026-12-15; spec `docs/specs/wallpaper.md` AC-WP-1…5, branch `claude/wallpaper`): the Viewer's right-click menu has Set as wallpaper > This screen / All screens (EN + AR); Lucidra writes a wallpaper copy (upright, sRGB, cut to the screen, q92 JPEG) into `<data>/wallpapers/` and points the OS at it, the photo is never touched; Windows `IDesktopWallpaper`, macOS `NSWorkspace`, Linux per desktop (GNOME / Cinnamon / MATE gsettings, KDE, XFCE, Sway, Hyprland, else "Your desktop isn't supported yet"); every OS call on a worker thread behind a trait with a fake (CI never changes a real wallpaper); the 8 s Undo note puts the previous picture back when the OS says what it was | built; tests per AC; goldens 6 (the menu with the submenu open: Daylight, Sapphire, OLED x LTR, RTL) + the photo menu's 4 regenerated; waits for CI on all OS, review, and the owner's Windows 11 run (`docs/sessions/2026-12-15-wallpaper.md`) |
| **Viewer slideshow** (Phase 1; spec `docs/specs/slideshow.md` AC-SS-1…7, branch `feat/slideshow`): toolbar `Icon::Presentation` + F5 start/stop, Esc/click/Stop/close end, fullscreen save/restore, floating control bar (pause/play, prev/next, 2/3/5/10/20 s interval, shuffle, stop) with idle auto-hide, live-slot `Thumb → Preview → Screen` refinement + `Crossfade` (250 ms, Fade/None, reduced motion instant), wait-for-decode, ±2 preload in slideshow order, reference-counted `Awake` sleep hold, one-shot `motion::once` timer (inferred ~0% idle CPU between steps), error skip + stop on all-failed, Settings › Viewer rows, `?` shortcuts, EN + AR | built + review rounds 1 & 2 fixed; goldens 10 new + affected Viewer/Settings/glass-styles updated; `docs/sessions/2026-12-13-slideshow.md`; waits for merge and real-GPU check |
| **Video A-B loop and loop modes** (Phase 2 video; spec `docs/specs/ab-loop.md` AC-AB-1…5, branch `feat/ab-loop`): `B` cycle (A → B with swap/min-span 0.1 s/EOF margin 0.1 s → clear), `Shift+L` loop-file (owner approved 2026-12-14), mpv `ab-loop-a`/`ab-loop-b`/`loop-file` via existing `Client` helpers, scrubber A-only + A-B span marks, shared `chip::ab_chip` in controls card + floating player, Speed/More menu rows, `?` shortcuts, EN + AR, clean resets on open/close/error | built + review fixes 1–8 done (`docs/sessions/2026-12-14-ab-loop.md`); 18 new + 12 updated goldens (Daylight/Sapphire/OLED × LTR/RTL); waits for merge and Linux CI real-mpv run |
| **Floating player** (owner decision B + the full-window change, 2026-12-07; spec `docs/specs/floating-player.md` AC-FP-1…11): one current media; a glass pill (song) / picture card (film) at the content card's bottom corner instead of the docked bar, drag between the two bottom corners (remembered), × stops with a 4 s Resume toast, grid bottom padding; expanded views take the whole window like the Viewer (song: art + floating song controls card; film: the Player + Up next · ⌄ · ×) with the floating Up next / Info panel (remembered, Esc order); PANEL entrances; EN + AR, RTL | built on `claude/floating-player` (not pushed); goldens + tests per AC; perf in `docs/perf.md` "Floating player"; next: review + breaker, CI on all OS, the owner's real-GPU run; owner questions in the spec (restored paused queue, Music page) |
| **Real install + own title bar** (owner's Windows test: console window, window off-screen, bright OS bar): no console, window clamped onto a screen, custom 48 px title bar with snap layouts (ADR 0009), Inno Setup exe + test-signed MSIX + AppImage + dmg (ADR 0004 amendment) | committed on the branch; needs CI green on all three OS and the owner's Windows 11 / Ubuntu run of `docs/manual-tests/shell.md` (snap flyout, drag, resize, installers) |
| **Settings layout** (ADR 0007, concept 2 chosen): implementing in the app | `crates/lucidra-app/src/view/settings.rs` |
| **Pro SDLC** (owner's SDLC Kit adopted; CI: `deny`, `msrv`, `typos`, installable `app-build` on every push) | `AGENTS.md` "Pro SDLC for every worker", `.github/workflows/ci.yml`, `deny.toml`, `_typos.toml`, `docs/roadmap.json` |
| **SIQE refocus plan** (AI engine for Lucidra; trim duplicated features; integration contract) | being written in the SIQE repo + `docs/integrations/siqe.md` |

## ⏳ Waiting on the owner

| What | Note |
|---|---|
| Merge PR #50 (design + spikes) | then the shell gets its own PR |
| Create the "Lucidra Roadmap" board, pin #32 | steps in `docs/roadmap.md` |
| Apply repo settings | `docs/repo-settings.md` |
| Run the spikes' manual tests on Windows 11 / Ubuntu | `spikes/*/MANUAL_TEST.md` |
| Logo | owner makes it |
| Approve `docs/roadmap.json` (release-level roadmap, draft) | kit question Q-01 inside it |
| SDLC Kit rule GIT-01 (no AI attribution) vs this environment's required `Co-Authored-By` trailers | kit hooks left off until you decide (Q-02); details in `AGENTS.md` "Kit adoption" |
| Milestone numbers vs build order (player before viewer) | Q-03 in `docs/roadmap.json` |
| Audio: libmpv loaded at run time (amends how ADR 0002 links it) | ADR 0010 §2 — keeps Lucidra starting without libmpv; the video PR must reconcile `mpv-engine` |
| Audio: Linux AppImage without libmpv for now (system `libmpv2`) | ADR 0010 §8 — bundling Ubuntu's mpv measured 7.7 → 101 MB; options (a) system, (b) bundle anyway, (c) lean decode-only build |
| Viewer: no tiles yet (full level capped at 8192 px); ICC → sRGB done (branch claude/icc, ADR 0021) | ADR 0011 §6, 0021 |
| Viewer: toolbar actions of later PRs (favourite, compare, slideshow, trash, more) dimmed in place, or hidden? | spec "Differences from the designs" |
| Viewer: binary +5.74 MB (17.5 → 23.3 MB, over the +2 MB flag): JPEG XL ~1.6 MB, SVG ~1.0 MB, codecs ~0.8 MB, libjpeg-turbo ~0.4 MB — accept, or put JXL / SVG behind features? | `docs/perf.md` "Image viewer" |
| Viewer: AVIF ships only once dav1d is bundled (a system libdav1d would tie the binary to one distro) | spec out-of-scope 1 |
| Video: ship the software render path first, GPU zero-copy next PR (port `mpv-engine`'s `export` onto the runtime FFI) | ADR 0012 §5 — options (a) port (recommended), (b) upstream `dlopen`, (c) fork `rsmpv-sys` |
| Video: differences from the design renders (dimmed previous / next / PiP and Delay / Size, no chapter segments, no seek thumbnails, endonym track labels, narrow at 760 px, no fades) | spec "Differences from the designs" |
| Video: binary size delta | `docs/perf.md` "Video player" |
| Video (review fixes): long menus scroll, CPU renderer at ~12 fps, Retry stays Quiet, wheel up = forward, a mixed Ctrl+O pick opens the film alone, subtitle auto-load capped at 32 / 16 MB; `.ts` stays in Open with (a TypeScript file shows the error card); four malloc arenas on Linux | spec differences 17–22, `docs/perf.md` "Video player — review fixes" |
| Library: quick id reads 3 × 1 MiB of every big file (822 files/s warm for 6 MB photos, under the 2,000 files/s budget) | ADR 0013 §3 — 64 KiB chunks recommended |
| Library: differences from the canvas boards (search in the title bar, chips, no place names, video placeholder tiles, rail click only, Folders grid only, Settings layout, kit empty state, no onboarding wizard) | spec "Differences from the designs" 1–13 |
| Two-monitor test | needs a second screen attached to the PC |
| Optional: a stable MSIX test certificate, so test MSIX builds are trusted once | repository secrets `MSIX_TEST_PFX` + `MSIX_TEST_PFX_PASSWORD`; PowerShell snippet in ADR 0004 |

## 📦 How to install a test build

Every push and PR builds the app on Windows, Linux and macOS (CI job `app-build`, unsigned, kept 14 days):

1. GitHub → **Actions** → workflow **CI** → the latest run on the branch (e.g. `claude/sleepy-cannon-e4uhiu`;
   a green check means the gate passed too).
2. Scroll to **Artifacts** and download yours (needs a GitHub login):
   - `lucidra-windows-x64` → unzip → double-click **`Lucidra-Setup-x64.exe`** (per user, no admin;
     SmartScreen: *More info* → *Run anyway*). Also inside: `Lucidra-x64.msix` (release-format preview:
     run `Install-Lucidra-MSIX.ps1` once to trust its test certificate) and the portable zip.
   - `lucidra-linux-x64` → unzip → make **`lucidra-x86_64.AppImage`** executable and double-click it
     (Ubuntu 22.04+ / glibc 2.35+, Vulkan or OpenGL drivers; libs listed in `README-run.txt`); the
     tarball is there too.
   - `lucidra-macos-arm64` (Apple silicon) → unzip → open **`Lucidra-macos-arm64.dmg`** → drag Lucidra to
     Applications; first time: System Settings → Privacy & Security → *Open Anyway*.
3. Each archive has `README-run.txt` with the commit it was built from. What to try: `docs/manual-tests/`.

## ⏭ Next (in order)

1. Shell done — owner's real-machine test (`docs/manual-tests/shell.md`); idle RAM on a real GPU vs the 80 MB budget.
2. Apply the chosen Settings concept to the canvas and the shell.
3. **Audio player** — built (in review). Next PR: media keys + OS now playing (`souvlaki`), then the mini-player window.
4. **Image viewer** — built (in review). **HEIC through the OS decoder** (spec HC, ADR 0020): built on `claude/heic`, CI running; the HEIF thumbnail as first frame is open. Next PRs: AVIF bundled, RAW, ICC → sRGB, animation, tiles > 64 MP, then compare / slideshow / trash with Undo.
5. **Video player** — built (SW render path). Next: review + breaker, CI, owner's real-GPU run; then GPU zero-copy (ADR 0012 §5), seek thumbnails + chapters, A-B loop, playlist, mini player.
6. Library, one feature at a time, each measured and tested — **first slice built** (roots, catalog, indexer, thumbnails, Timeline, Folders); next slices in the spec's out-of-scope order (albums / favorites / trash, search, Music and Videos views, watcher, video frames).

## Known gaps

- Older contrast gaps (theme break, `docs/reviews/2026-12-12-themes-cleanup.md` "Break"): `text_muted` < 4.5:1 on 8 of 9 themes; Sandstone accent < 3:1; smaller `text_sub` / accent gaps on Graphite, Rose, Daylight, Sapphire, Emerald. Needs an accessibility pass.

- Kit-rendered screens still have square photo corners (fix after the shell lands).
- Mirror the libmpv build before Phase 2 video (the Windows checksum is pinned).
- Audio: CPU while playing with Now playing visible is 6.3 % of a core on lavapipe (≈1 redraw/s on a CPU renderer; was 16.6 % at 4 Hz); needs a real-GPU number (owner, `docs/perf.md`).
- Player with Up next (owner, 2026-12-15, `docs/design/owner-decisions-2026-12-07.md` "Video Up next"): the bar never moves (done); the panel stops above it where they would overlap (done, wide and medium). **Open:** under 800 px the list should become a sheet above the bar and volume / speed / subtitles move into ⋯ (`ponytail:` in `view/video.rs` `panel_bottom`); the panel's new look (option A) is a separate task.
