# Next session

_Read with `AGENTS.md` and `PLAN.md`. Live status: `docs/STATUS.md` (read it first). Last session logs:
`docs/sessions/2026-12-06-*.md`._

## For the local orchestrator (owner's PC) — read first

- **The work is on branch `claude/sleepy-cannon-e4uhiu`, not on `main`.** Clone the repo, check out
  that branch and work from it. Only the owner merges into `main` (through PR #50 on GitHub, or a
  new PR); never push to `main`, never force-push (AGENTS.md).
- The test build is installed on the owner's PC (owner OK, 2026-12-12); start by reading `AGENTS.md`, `PLAN.md`, this file,
  `docs/STATUS.md` and `docs/design/owner-decisions-2026-12-07.md` (every decision since 2026-12-07).
- Rules that bind you: at most **2 workers** at a time; pro SDLC per feature (spec → build → review
  → break → CI → installer); drop an installable build to the owner whenever something is testable;
  performance first; check every screen at a narrow/tall window too.

## End of 2026-12-16 — READ THIS FIRST

- **`main` holds everything** (`1189edc0`): PR #50 (all the work so far), #54 (Store and README
  screenshots, `packaging/store/`), #55 (Search window thumbnails and tile-sized Recently played
  covers; checked on the real app, `docs/manual-tests/results-2026-12-16-pr55/`), #61 (roadmap
  renumbered) and #62 (CI: one run per branch). From now on: one feature per PR from a fresh branch
  off `main`.
- **Owner decision: v0.1.0 is the first public release** (PLAN.md §15.2, roadmap D-10). It holds
  the viewer, player and library plus Immich, Navidrome / OpenSubsonic, Jellyfin and the extension
  host with SIQE. Nothing is published (Store, GitHub release) before all of that is in. GitHub
  milestones are renumbered: v0.1.0, v0.2 Organise, v0.3 Hub, v1.0. The 1.0.0 steps in
  `docs/release/publishing-handover.md` are superseded; the Store keeps the `X+1` mapping.
- **macOS CI:** the cancelled macOS jobs never got a runner (GitHub: "not acquired by Runner ...
  after multiple attempts"; macOS arm64 capacity is short). #62 removes our duplicate runs per
  push. On a PR, the cancelled duplicate push run's jobs show as failed; check the PR run itself.
  If macOS still starves, run only the gate on PRs and build the macOS app on `main`.
- **Open:** 5 Dependabot PRs (#56 to #60; their failures may be the same macOS starvation; not
  checked). Rename B; repo metadata (description, website, topics, social preview); the docs
  rebrand (README status line and links, CHANGELOG, CONTRIBUTING, SECURITY, CODE_OF_CONDUCT,
  issue templates); roadmap item statuses are not re-audited (many built features still say
  todo).
- **Next for v0.1.0:** the sources (PLAN.md Phase 5, issue #46) and the extension host with SIQE
  (Phase 6, issue #47, `docs/integrations/siqe.md`).
- **Demo library** for screenshots and manual checks: `C:\Users\amerz\NyraDemo` (`start.ps1
  [-Exe path]`, `shot.ps1 -Out x.png [-Size 1920x1080]`; the demo profile is now English and opens
  on Music). Automated clicks stopped reaching windows there late in the day (keys worked); probably
  something on the desktop, not Nyra.

## Screenshots, 2026-12-16 (PR #54, merged)

- **Done:** 20 real screenshots of the installed Windows build (1920×1080, just the app window:
  13 dark, 4 light, 3 Arabic) are in `packaging/store/screenshots/`, and six are in the README.
  `packaging/store/README.md` lists every shot, a suggested set of 10 for the Store, and how they
  were taken. Nothing in them is copyrighted: CC0 photos from Commons (`photo-sources.tsv`), and
  original music, covers and videos.
- **Demo library:** on the owner's PC in `C:\Users\amerz\NyraDemo` (`start.ps1` runs Nyra on its own
  profile; `shot.ps1 -Out x.png -Size 1920x1080` captures the window with PrintWindow). Use it to
  retake the shots after UI changes.
- **Verified:** each shot looked at by eye. CI's typos job not yet run (`typos` isn't installed
  locally); the photo list is excluded in `_typos.toml`.
- **App issues found:** (1) and (2), blank Search thumbnails and the blurry Recently played cover,
  are fixed in PR #55. (3) Probably not Nyra: late in the session automated clicks stopped
  reaching the window in both builds, in English and Arabic, while keys and the taskbar worked. That
  looks like an invisible window on the desktop covering it; check by hand anyway.
- **Not done:** Arabic Music and song-view shots; the Songs list view; the README status line
  ("pre-alpha, nothing to install") is left for the release pass.
- **Owner:** pick the Store's 10.

## Handover, 2026-12-16 end of day (local lead) — READ THIS FIRST

**Read `docs/release/publishing-handover.md` first**: the owner renames the repo, merges into `main`,
then the publishing session starts from that file. Integration head `339c77d9` (+ docs), CI run
49747764570 all green, installed on the owner's PC. Merged today after Rename A: logo
over the sidebar icons, the film card's × only from its corner (keyboard hold now per card), the
About glow (one dithered texture, 6.5 %), "Solution Architect" (chip keeps its old width), the wide
song view (cover + Up next centred, second press closes, same cover height), the page behind
Settings/Search visible and blurred (the veil was an opaque glass face; dim 35 %), 8 more languages
in a dropdown on Settings › General (Inter with Latin Extended-A), translations in `docs/translations/`.

## Handover, 2026-12-16 morning (local lead) — history

**Integration `claude/sleepy-cannon-e4uhiu`, head 6305f149 (Rename A merged), pushed; CI run 49701022535 on it.**
Everything from 2026-12-15 is merged (search A2, Ctrl+wheel zoom + transparent images, viewer pointer, media keys,
background music + tray) and Rename A on top. The same tree passed CI as run 49691310585 (11/11 green; the Windows
`ac_ex_1` exit-fade test failed once and passed on re-run: known flake).

**Owner's PC:** the Nyra release candidate (run 49691310585, `Nyra-Setup-x64.exe`) is installed over Lucidra.
Verified by the lead: `Programs\Nyra\nyra.exe` present, `Programs\Lucidra` and the Lucidra shortcut gone, Start menu
`Nyra.lnk`; first start moved `%LOCALAPPDATA%\lucidra` and `%APPDATA%\lucidra` to `...\nyra` (library.db kept), Nyra
running. Stale `lucidra-*.lock` files remain in the data folder (harmless; old instance locks).

**Waiting on the owner:** his run of the upgrade test (tray tooltip, media overlay says Nyra, Open with, Arabic نيرا,
uninstall), feedback on the full test build (tray icon first real test); answers on liked songs, Timeline
All/Photos/Videos chips, start page default, installer wizard images, transparent app icon.

**Next:** publishing session (separate): trademark check, Rename B (crates, repo; owner OK first), MSIX per
`docs/release/ms-store.md`, Store submission (owner). Later list: GPU video path, PiP, drag & drop, film title clean-up,
feature tips, smart albums, Organise page (v0.2), flaky macOS animated + exit_fade tests, **multi-select in the library** (owner 2026-12-16, after v1.0: select many and act on them, like Immich / iOS Photos; issue #53).

## Rename A: Lucidra → Nyra (branch `claude/rename-nyra-a`, 2026-12-16)

Everything the user sees now says Nyra (Arabic نيرا): strings, window/tray/OS media names, `nyra.exe`, installers
(`Nyra-Setup-x64.exe`, same Inno AppId so it upgrades Lucidra in place), CI artifacts `nyra-windows-x64`,
`nyra-linux-x64`, `nyra-macos-arm64`. On first start `…/lucidra` config, data and cache folders are renamed to
`…/nyra` (`lucidra-core::migrate`). Crates, `lucidra_*` identifiers, `LUCIDRA_*` env vars and the repo are **Rename B**
(owner OK first). Details and the changed/kept table: `docs/sessions/2026-12-16-rename-nyra-a.md`.
Download name for install commands is now `nyra-windows-x64` (artifact) → `Nyra-Setup-x64.exe`.

## Handover, 2026-12-15 evening (local lead) — history

**Integration `claude/sleepy-cannon-e4uhiu`, head 52b09490 or later, pushed.** CI on GitHub was heavily queued tonight.

**Merged:** About B1·2 + ⋯ on the wide Player bar + Up next in shuffle order (4ae49328); the fade root fix
(`fade::first_half/second_half`: never two full layers at once) + Settings blurred backdrop + icon-cache refresh (bb2a64bc);
sidebar G2 (d23d9f89); owner fixes: Recently played frozen per visit, centred title-bar search, one-click dropdowns
(`popover::catch`), floating video card (drag anywhere / click opens / ✕ on hover / film-shaped), song view M1+M2 without
the tab pill, Songs header B, Music page without its own search + Size slider (870781f2); the window icon (1a3cf212).
On the owner's PC: run 49602365457 (fade fix + full-window icon).

**Branches waiting to merge (each worker merges the latest integration itself, then CI):**
- `claude/zoom-keys-about-links`: Ctrl+wheel zoom (Z removed; Ctrl+Shift+wheel = 1 s seek), Licence/Credits open GitHub
  (new CREDITS.md), transparent images = soft accent glow over the whole window + "Transparent" tag in the name pill
  (Tag A), one shared `glow` module. Worker merging integration in.
- `claude/search-a2`: centred search window, the title-bar field is the only field, blurred backdrop reused. Worker merging.
- `claude/media-keys-windows`: CRITICAL. SMTC panel buttons work; hardware media keys don't (winit eats VK_MEDIA_* when
  Lucidra is focused). Fix: one shared media-command function for named keys + WM_APPCOMMAND + SMTC, no double fire.
- `claude/viewer-pointer`: any pointer move ends zen and shows pointer + controls (shared `motion::woke`); CI 49638746292.

**Decided today (all in docs/design/owner-decisions-2026-12-07.md):** About B1·2; Songs header B; song view M1+M2 (no tab
pill); sidebar G2 with a "Collapse" row; search A2; transparent images (no checker, soft glow, Tag A); zoom Ctrl+wheel, no
Z; the Viewer's window ✕ stays "close the app"; **the app is renamed Nyra** (Store-reserved: `docs/release/ms-store.md`).

**Next, in order:** merge the four branches → one test build on the owner's PC → **rename A** (everything the user sees
becomes Nyra / نيرا, app ID, settings+library folders with automatic migration) → release candidate → publishing session:
trademark check (Jordan/EU/US, software) → **rename B** (crates `lucidra-*`, repo; ask the owner first) → MSIX per
`docs/release/ms-store.md` (version 0.1.0 → 1.1.0.0; wallpaper copy must live where Windows can see it).

**Waiting on the owner:** liked songs (♥ for songs) yes/no; All·Photos·Videos chips on the Timeline yes/no; start page
default; installer wizard images.

## Handover, 2026-12-15 (local lead, earlier) — history

**Integration branch `claude/sleepy-cannon-e4uhiu`, head a82378f or later, pushed.** Workers: up to 2 Claude + 2 Antigravity
(owner). Antigravity runs via its CLI (`scripts/agents/ag-nudge.sh`, an hourly session cron; it dies on restart: recreate it).

**On the owner's PC (installed from CI):** everything up to the wallpaper merge (run 49420856789): HEIC (OS decoders,
embedded thumbnail first, ICC), ICC colour profiles, A-B loop, slideshow, search, trash/Undo, rename, RAW, video and song
thumbnails, OLED, timeline zoom, the Smart albums group hidden (owner: smart albums after v0.1.0), set as wallpaper.
**Waiting on the owner:** the Windows 11 wallpaper test script (`docs/sessions/2026-12-15-wallpaper.md`); whether to also
hide the other placeholder sidebar rows (Albums, Favorites, Duplicates, Wallpapers, Storage); OK on the four wallpaper
choices (cover the screen, keep recent copies, Linux one picture for both scopes, right-click menu only).

**Merged this stretch:** HEIC (0eb20d4), wallpaper (19501a4) and its follow-up with a streaming Lanczos-3
(`image/resample.rs`, a82378f), the grab-deadline fix (c61b3eb: a grab past its deadline was reported Ok), the colour
LRU test flake (05fedb1: moxcms stamps the time into encoded profiles).

**In progress (Antigravity):**
- Animated images, `feat/animated` (pushed as `claude/animated`), worktree `.claude/worktrees/ag-animated`: round-4
  findings in `BRIEF-ANIMATED-FINDINGS-4.md` (CI red on clippy/typos; flip/resize/rename re-decode pauses playback).
  Reviewer probes live in the scratchpad; re-review with the same checks when it reports done.
- Media keys, `feat/media-keys` (pushed as `claude/media-keys`), worktree `.claude/worktrees/ag-mediakeys`: round-2
  findings in `BRIEF-MEDIAKEYS-FINDINGS-2.md` (Windows clippy, NUL in tags kills MPRIS, bus-name replacement, Seeked
  signal, connect the D-Bus socket with std so zbus spawns no `blocking` thread).

**Follow-ups noted (Low, not started):** wallpaper: KDE/XFCE/Sway/Hyprland `in_use` should say unknown, reader join on
success, per-row allocations in `resample.rs`, one reducer engine shared by `shrink`/`reduce`/cover.rs, resample thread
cap; A-B loop replay logic copied in video/step.rs vs engine.rs; RAW previews not ICC-converted.

**Next (v0.1.0, about 75 %):** video seek previews, playlist, organise page, logo (owner), release check.

## Handover, end of 2026-12-13 (local lead) (history)

- **Animated GIF / WebP / APNG in the Viewer (branch `feat/animated`, merged with `claude/sleepy-cannon-e4uhiu`, review rounds 1–3 complete, ready for final sign-off/merge):** see `docs/sessions/2026-12-14-animated.md`.
- **Library search (branch `feat/search`, built and reviewed, not merged):** see `docs/sessions/2026-12-13-search.md` (differences from the design, review fixes); owner to try it in a real window (typing, Ctrl+K, Esc).

**Branch `claude/sleepy-cannon-e4uhiu`, head pushed (bf9a511 or later).** Owner stopped the session near the usage limit.

**On the owner's PC (installed, CI green):** OLED mode; viewer toolbar back to one glass pill; glass keeps its backdrop after a flip; first photo opens on the grid thumbnail (glass pipeline warmed while idle); theme change crossfade; timeline zoom (Ctrl+wheel / Ctrl +/-/0, Large…Years).

**Merged and pushed, NOT yet on the PC (CI was red only on test issues; fixes pushed, CI running at handover):**
- RAW photos with crash-safe helper processes (ADR 0017), three review rounds.
- Sidebar rows don't move on hover (owner; `Look::STILL`).
- Song covers in All songs + folder art (SC) and the zoom's last-row fill (AC-TZ-9).
- Video frame thumbnails through the shared helper (VT, ADR 0018); process plumbing now in `lucidra-core::helper`, build id in the new crate `lucidra-build-id`.
- Last CI fixes: Windows test-build lint (55b8227); macOS RAW tests (bf9a511: the timeout test restores its env vars; macOS has no hard memory cap for the helper, marked `ponytail:`).
- **CI at handover (runs 49108820722 / 49108827692) was still red on two platform test failures** (the RAW tests are fixed): Windows `lucidra-library` `thumbs_film_tests::review_the_trim_removes_stale_frame_files_but_not_a_running_grabs` (thumbs_film_tests.rs:124, likely Windows file times or a file kept open) and macOS `lucidra-app` `library::songs::tests::ac_sc_1_a_cover_arrives_as_a_row_texture_that_fades_in_and_ac_sc_3_none_is_final` (songs_tests.rs:170, likely timing). Read `gh run view <id> --log-failed`, fix with rust-debugging, push, re-check.
- **Next step 1:** check CI on the head (`gh run list -R AmerAlreyahi/lucidra -b claude/sleepy-cannon-e4uhiu -L 2`). If green: install on the PC (download `nyra-windows-x64` (renamed from `lucidra-windows-x64` by Rename A), silent install, see AGENTS/STATUS) and tell the owner. If red: read `gh run view <id> --log-failed`.

**File-structure split: done on branch `refactor/file-structure` (pushed, 14 commits from 19bfaa0, ADR 0019; worktree `.claude/worktrees/agent-a464781909137ed29`).** app.rs 5141 → 418 lines (largest part 729), viewer/video/player/library/settings all split into folders; 0 app files over 1,000 lines; tests moved to `*_tests.rs`; one shared `jobs::blocking`; a warn-only CI `structure` job (file size + duplicate report, 13 duplicate blocks listed in the ADR). Owed before merge: one full `cargo test --workspace --no-fail-fast` (expect 1,168 passed, 30 ignored; compare names with the baseline), cold start + 100k grid perf before/after, `git diff --stat 19bfaa0.. -- '*.png'` empty, review (pure move), then merge the newer integration commits into it, CI. Details: `docs/sessions/2026-12-13-file-structure.md` Handover.
**(was) In progress:** the file-structure split (owner rule, pure move; ADR 0019, branch `refactor/file-structure` in a worker worktree under `.claude/worktrees/`). The worker was told to stop at a green commit and write a Handover in its session note. **Next step 2:** read that handover, continue the plan, then review (pure move: identical tests and goldens), merge, CI.

**Known gaps (ponytail):** macOS RAW helper has no hard memory cap (add a footprint watchdog); the video Player still uses `trim_heap` (glibc only); macOS pinch zoom waits on iced; the flip-glass test is skipped on macOS CI (task chip offered to the owner).

**Owner decisions this session** are all in `docs/design/owner-decisions-2026-12-07.md` (OLED B, RAW helper, file structure, kit issues, RAW thumbnails yes, toolbar one pill, crossfade, full zoom, measure grid glass on the real GPU, zoom look as recommended, sidebar no movement).

**Waiting on the owner:** a real-GPU run for (a) the mini player glass over the grid, (b) the first-open trace (`LUCIDRA_TRACE_OPEN=1`), (c) the crossfade GPU test; the logo; Antigravity needs its app opened once on Windows to restart its service (died in the disk-full crash).

**Housekeeping:** remove merged worktrees and their `target-*` dirs after each merge (they filled the disk once).

**Next after that (v0.1.0, about 58 %):** HEIC/AVIF, search, slideshow, trash + Undo, ICC, animated images, player extras (media keys, A-B loop, seek previews), organise, branding, release check.

- **Viewer slideshow (`feat/slideshow`, spec `docs/specs/slideshow.md`):** built with goldens and review round 1 fixes (items 1–11) complete; ready for re-review, breaker, and merge (`docs/sessions/2026-12-13-slideshow.md`).
- **Video A-B loop and loop modes (`feat/ab-loop`, spec `docs/specs/ab-loop.md`):** built with goldens and review round 1 fixes (items 1–8) complete; ready for re-review, merge, and Linux CI real-mpv run (`docs/sessions/2026-12-14-ab-loop.md`).
- **Media keys and OS now-playing panel (`feat/media-keys`, spec `docs/specs/media-keys.md`):** built + review rounds 1 & 2 fixed (native `zbus` MPRIS over `std` `UnixStream` with 0 wake-ups across all threads, +519 KB Linux release delta, Windows + macOS `clippy -D warnings` green, Settings › Player goldens updated); ready for final review, merge, and CI on all OS (`docs/sessions/2026-12-15-media-keys.md`).

## State on 2026-12-13, local lead (earlier in the day; history)

- **Video frame thumbnails** are built on branch `feat/video-thumbnails` (not pushed; spec `docs/specs/video-thumbnails.md`, notes `docs/sessions/2026-12-13-video-thumbnails.md`): review round 1 fixed (grabs always decode in software; frame files cleaned and private; stuck work retried; failed films remembered; the grab runs in a helper process on the plumbing shared with RAW, ADR 0018); gate below; next: push, CI on Windows and macOS (first run of the helper there), review round 2, break.

- **Timeline zoom** is built on branch `feat/timeline-zoom` (not pushed; spec `docs/specs/timeline-zoom.md`, notes `docs/sessions/2026-12-13-timeline-zoom.md`): review round fixed; open owner questions: Years look, rows edge to edge at the small levels, an on-screen zoom control; macOS pinch waits on iced.

- **Approved version plan** (`docs/design/owner-decisions-2026-12-07.md`, "Version plan"): stable is
  **v0.1.0** = photos, videos and music + library + organise + branding; everything before it is a
  phase (`v0.1.0-alpha.N`). Then v0.2.0 Photo Studio + SIQE AI (studio tools shared with OpenCircle in a
  new MIT repo — ask before creating it), v0.3.0 Immich, v0.4.0 Jellyfin, v0.5.0 Navidrome, v0.6.0 video
  editor, v0.7.0 audio editor. PLAN.md §8 and docs/roadmap still use the old numbering: rewrite them.
- **Merged into `claude/sleepy-cannon-e4uhiu` and pushed:** motion-rest (soft dialogs/submenus/zoom/thumbs),
  ac_ctx_6 flake fix, glass styles (Tinted · Liquid · Smoked). CI run 49016229589 green on Windows/macOS;
  that Windows build is installed on the owner's PC.
- **Owner decisions today (all in the decisions file):** OLED = fourth mode (spec `docs/specs/oled-mode.md`;
  built on `feat/oled-mode`, reviewed, broken and fixed — see `docs/reviews/2026-12-13-oled-mode.md`, not merged yet); **lively, springy motion everywhere** (spec `docs/specs/motion-lively.md`, audit
  `docs/research/2026-12-12-motion-audit.md`); **UX fixes batch 1 with the lead's behaviour picks**
  (spec `docs/specs/ux-fixes-1.md`, research `docs/research/2026-12-12-ux-annoyances.md`); **no outer
  border anywhere**; viewer toolbar exactly as `design/screens/viewer-toolbar`; music stays in v0.1.0.
- **In flight (branches, not pushed):**
  - `feat/motion-lively` (worktree `.claude/worktrees/agent-a68073b9264148e7e`): Part A done + reviewed +
    fixed; Part B mostly done except AC-ML-5 (viewer/players, waits for ux-batch-1) — a builder is finishing
    the rest; Handover in `docs/sessions/2026-12-12-motion-lively-a.md`. Then: review, break, merge.
  - `fix/ux-batch-1` (worktree `.claude/worktrees/agent-ae09e2b2d3093960f`): AC-UXF-1…9 built; review =
    fix first (dead-space clicks hide chrome, stale hover bits, Tab blocks hiding, toolbar colours vs
    design, missing goldens); builder fixing + adding AC-UXF-10 (no border anywhere). Antigravity breaker
    report goes to `docs/reviews/2026-12-12-ux-fixes-1-break.md`.
  - `feat/raw-photos` (worktree `.claude/worktrees/ag-raw`, Antigravity builder): review = fix first
    (develop memory, crop-area bomb, preview before budget, cancel on navigate, deny.toml scope);
    brief `BRIEF-RAW-FIX.md` (untracked, not to commit).
- **Antigravity CLI:** see memory note / `agentapi` with `ANTIGRAVITY_LS_ADDRESS` + CSRF from
  `~/.gemini/antigravity/daemon/hub_*.json` (never print it); model `gemini-4-neon-medium`.
- **Logo:** owner exploring with GPT; wants nature, calm, night, logo-style (2–4 simple shapes, the first
  reference sheet's style). Not blocking. Icon/installer branding is part of v0.1.0.
- **File-structure refactor (ADR 0019): done on branch `refactor/file-structure`, not merged; final full test run + perf still to do** (see `docs/sessions/2026-12-13-file-structure.md`, Handover). 0 app-code files over 1,000 lines; CI `structure` job warns.
- **Next after merges:** motion AC-ML-5 on viewer/players; OLED mode; viewer features (HEIC/AVIF, ICC,
  animated, tiled, slideshow, rename/trash+Undo/wallpaper/copy, Settings › Viewer, folder refresh); then
  video/music finishing, library, organise, branding, release check. Realistic estimate ~35 agent-hours.

## State at the end of 2026-12-12, local lead (owner's PC; branch `claude/sleepy-cannon-e4uhiu`, all pushed)

- **First task done:** single instance + media folders reviewed (fix first: Windows pipe squatting
  blocker + 5 should-fix), broken (11 findings), every finding fixed with a named test
  (`docs/reviews/2026-12-12-single-instance-media-folders.md`: Review, Break, Fixes, Re-review),
  re-reviewed; the re-review's CI blockers (DACL test vs SDDL `LA` alias; `/var` + `/private`
  system folders refusing homes under them, e.g. Fedora Silverblue `/var/home`) and its B5
  should-fix (first launch keyed before the data folder existed) fixed. Re-review low items left
  open (listed in the review file): commit byte lost at the 500 ms deadline edge, a folder first
  on a cold start drops the files after it silently, old songs keep an empty `disc_no` until
  rescanned, B1 test margin, elevated-instance manual case.
- **CI:** check the latest run on the branch first (pushed head `790ea90`; the Windows pipe tests
  run there for real). Earlier today: run 48982078941 (`5693b17`) all 11 jobs green.
- **Windows perf on a real GPU (owner's RTX 3090):** cold start ~600 ms / idle RAM 177 MB with
  wgpu's default (both DX12 and Vulkan load). Now one API: **DX12 is the Windows default (owner
  decision)** → ~514 ms / 120 MB; `WGPU_BACKEND=vulkan` → ~383 ms / 152 MB; `--tiny-skia` 55 ms /
  31 MB. The rest is iced_wgpu's eager `Engine::new` + the NVIDIA driver. **Owner question open:**
  move the GPU budgets (≈ ≤ 520 ms / ≤ 125 MB on DX12) or fork/patch iced_wgpu for a lazy engine.
  Numbers: `docs/perf.md` ("First real-hardware numbers", "One graphics API on Windows").
- **Manual tests on the owner's PC:** results in `docs/manual-tests/results-2026-12-12-windows.md`
  (single instance ✅, idle CPU 0 % ✅, Viewer glass menu + fades ✅, `a,b.png` ✅; first-run empty
  Timeline cut off at the default window size ❌; library glass / Settings switches / floating
  player / two monitors not run). Lucidra test build **installed** on the owner's PC (per user);
  test data lives in `%USERPROFILE%\lucidra-test\` (portable build, media, profiles).
- **Next, in order:** (1) see the latest CI green, then send the owner the installer link;
  (2) glass style 5 Accent tinted as default + switch to 1 (match the approved design exactly) and
  6 Smoked (`docs/design/glass-options/`), the edge-burn shader bug, drop the flat ring;
  (3) remove Obsidian, Mica Slate, Arctic Frost (migrate saved choices), Midnight OLED true black;
  (4) video/audio thumbnails + dialog blur (redo locally: the cloud attempt was lost);
  (5) real search; (6) library step 2, then the Jellyfin full client (PLAN amendment first).
  Also: the empty-state cut-off at short windows; a way to point a test profile at a media folder
  without the system picker (screen control cannot type into it).
- **Owner decisions waiting:** GPU budgets vs iced fork (above); everything still in
  `docs/STATUS.md` "Waiting on the owner".

## State at the end of 2026-12-07, lead (latest of the day; all pushed)
- Head `d89f915`, **CI run 47898776420 green on all 12 jobs**; installers sent to the owner.
- Since the previous note: floating player review fixes (blocker: one media on the Music page;
  drag release; narrow pill; card rate 24/s, 1/s minimised; positions while unfocused), right-click
  menus PR 1 + review fixes (replace on second right-click, ShellExecuteW / SHOpenFolderAndSelectItems
  on Windows, friendly launch errors, stable menu targets, live rows), the Windows menu-release fix,
  and the blank-grid-after-tiny-window fix.
- Needs a real machine (owner): Windows `a,b.png` Open with / Show in folder; minimised card CPU;
  glass GPU cost; two-monitor Interface size; idle RAM.
- Open owner decisions: 64 KiB quick-id chunks; +3.6 MB SQLite; snapshot glass outside media;
  arboard for Copy/Copy image; Trash (OS trash without Undo on macOS?); Settings › Library Remove
  asks first; restored paused queue shows the pill; Music page content.
- Next: chrome/menu fade (needs a group-opacity approach), library slice 2 (albums, favourites,
  search), media keys / OS media session, the menus' remaining places (library background, queue
  background, title bar).

## State at the end of 2026-12-07, lead (latest; branch `claude/sleepy-cannon-e4uhiu`, all pushed)
- Head `6db6761`, **CI run 47826512373 green on all 12 jobs**; that build was sent to the owner
  as a pre-review test build (links in `docs/STATUS.md` to update: run 47826512373, artifacts
  win 16062754145, linux 16063211782, mac 16061424224).
- Merged today: video player (+ reviews), library slice 1 (+ review fixes, rusqlite 0.41 /
  MSRV 1.89), standard Liquid Glass chrome + Interface size: Auto, owner-approved visual
  polish (web-colors, OpenCircle accents, surfaces by tone, spacing, type, motion), floating
  glass player (option B, expanded views full-window like the Viewer), no tooltips on
  familiar controls (window buttons included).
- **Paused mid-task:** the read-only review + break of the floating player (agent
  a347e02c23f25b8cd; resume it or start a new one on merge `5f0c0e6`), then fix its findings.
- Owner decisions recorded in `docs/design/owner-decisions-2026-12-07.md`. Still open for the
  owner: 64 KiB quick-id chunks (recommended), +3.6 MB SQLite (recommended accept), snapshot
  glass outside media (recommended try; also decides glass on the pill over the grid), restored
  paused queue → paused pill or nothing, Music page content, right-click menus build (designs
  approved in parts: hide future rows, one Open with row, glass by theme, soft motion).
- Owner rule: at most **2 workers** at a time.
- Next: finish the floating-player review → fixes → CI → installer; then the right-click menus
  (spec `docs/design/flows/context-menus.md`), the chrome fade, and the library's next slices.

## State at the end of 2026-12-07, floating player (builder; branch `claude/floating-player`, NOT pushed)
- Done: spec `docs/specs/floating-player.md` (AC-FP-1…11, owner change: expanded = full window
  like the Viewer); kit `float_player` (+ gallery), `info_panel::over_media_with`; settings
  `[player] corner / panel / stopped`; app `current.rs` + `view/{current,song}.rs`; the film's
  collapse into the card (Back / Esc), × stops with Resume; the docked bar removed; goldens
  `library-fp-*`, `shell-fp-*`, `player-fp-film-panel-*` and the Player's (new buttons); perf
  rows in `docs/perf.md`; merged the visual polish (`2371417`).
- In progress: nothing.
- Next: review + breaker on the floating-player commits; push + CI on all OS; the owner's
  real-GPU run (drag, glass over the film card, idle CPU with the pill, media keys).
- Blockers / owner: restored paused queue shows the pill (keep?); the Music page after Now
  playing moved out; OS media session not built (× has none to end yet).

## State at the end of 2026-12-07, library review fixes (builder; branch `claude/sleepy-cannon-e4uhiu`, NOT pushed)
- Done: every review + breaker finding fixed with a `review_*` test (`docs/reviews/2026-12-07-library-1.md`):
  root ids never reused (migration 2, AUTOINCREMENT), a failed write sweeps nothing (+ retries,
  `busy_timeout` first, single-instance `library.lock`), the catalog moved aside only when damaged
  (with its log), cancelled thumbnails asked again, on-screen textures pinned, Folders state by
  path, `catch_unwind` in the walk, stronger cancel / kill tests, the nits; CI Windows root form
  (`root_path`, case-insensitive nested checks).
- In progress: nothing.
- Next: the lead pushes; CI on all OS; re-check by the reviewer / breaker; the owner's manual run.
- Blockers / owner: quick-id chunk size (not decided: 1 MiB kept); binary +3.6 MB (not decided).

## State at the end of 2026-12-07, library first slice (lead builder; branch `claude/sleepy-cannon-e4uhiu`, NOT pushed)
- Done: spec `docs/specs/library-1.md` (AC-LIB-1…14), ADR 0013, `lucidra-library` (catalog,
  indexer, quick id, thumbnail cache, service threads, forced-kill test), media `image::{probe,
  thumb}`, core `paths` + `[library]`, app Timeline / Folders / empty state / Settings › Library /
  title-bar progress / counts / drops / open, goldens `library-*`, perf in `docs/perf.md`,
  `docs/manual-tests/library.md`, session log `docs/sessions/2026-12-07-library-1.md`.
- In progress: nothing.
- Next: push, CI on all OS (first Windows / macOS build of bundled SQLite + blake3), review +
  breaker on the library commits, the owner's manual run.
- Blockers / owner: `cargo deny` red on RUSTSEC-2026-0459 until the MSRV / rusqlite decision (ADR
  0013 §7); quick-id chunk size (§3); spec differences; binary size delta.

## State at the end of 2026-12-07, latest (lead)
- Video player: built, reviewed, broken, every finding fixed (incl. the re-review), pushed; **CI run
  47753424614 green on all 12 jobs** (commit `4deaeb0`). Test installers in `docs/STATUS.md`.
- CI lesson: the newest stable deprecates `Atomic*::fetch_update` (`try_update` is past MSRV 1.88).
- Waiting on the owner: real-GPU runs of `docs/manual-tests/{video,audio,viewer}.md`; ADR 0012 §5
  (GPU zero-copy next, option (a) recommended); spec differences; Linux sleep inhibit (needs D-Bus).
- Next: GPU zero-copy video PR (ADR 0012 §5) once the owner agrees, or the library (build order).

## State at the end of 2026-12-07, later (video player review + breaker fixes, builder; pushed later as 622fa62)
- Done: every reviewer and breaker finding fixed with a test named after it
  (`docs/reviews/2026-12-07-video-player.md`; session log
  `docs/sessions/2026-12-07-video-player-fixes.md`). Gate green locally (fmt, clippy, tests with
  `LUCIDRA_REQUIRE_MPV=1`, MSRV 1.88 check, deny, typos).
- In progress: nothing.
- Next: the lead pushes and runs CI on all OS (first run of the `on_load` hook, `access-references`
  and the optional render symbols on mpv 0.34 / Windows / macOS; the Windows-only
  `breaker11_a_lossy_windows_name_fails_under_its_own_path`); a short re-review of the fix commits;
  the owner's `docs/manual-tests/video.md` (new steps 5b, 10, 14, 16, 22–24).
- Owner decisions: spec differences 17–22; `.ts` stays registered (TypeScript shows the error card);
  four malloc arenas on Linux (perf.md numbers).
- Watch on CI: `file-local-options/sub-files` set as a node array in `on_load` (mpv 0.34 on Ubuntu
  22.04); `mpv_hook_*` present in the Windows / macOS libmpv builds.

## State at the end of 2026-12-07 (video player, builder; branch `claude/sleepy-cannon-e4uhiu`, NOT pushed)
- Done: video player (spec `docs/specs/video-player.md` AC-VIDEO-1…14, ADR 0012): `lucidra-player`
  `video` contract + `mpv::video::VideoMpv` (render API on the runtime-loaded libmpv, SW frames into
  two reused buffers, one coalesced wake-up), app `video.rs` + `view/{video,surface}.rs`, goldens
  `player-*` (11 states × 2 themes × 2 directions, compared with `design/screens/player-*`),
  Settings › Player › Hardware decoding, resume list in `settings.toml`, `lucidra-platform::awake`,
  Open with for video (Inno, MSIX, `.desktop`), `--self-test-video` + `scripts/test-clip.py` in the
  CI smokes, `docs/manual-tests/video.md`, perf numbers in `docs/perf.md`. Session log
  `docs/sessions/2026-12-07-video-player.md`.
- Next: the lead pushes and runs CI (first run of `--self-test-video` on Windows / macOS / AppImage
  and of the video tests on the Windows gate); reviewer + breaker on the video commits; the owner's
  `docs/manual-tests/video.md` on a real GPU; then the GPU zero-copy PR (ADR 0012 §5 option a).
- Owner decisions: ADR 0012 §5 (SW first), the spec's design differences, binary size delta.
- Watch on CI: mpv 0.34 (Ubuntu 22.04 AppImage) with `sub-pos`, `auto-copy-safe`, `frame-back-step`;
  Windows `sub-file-paths` uses `;`.

## State at the end of 2026-12-06 (branch `claude/sleepy-cannon-e4uhiu`, head pushed, CI run 47671685284 all green)
- Done: design phase, app shell (owner-approved), audio player (review + breaker fixed, waveform and
  format line), image viewer (review + breaker fixed, merged from `claude/image-viewer`). Test
  installers linked in `docs/STATUS.md`.
- Waiting on the owner: real-machine runs of `docs/manual-tests/{audio,viewer}.md` (viewer step 7b:
  hold → on a real GPU; idle RAM vs 80 MB; CPU while playing); viewer limits (512 MB file, 1.5 GiB
  decode budget, JXL ~50 MP, SVG depth 256), HiDPI first decode at 1×, Arabic `v_empty` text; the
  rest of STATUS "Waiting on the owner" (PR #50 merge, GIT-01, board, repo settings, AppImage libmpv).
- CI lessons: newer clippy flags constant `chunks_exact` (use `as_chunks`); rust-cache is keyed per
  OS image (22.04 vs latest glibc); Homebrew Python needs `PIP_BREAK_SYSTEM_PACKAGES`; name ffmpeg
  encoders in tests.
- Next: fix whatever the owner's runs find; then the video player (Phase 2 video, ADR 0002, reconcile
  runtime-loaded libmpv per ADR 0010 §2), same flow: spec → build → review → break → CI → installer.

## Earlier notes (2026-12-06, kept for detail)
### Status (kickoff)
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
