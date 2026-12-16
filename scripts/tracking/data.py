"""Labels, milestones and issues for the Lucidra tracker (PLAN.md §15)."""

LABELS = [
    ("area:design", "c5b4e3", "Design system, specs, screens, flows"),
    ("area:viewer", "a7c7e7", "Image viewer"),
    ("area:player", "9fd3c7", "Video and audio player"),
    ("area:library", "b5d99c", "Catalog, indexer, grid, search"),
    ("area:organise", "e6d690", "Duplicates, wallpaper, map, batch tools"),
    ("area:sources", "f2c6a0", "Immich, OpenSubsonic, Jellyfin"),
    ("area:extensions", "e8b4bc", "Extension host and AI hooks"),
    ("area:platform", "9aa5b1", "OS integration"),
    ("area:release", "c9b8a8", "Packaging, signing, updater, releases"),
    ("area:infra", "cfd8dc", "Workspace, CI, tooling, perf harness, sync design"),
    ("P0", "c0504d", "Priority 0: blocks the current milestone"),
    ("P1", "e0a458", "Priority 1: needed for the milestone"),
    ("P2", "8fbc8f", "Priority 2: nice to have / later in the milestone"),
    ("size:S", "e3ebf3", "Small: under a day"),
    ("size:M", "bfd0e0", "Medium: one to three days"),
    ("size:L", "9fb8d0", "Large: more than three days"),
    ("epic", "5b5f97", "Phase-level epic; split into tasks when the phase starts"),
    ("spike", "3d7a8a", "Throwaway experiment in spikes/ with RESULTS.md"),
    ("design-review", "7a5c99", "Owner design review"),
]

M_DESIGN = "v0.0 — Design"
M_SPIKES = "v0.0.x — Spikes"

MILESTONES = [
    (M_DESIGN,
     "Design system port, design spec, all screen designs, golden snapshots, interaction specs (PLAN.md §16). "
     "Exit gate: kit port compiles with the gallery window and golden tests in CI; screens posted for owner review "
     "(staged: PR 1 = kit port + design spec + accent/logo options + Viewer and Player screens; PR 2 = Library, "
     "Organise, Settings, Sources screens) and the owner approves the designs. No feature code starts until the "
     "owner approves the designs."),
    (M_SPIKES,
     "mpv/iced/wgpu, images, grid, packaging smoke (PLAN.md Phase 0; runs in parallel with Phase D). "
     "Exit gate: video plays with GPU path + floating controls on Windows and Linux (macOS may use the fallback "
     "path); image spike meets the open-time budget; grid spike scrolls smoothly; written ADRs for every decision "
     "taken. Owner reviews spike results before Phase 1."),
    ("v0.1 — Viewer",
     "Image viewer (PLAN.md Phase 1, v0.1.0-alpha). "
     "Exit gate: budgets for open time and next/prev met on Windows + Linux; golden snapshots for viewer UI; "
     "works with keyboard only."),
    ("v0.2 — Player",
     "Video + audio player (PLAN.md Phase 2, v0.2.0-alpha). "
     "Exit gate: the VLC-parity checklist (docs/vlc-parity.md, created in this phase, tracking which VLC features "
     "exist) has every \"P2\" row green; 4K60 HEVC plays without dropped frames on tier-1 test machines with hwdec."),
    ("v0.3 — Library",
     "Indexer, timeline, search, albums (PLAN.md Phase 3, v0.3.0-alpha). "
     "Exit gate: 100k-item library indexes within budget, grid scroll smooth, search ≤ 50 ms, crash-free across a "
     "forced kill during indexing (DB integrity check passes on restart)."),
    ("v0.4 — Organise",
     "Duplicates, wallpaper manager, map, batch tools (PLAN.md Phase 4, v0.4.0). "
     "Exit gate: duplicates finder validated on a fixture set with known duplicates; wallpaper rules work on "
     "Windows, GNOME, KDE (and documented status per DE)."),
    ("v0.5 — Sources",
     "Immich, OpenSubsonic, Jellyfin (PLAN.md Phase 5, v0.5.0). "
     "Exit gate: each adapter tested against a local Docker instance of the server (scripts in scripts/servers/), "
     "including auth failure and offline behaviour."),
    ("v0.6 — Extensions",
     "Extension host + AI hooks (PLAN.md Phase 6, v0.6.0). "
     "Exit gate: installing, running, cancelling and uninstalling an extension works on all tier-1 OSes; a "
     "crashing extension shows an error card and Lucidra stays up."),
    ("v0.7 — Hub (design)",
     "Sync protocol ADR (PLAN.md Phase 7; design only until the owner says go). "
     "Exit gate: docs/decisions/00xx-sync.md with the protocol is written before code; no implementation until "
     "the owner says go (the plan gives no other gate for this phase)."),
    ("v1.0 — Stable",
     "Signed installers on all three OSes, docs, polish (PLAN.md Phase 8). "
     "Exit gate: the plan gives no explicit Phase 8 gate; working gate = signed installers on Windows, Linux and "
     "macOS, the manual release gate of PLAN.md §11 passed (install, open from file manager, play test set, "
     "update from previous version), and the owner's explicit OK to publish."),
]


def body(goal, scope, accept, ref, area, prio, size, extra=None, extra_labels=()):
    out = ["## Goal", "", goal, "", "## Scope", ""]
    out += [f"- [ ] {s}" for s in scope]
    out += ["", "## Acceptance criteria", ""]
    out += [f"- {a}" for a in accept]
    if extra:
        out += ["", extra]
    out += ["", "## Plan reference", "", ref, "",
            "## Labels", "", " · ".join(f"`{l}`" for l in [f"area:{area}", prio, f"size:{size}", *extra_labels])]
    return "\n".join(out) + "\n"


def issue(title, milestone, area, prio, size, goal, scope, accept, ref, extra_labels=(), extra=None, key=None):
    return {
        "key": key or title,
        "title": title,
        "milestone": milestone,
        "labels": [f"area:{area}", prio, f"size:{size}", *extra_labels],
        "body": body(goal, scope, accept, ref, area, prio, size, extra, extra_labels),
        "area": area, "prio": prio, "size": size,
    }


GOLDEN_MATRIX = "Daylight + Sapphire × LTR + RTL, at 1× and 2×"

DESIGN = []

# --- Kit port (§5.1, §16.1) -------------------------------------------------
DESIGN += [
    issue("Kit port: copy OpenCircle kit into lucidra-kit and strip OpenCircle-only widgets",
          M_DESIGN, "design", "P0", "M",
          "Bring OpenCircle's design kit (`src/shared/kit`) into `crates/lucidra-kit` as an independent copy, "
          "keeping only generic widgets.",
          ["Clone OpenCircle read-only into a temp folder (never a git dependency, no shared crate)",
           "Copy `src/shared/kit` into `crates/lucidra-kit/src`",
           "Keep the MIT header on every copied file; `LICENSES/MIT-OpenCircle.txt` present",
           "Remove OpenCircle-only widgets (`keycap`, `shortcut_field` if unused, `recording`, `loupe` if not needed, Circle/Snip-specific pieces)",
           "Rename OpenCircle-specific identifiers/strings to Lucidra",
           "`lucidra-kit` depends on nothing from Lucidra (dependency-direction test stays green)"],
          ["`cargo build -p lucidra-kit` succeeds on all CI runners",
           "Every copied file carries the MIT notice",
           "No OpenCircle-only widget remains; removal list recorded in the PR"],
          "PLAN.md §5.1 steps 1–2, §16 deliverable 1, §0 (Design)"),
    issue("Kit port: renderer-agnostic widgets for wgpu with tiny-skia fallback",
          M_DESIGN, "design", "P0", "M",
          "Make the kit work on iced's wgpu renderer while keeping tiny-skia as the fallback/offscreen renderer (ADR 0001).",
          ["Replace any tiny-skia-renderer assumptions in widget code with renderer-agnostic iced code",
           "No tiny-skia types in widget code; both renderers draw the same primitives",
           "Configure iced with wgpu primary + tiny-skia fallback (`renderer::fallback`)",
           "Document known pixel differences between renderers, if any"],
          ["Kit compiles with the wgpu renderer enabled",
           "Widget code has no direct tiny-skia dependency",
           "Gallery renders through the fallback path in a GPU-less environment"],
          "PLAN.md §5.1 step 3, §4.3, docs/decisions/0001-iced-wgpu.md"),
    issue("Kit port: golden snapshot harness and goldens for both themes, LTR and RTL",
          M_DESIGN, "design", "P0", "M",
          "Port the offscreen golden harness so UI is verified without a display (cloud sessions, CI).",
          ["Port `testing/golden.rs` and `testing/shot.rs` (and `testing/gallery.rs`)",
           "Regenerate goldens for every kit widget in Daylight + Sapphire × LTR + RTL",
           "Add 2× scale goldens",
           "Golden test runs in CI on all three OS runners",
           "Document how to update goldens (command + PR rule: before/after images)"],
          ["`cargo test -p lucidra-kit` passes with goldens on all CI runners",
           "Goldens exist for both themes and both directions",
           "A deliberate visual change makes the golden test fail with a readable diff"],
          "PLAN.md §5.1 step 4, §11 (Golden UI snapshots), §15.4"),
    issue("Kit port: architecture tests (no drawn shadows, colours only from tokens)",
          M_DESIGN, "design", "P0", "S",
          "Port the tests that guard the design language so regressions fail CI.",
          ["Port the \"no drawn shadows\" architecture test",
           "Port the \"every colour comes from tokens\" test",
           "Port any other OpenCircle design-guard tests that still apply"],
          ["Tests run in `cargo test` on all runners",
           "Introducing a shadow or a literal colour in kit code fails the test"],
          "PLAN.md §5.1 step 5, §4.3 (no drawn shadows)"),
    issue("Kit gallery window (both themes, LTR and RTL)",
          M_DESIGN, "design", "P0", "S",
          "A gallery that shows every kit widget, used for review and as the source of goldens.",
          ["Gallery binary/example showing every kit widget and state",
           "Theme switch Daylight/Sapphire, direction switch LTR/RTL",
           "Gallery renders offscreen to PNG via the golden harness"],
          ["Gallery PNGs for Daylight + Sapphire × LTR + RTL committed",
           "Gallery goldens pass in CI"],
          "PLAN.md §5.1, Phase 0 task 3, §16 deliverable 1"),
]

# --- Design spec (§16.2) ------------------------------------------------------
DESIGN.append(
    issue("Design spec: docs/design/README.md",
          M_DESIGN, "design", "P0", "M",
          "Write the Lucidra design spec that every screen and component follows.",
          ["Principles (PLAN.md §5.3: keyboard-first, never block, no layout shift, remember everything, mouse/touch/pen, RTL/i18n, accessibility, motion)",
           "Colour tokens for Daylight and Sapphire",
           "Type scale",
           "Spacing scale",
           "Radii",
           "Elevation by fills and 1 px rims (no shadows)",
           "Motion durations and easing (120–200 ms, ease-out, opacity/transform only, reduced motion)",
           "Iconography: one icon set, consistent stroke",
           "RTL rules (mirroring, what never mirrors e.g. media timelines/playback icons)",
           "Density modes: comfortable / compact"],
          ["`docs/design/README.md` committed and covers every item above",
           "Token values match `lucidra-kit` tokens (no drift)",
           "Included in design review PR 1"],
          "PLAN.md §16 deliverable 2, §5.3"))

# --- Component specs (§5.2, §16.3) --------------------------------------------
COMPONENTS = [
    ("floating_toolbar", "Auto-hiding floating card over media (viewer and player controls). Fades out after 2 s of no mouse movement, never while hovered or focused.", "M"),
    ("scrubber", "Video seek bar with hover thumbnail preview, chapter ticks, A-B loop markers, buffered range.", "M"),
    ("media_grid", "Virtualised justified/square grid with section headers (dates), multi-select (click, shift, ctrl, rubber-band), keyboard nav.", "L"),
    ("timeline_rail", "Scrubbable year/month scrollbar on the grid's edge (Immich/Google Photos style).", "S"),
    ("filter_bar", "Floating search field + filter chips + query-language autocomplete.", "M"),
    ("info_panel", "Slide-over panel: EXIF, file, location, tags, albums, histogram.", "S"),
    ("mini_player", "Floating picture-in-picture window (always-on-top option) for video and a compact audio player.", "S"),
    ("now_playing", "Audio view: cover art, queue, waveform/progress.", "S"),
    ("compare_view", "Two (or four) images side by side with synced zoom/pan.", "S"),
    ("empty_state", "Actionable empty states (\"Add a folder\", \"No results – clear filters\").", "S"),
]
for name, purpose, size in COMPONENTS:
    DESIGN.append(issue(
        f"Component spec: {name}", M_DESIGN, "design", "P1", size,
        f"Specify the `{name}` component. Purpose: {purpose}",
        ["Anatomy (parts, sizes, tokens used)",
         "States: rest, hover, pressed, focused, disabled, loading, error",
         "Keyboard behaviour (focus order, shortcuts)",
         "RTL behaviour",
         "Motion (durations/easing from the spec; reduced-motion fallback)",
         "Spec saved under `docs/design/components/" + name + ".md`"],
        ["Spec covers every item above",
         "Uses only tokens from `docs/design/README.md`",
         "Referenced by the screen designs that use it"],
        "PLAN.md §5.2, §16 deliverable 3"))

# --- Accent + logo (§16 quality bar) -------------------------------------------
DESIGN.append(issue(
    "Accent colour and logo: 3 options for the owner", M_DESIGN, "design", "P1", "M",
    "Give Lucidra its own identity next to OpenCircle's design language: propose an accent colour and a logo, three options each.",
    ["Three accent colour options, each shown in Daylight and Sapphire",
     "Contrast check for each accent against both themes (kit `contrast()`)",
     "Three logo options (app icon at 16/32/256 px + wordmark)",
     "Render the gallery and one Viewer screen with each accent",
     "Short rationale per option"],
    ["Options posted in design review PR 1 with images inline",
     "Every accent passes contrast for text/focus ring use",
     "Owner's choice recorded in the design spec"],
    "PLAN.md §16 (Design quality bar), owner amendment (PR 1)"))

# --- Screens (§16.4) --------------------------------------------------------
SCREENS = [
    ("Viewer", "P0", "L", "Viewer: image with floating toolbar; zen mode; info panel open; compare view",
     ["Image with floating toolbar", "Zen mode", "Info panel open", "Compare view"], "PR 1"),
    ("Player", "P0", "L", "Player: video with floating controls; scrubber hover preview; subtitle/audio menu; mini player; audio now-playing with queue",
     ["Video with floating controls", "Scrubber hover preview", "Subtitle/audio menu", "Mini player", "Audio now-playing with queue"], "PR 1"),
    ("Library", "P1", "L", "Library: timeline grid with timeline rail; folders; albums; smart albums; search with filter chips + autocomplete; selection mode with action bar; empty states; trash",
     ["Timeline grid with timeline rail", "Folders", "Albums", "Smart albums", "Search with filter chips + autocomplete",
      "Selection mode with action bar", "Empty states", "Trash"], "PR 2"),
    ("Organise", "P1", "M", "Organise: duplicates review; wallpaper manager (multi-monitor layout with per-monitor rules); storage insights",
     ["Duplicates review", "Wallpaper manager (multi-monitor layout with per-monitor rules)", "Storage insights"], "PR 2"),
    ("Settings and first-run onboarding", "P1", "M", "Settings: all pages; first-run onboarding (add folders, choose theme/language)",
     ["All Settings pages", "First-run onboarding: add folders", "First-run onboarding: choose theme/language"], "PR 2"),
    ("Sources (placeholder)", "P2", "S", "Sources (placeholder): connect Immich / Navidrome / Jellyfin",
     ["Connect Immich", "Connect Navidrome", "Connect Jellyfin"], "PR 2"),
]
for name, prio, size, desc, views, pr in SCREENS:
    slug = name.split()[0].lower()
    DESIGN.append(issue(
        f"Screens: {name}", M_DESIGN, "design", prio, size,
        f"Render the {name} screens from real kit code with static mock data (no engine). {desc}.",
        [f"{v}" for v in views] + [
            f"Every screen in {GOLDEN_MATRIX}",
            f"PNGs saved to `design/screens/{slug}-…/<theme>-<dir>@<scale>.png`",
            "Screens are golden tests (offscreen renderer)"],
        ["All listed screens rendered in every theme/direction/scale combination",
         "No colour or spacing outside the design tokens",
         f"Posted in design review {pr} with images inline"],
        "PLAN.md §16 deliverable 4, owner amendment (" + pr + ")"))

# --- Flows (§16.5) -------------------------------------------------------------
FLOWS = [
    ("Open file → view → next", "P1", "open-file-view-next"),
    ("Play video → PiP → back", "P1", "play-video-pip-back"),
    ("Add folder → indexing progress → timeline", "P2", "add-folder-indexing-timeline"),
    ("Search → save as smart album", "P2", "search-save-smart-album"),
    ("Find duplicates → resolve", "P2", "find-duplicates-resolve"),
    ("Set wallpaper rule", "P2", "set-wallpaper-rule"),
]
for name, prio, slug in FLOWS:
    DESIGN.append(issue(
        f"Flow: {name}", M_DESIGN, "design", prio, "S",
        f"Specify the interaction flow \"{name}\" step by step.",
        ["Steps with the screen/state at each step (link to rendered screens)",
         "Keyboard path and mouse path",
         "Loading/progressive states (no modal spinners, no layout shift)",
         "Error and empty cases with recovery",
         "Undo where destructive",
         f"Saved as `docs/design/flows/{slug}.md`"],
        ["Flow doc committed and linked from the design spec",
         "Every step maps to a designed screen or state"],
        "PLAN.md §16 deliverable 5, §5.3"))

# --- Reviews --------------------------------------------------------------------
DESIGN += [
    issue("Design review PR 1: kit port, design spec, accent/logo options, Viewer and Player screens",
          M_DESIGN, "design", "P0", "M",
          "First staged owner review: open a PR with the foundation and the Viewer and Player screens, images inline.",
          ["Kit port (copy/strip, renderer-agnostic, goldens, architecture tests, gallery)",
           "Design spec `docs/design/README.md`",
           "Accent colour + logo: 3 options",
           "Viewer screens", "Player screens",
           "Component specs used by these screens (floating_toolbar, scrubber, info_panel, compare_view, mini_player, now_playing)",
           "Screens inline in the PR description and linked from the \"Design review v0.0\" issue",
           "Iterate on owner feedback in the same PR"],
          ["Owner approves PR 1",
           "Accent and logo choice recorded",
           "CI green (goldens included)"],
          "PLAN.md §16 deliverable 6, owner amendment (staged review)",
          extra_labels=["design-review"], key="PR1"),
    issue("Design review PR 2: Library, Organise, Settings, Sources screens",
          M_DESIGN, "design", "P1", "M",
          "Second staged owner review: the remaining screens, images inline.",
          ["Library screens", "Organise screens", "Settings + first-run onboarding screens", "Sources placeholder screens",
           "Remaining component specs (media_grid, timeline_rail, filter_bar, empty_state)",
           "Flows in `docs/design/flows/`",
           "Screens inline in the PR description and linked from the \"Design review v0.0\" issue",
           "Iterate on owner feedback in the same PR"],
          ["Owner approves PR 2", "CI green (goldens included)"],
          "PLAN.md §16 deliverable 6, owner amendment (staged review)",
          extra_labels=["design-review"], key="PR2"),
]

REVIEW_TRACKER = issue(
    "Design review v0.0", M_DESIGN, "design", "P0", "S",
    "Single place for the owner to review and approve the v0.0 designs. No feature code starts until the owner approves.",
    ["Design review PR 1 (kit port, spec, accent/logo, Viewer, Player): {PR1}",
     "Design review PR 2 (Library, Organise, Settings, Sources): {PR2}",
     "Owner picks accent colour and logo",
     "Owner approves PR 1",
     "Owner approves PR 2"],
    ["Both review PRs approved and merged",
     "Approval recorded here; Phase 1 may start (spike results reviewed too)"],
    "PLAN.md §16 deliverable 6, owner amendment (staged review)",
    extra_labels=["design-review"],
    extra="> **Owner:** please pin this issue (Issues → ⋯ → Pin issue). Pinning needs the GraphQL API, which the agent's session cannot use.",
    key="TRACKER")

# --- Phase 0 ---------------------------------------------------------------------
SPIKES = [
    issue("Phase 0 task 1: workspace skeleton, LICENSE, AGENTS.md, docs skeleton, toolchain config",
          M_SPIKES, "infra", "P0", "S",
          "Create the workspace layout and repository basics.",
          ["Cargo workspace with empty crates that compile (PLAN.md §3)",
           "`LICENSE` (GPL-3.0-or-later), `LICENSES/MIT-OpenCircle.txt`",
           "`AGENTS.md` (from §12 + §15.3 + §15.4)",
           "`docs/` skeleton (`NEXT_SESSION.md`, `decisions/0001-iced-wgpu.md`, `design/`, `research/`, `sessions/`)",
           "`rust-toolchain.toml`, `rustfmt.toml`, `clippy.toml`, `.editorconfig`",
           "Dependency-direction test (parses `cargo metadata`)"],
          ["`cargo build --workspace` and `cargo test` pass",
           "Dependency-direction test enforces §3"],
          "PLAN.md Phase 0 task 1, §3, §17 step 2", key="T1"),
    issue("Phase 0 task 2: CI matrix and sdlc.json gate",
          M_SPIKES, "infra", "P0", "S",
          "CI runs the gate on every supported OS.",
          ["GitHub Actions matrix: `windows-latest`, `ubuntu-latest`, `ubuntu-22.04`, `macos-latest`",
           "Gate: `cargo fmt --check && cargo clippy --all-targets -- -D warnings && cargo test`",
           "Cache with `Swatinem/rust-cache`",
           "`sdlc.json` with the same gate"],
          ["CI green on all four runners"],
          "PLAN.md Phase 0 task 2, §17 step 3", key="T2"),
    None,  # T3 filled in after design issues exist (references them)
    issue("Spike A: video (mpv-engine + iced/wgpu), libmpv distribution plan, ADR 0002",
          M_SPIKES, "player", "P0", "L",
          "Prove that libmpv video plays inside an iced (wgpu) window with a floating control card drawn over it, on every tier-1 OS.",
          ["`spikes/mpv-iced/`: iced (wgpu) window playing a local file via `mpv-engine` with the GPU export path",
           "Floating control card drawn **over** the video",
           "Verify Windows (D3D12)", "Verify Linux X11 (Vulkan)", "Verify Linux Wayland (Vulkan)", "Verify macOS (Metal)",
           "Measure: time to first frame, CPU/GPU during 4K H.265 and AV1 playback, dropped frames, RAM",
           "If `mpv-engine` fails on a tier-1 OS: try `libmpv2` + mpv OpenGL render API into an FBO, then share/copy into wgpu",
           "libmpv distribution plan: Windows bundles `libmpv-2.dll` (shinchiro/mpv-winbuild-cmake, verified checksums); Linux uses system `libmpv` for deb/rpm, bundled in AppImage/Flatpak; macOS bundles dylibs in the `.app` with fixed rpaths",
           "Write `docs/decisions/0002-mpv.md` (engine choice, fallback, distribution plan)",
           "`spikes/mpv-iced/RESULTS.md` with measurements per OS",
           "Manual test script for the owner's machines (no GPU in the cloud container)"],
          ["Video plays with GPU path + floating controls on Windows and Linux (macOS may use the fallback path)",
           "ADR 0002 committed",
           "Owner has reviewed the results"],
          "PLAN.md Phase 0 task 4, §4.3, §9, §13", extra_labels=["spike"], key="T4"),
    issue("Spike B: image decode and GPU tiles",
          M_SPIKES, "viewer", "P1", "M",
          "Prove the image pipeline can meet the open-time budget.",
          ["Decode JPEG, PNG, WebP, AVIF, JXL, HEIC and one RAW (CR3 or ARW)",
           "Display with GPU tiles (512–1024 px tiles, mip levels)",
           "Measure decode times and memory per format",
           "Evaluate `image` (+`zune-jpeg`), `jxl-oxide`, `libheif-rs` (bundling on Windows/macOS), `rawler`, `resvg`, `fast_image_resize`",
           "`spikes/images/RESULTS.md` + ADR for the chosen decoders"],
          ["24 MP JPEG visible within the ≤ 150 ms budget (preview first)",
           "Decoder choices recorded in an ADR"],
          "PLAN.md Phase 0 task 5, §2, §4.3, §10", extra_labels=["spike"], key="T5"),
    issue("Spike C: virtualised grid with 100k tiles",
          M_SPIKES, "library", "P1", "M",
          "Prove the library grid can scroll 100k items at display refresh.",
          ["Virtualised grid of 100k placeholder tiles",
           "5k real thumbnails from a texture atlas",
           "Measure scroll smoothness (frame times, hitches > 2 frames)",
           "`spikes/grid/RESULTS.md` + ADR if a decision is taken"],
          ["Grid scrolls smoothly (steady at display refresh, no hitches > 2 frames)"],
          "PLAN.md Phase 0 task 6, §2, §4.3", extra_labels=["spike"], key="T6"),
    issue("Phase 0 task 7: perf harness",
          M_SPIKES, "infra", "P1", "M",
          "Repeatable measurements for the budgets in PLAN.md §2.",
          ["`scripts/perf/` measuring startup time, RSS, first-frame time",
           "Results written to `docs/perf.md`",
           "Runnable locally and in CI (recorded, not a hard gate on shared runners)"],
          ["Two consecutive runs give comparable numbers", "`docs/perf.md` has a first baseline"],
          "PLAN.md Phase 0 task 7, §2, §11", key="T7"),
    issue("Phase 0 task 8: fixture generator",
          M_SPIKES, "infra", "P1", "S",
          "Generate tiny test media instead of committing binaries.",
          ["`scripts/fixtures.sh` creates media with ffmpeg",
           "Various codecs, rotations, aspect ratios, EXIF, audio tags",
           "No large binaries committed (fixtures gitignored or generated in CI)"],
          ["Script runs on Linux CI and produces the fixture set", "Fixture set documented"],
          "PLAN.md Phase 0 task 8, §11", key="T8"),
    issue("Phase 0 task 9: packaging smoke",
          M_SPIKES, "release", "P1", "L",
          "Find libmpv bundling problems early.",
          ["Unsigned Windows portable zip from CI",
           "AppImage from CI",
           "macOS `.app` from CI",
           "Each package plays a video (libmpv bundled per the Spike A distribution plan)",
           "Manual test script for the owner"],
          ["All three artifacts built by CI and each plays a video on a real machine"],
          "PLAN.md Phase 0 task 9, §8 Phase 8, §13", key="T9"),
]


def task3(refs):
    return issue(
        "Phase 0 task 3: port lucidra-kit and render the kit gallery (goldens in CI)",
        M_SPIKES, "design", "P0", "M",
        "Phase 0 checkpoint for the kit port. The work is tracked in detail by the v0.0 — Design issues listed below; "
        "close this when all of them are done.",
        [f"{t}: {refs[t]}" for t in refs],
        ["Kit gallery renders both themes, LTR and RTL", "Golden snapshots pass in CI"],
        "PLAN.md Phase 0 task 3, §5.1, §16 deliverable 1", key="T3")


# --- Epics -------------------------------------------------------------------------
def epic(title, milestone, area, prio, features, gate, ref):
    b = ["## Goal", "", f"Phase epic for **{milestone}**. Split into task issues when the phase starts.", "",
         "## Scope", ""]
    b += [f"- [ ] {f}" for f in features]
    b += ["", "## Exit gate", "", gate, "", "## Plan reference", "", ref, "",
          "## Labels", "", f"`epic` · `area:{area}` · `{prio}`"]
    return {"key": title, "title": title, "milestone": milestone,
            "labels": ["epic", f"area:{area}", prio], "body": "\n".join(b) + "\n",
            "area": area, "prio": prio, "size": "—"}


EPICS = [
    epic("Epic: Phase 1 — Viewer (images) → v0.1.0-alpha", "v0.1 — Viewer", "viewer", "P1", [
        "Open via CLI args, file association, drag-and-drop, Ctrl+O, \"Open with\" from Explorer/Files/Finder",
        "Browse siblings in the same folder (sort by name/date/size; natural sort); preload ±2 neighbours, cancel when navigating fast",
        "Zoom (wheel, pinch, keys), pan, fit/fill/100%, double-click toggles, smooth animated zoom, tiled rendering for huge images",
        "Rotate/flip (lossless JPEG rotation where possible, else EXIF orientation only with user confirmation)",
        "Fullscreen, zen mode, slideshow (interval, shuffle, transitions: none/fade)",
        "Floating toolbar + info panel (EXIF, histogram, file details, GPS with \"open in map\" link)",
        "Copy image / copy path, set as wallpaper (current monitor), show in folder, rename (F2), move to trash with Undo toast",
        "Animated GIF/WebP/APNG; SVG; transparent images on a smart checker/background",
        "Formats: JPEG, PNG, WebP, AVIF, JXL, HEIC/HEIF, GIF, BMP, TIFF, ICO, TGA, QOI, SVG, PSD, EXR/HDR, RAW",
        "Settings v1: theme, language (EN/AR), default zoom, background, preload count, cache size",
        "Single-instance forwarding",
        "Colour management: respect embedded ICC profiles (convert to sRGB)",
    ], "Budgets for open time and next/prev met on Windows + Linux; golden snapshots for viewer UI; works with keyboard only.",
        "PLAN.md §8 Phase 1"),
    epic("Epic: Phase 2 — Player (video + audio) → v0.2.0-alpha", "v0.2 — Player", "player", "P1", [
        "Play/pause, seek (click, drag, keys, wheel), scrubber hover preview, chapters, frame step, speed 0.25–4× (pitch-corrected), A-B loop, loop file/playlist",
        "Hardware decoding on by default (`hwdec=auto-safe`) with a Settings switch",
        "Audio tracks, subtitle tracks, external subtitle auto-load, drag-and-drop subtitles, subtitle delay/size/position/style, audio delay",
        "Aspect override, crop, zoom/pan video, rotate, deinterlace, video equaliser",
        "Resume where you left off (prompt or auto), mark as watched",
        "Screenshot (file + clipboard)",
        "Playlist panel (folder as playlist, auto-play next, shuffle, repeat, reorder, save)",
        "Mini player / PiP (floating, resizable, always-on-top option, snaps to corners)",
        "Fullscreen with auto-hiding floating controls; cursor hides after 2 s",
        "Media keys + OS now-playing via `souvlaki` (SMTC, MPRIS, MPNowPlayingInfoCenter)",
        "Prevent sleep/screensaver during video playback (Windows, Linux, macOS)",
        "Network streams via URL (http/https/HLS/DASH); `ytdl` hook off by default, opt-in with warning",
        "Audio: gapless + ReplayGain",
        "Audio: now-playing view (cover art, title/artist/album, queue)",
        "Audio: tags via `lofty`",
        "Audio: equaliser presets",
        "Create `docs/vlc-parity.md`",
    ], "The VLC-parity checklist (`docs/vlc-parity.md`) has every \"P2\" row green; 4K60 HEVC plays without dropped frames on tier-1 test machines with hwdec.",
        "PLAN.md §8 Phase 2"),
    epic("Epic: Phase 3 — Library (studio) → v0.3.0-alpha", "v0.3 — Library", "library", "P1", [
        "Roots: add/remove folders (local, external, network shares); offline drives greyed out",
        "Indexer: parallel walk, skip rules, metadata extraction (images, video via mpv, audio via `lofty`), `quick_id`, batched transactions",
        "Watcher: `notify` with debounce; incremental rescan on startup (size+mtime)",
        "Thumbnails in background, visible-first priority; RAW embedded preview; video frame at 10%",
        "Views: Timeline (with timeline rail), Folders, Albums, Smart albums, Favorites, Tags, Trash",
        "Views: Music (artists → albums → tracks), Videos (by folder, recently added, continue watching)",
        "Search + filters: query language (§7), filter chips, autocomplete, saved searches → smart albums",
        "Selection actions: add to album, tag, favorite, hide, move/copy, trash (30-day purge, restore), export",
        "Built-in smart albums: Ultrawide, Screenshots, Videos, Panoramas, Portraits, 4K+, Recently added, Large files, Continue watching",
        "SQLite schema + migrations (§6.2); disk caches (§6.3)",
        "Write `change_log` entries for every mutation",
    ], "100k-item library indexes within budget, grid scroll smooth, search ≤ 50 ms, crash-free across a forced kill during indexing (DB integrity check passes on restart).",
        "PLAN.md §8 Phase 3, §6, §7"),
    epic("Epic: Phase 4 — Organise+ → v0.4.0", "v0.4 — Organise", "organise", "P1", [
        "Duplicates & near-duplicates (exact hash, pHash + BK-tree); review screen with compare, auto-pick best, bulk resolve, space freed",
        "Similar/burst grouping (within 2 s + close pHash → stack)",
        "Live/motion photo pairing (HEIC+MOV, Google/Samsung motion photos) → play on hover",
        "\"On this day\" / memories (date-based, no AI)",
        "Map view (opt-in, network notice; offline fallback list)",
        "Compare view (2–4 images, synced zoom)",
        "Batch tools: rename patterns, convert, resize, strip metadata/GPS on export, lossless JPEG rotate",
        "Storage insights",
        "Wallpaper manager: per-monitor rules, aspect matching, rotation, shuffle, fit (Windows `IDesktopWallpaper`, macOS `NSWorkspace`, Linux per-DE adapters with feature detection)",
        "Tray icon + optional start with system for wallpaper rotation",
        "Ratings & colour labels (keyboard 0–5)",
        "XMP sidecar read/write (opt-in)",
    ], "Duplicates finder validated on a fixture set with known duplicates; wallpaper rules work on Windows, GNOME, KDE (and documented status per DE).",
        "PLAN.md §8 Phase 4"),
    epic("Epic: Phase 5 — Self-hosted sources → v0.5.0", "v0.5 — Sources", "sources", "P1", [
        "`Source` trait in `lucidra-sources`",
        "Immich: photos + personal videos, albums, favorites, timeline buckets, search; API key auth",
        "OpenSubsonic (Navidrome, Gonic, Ampache…): music, playlists, scrobble, cover art, streaming",
        "Jellyfin: movies, series, continue watching, played status sync; direct play via mpv with auth headers",
        "Credentials only in the OS keyring (`keyring`)",
        "Remote assets in the same views with source badge; filters across local + remote",
        "Offline cache: thumbnails + metadata; \"make available offline\" per album/playlist",
        "`scripts/servers/` Docker instances for testing",
    ], "Each adapter tested against a local Docker instance of the server (scripts in `scripts/servers/`), including auth failure and offline behaviour.",
        "PLAN.md §8 Phase 5"),
    epic("Epic: Phase 6 — Extensions and AI hooks → v0.6.0", "v0.6 — Extensions", "extensions", "P2", [
        "Extension = separate executable + `manifest.toml` (id, version, entry per OS, capabilities, permissions, min version, minisign signature)",
        "JSON-RPC 2.0 over stdio protocol (initialize, capabilities, run, progress, result, cancel, shutdown); file paths for large payloads",
        "Capability types: image.enhance, image.edit, image.generate, index.embed, index.faces, video.process",
        "Host UI: actions appear only when provided; results saved as new versions (version stack), originals never overwritten",
        "Reference extension `lucidra-ext-upscale` (ONNX Runtime `load-dynamic`, separate repo)",
        "Reference extension `lucidra-ext-siqe` (SIQE server client, separate repo)",
        "Extension store = static JSON index the user can add",
    ], "Installing, running, cancelling and uninstalling an extension works on all tier-1 OSes; a crashing extension shows an error card and Lucidra stays up.",
        "PLAN.md §8 Phase 6"),
    epic("Epic: Phase 7 — Lucidra Hub (sync) — design only", "v0.7 — Hub (design)", "infra", "P2", [
        "Write `docs/decisions/00xx-sync.md` with the protocol before any code",
        "Server design: Rust `axum`, self-hostable (VPS/home server, Docker image)",
        "Protocol: devices push/pull `change_log`; last-writer-wins per field with tombstones; blobs by content hash",
        "E2E encryption option; Tailscale-friendly",
    ], "Sync protocol ADR written and reviewed; no implementation until the owner says go.",
        "PLAN.md §8 Phase 7, §6.1"),
    epic("Epic: Phase 8 — Release engineering → v1.0", "v1.0 — Stable", "release", "P1", [
        "Windows: Setup exe (Inno Setup or WiX/`cargo-packager`) + portable zip; file associations; code signing when the owner provides a certificate",
        "Linux: AppImage, `.deb`, `.rpm`, Flatpak; desktop file + MIME associations + icons",
        "macOS: `.app` + `.dmg`, universal binary if feasible, signing + notarisation when credentials are provided",
        "Updater: minisign-signed `SHA256SUMS`, opt-in/disclosed check, never auto-installs without consent",
        "`cargo-packager` as default (deviate only with an ADR)",
        "Release workflow creates drafts only",
        "Release notes and \"What's new\" screen",
    ], "No explicit gate in the plan. Working gate: signed installers on all three OSes; the manual release gate in PLAN.md §11 passed; owner's explicit OK to publish.",
        "PLAN.md §8 Phase 8, §11"),
]
