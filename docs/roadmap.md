# Lucidra roadmap (mirror of the board)

> **Source of truth:** once the GitHub Project "Lucidra Roadmap" exists, the board is the source of truth for status (PLAN.md §15.1). This file is a snapshot mirror for sessions that cannot read the board; refresh it when issues are added or closed. Status here is only `Backlog` (open) or `Done` (closed).

Release-level plan for the SDLC Kit (`sdlc status`): [`roadmap.json`](roadmap.json) (draft until the owner approves it); this file stays the issue-level mirror.

Snapshot: 2026-12-06. Issues: https://github.com/AmerAlreyahi/lucidra/issues · Milestones: https://github.com/AmerAlreyahi/lucidra/milestones

## Board setup (manual, owner)

The agent's session can only use GitHub's REST API, and Projects v2 (and pinning issues) need GraphQL, so these steps are manual. About 10 minutes.

1. **Create the project.** github.com → your avatar → *Your projects* → *New project* → template **Board** → name **Lucidra Roadmap** → *Create project*. Then project ⋯ → *Settings* → *Danger zone*/*Visibility* → **Private** (the default for new user projects; confirm it).
2. **Board view only.** If a *Table* (or *Roadmap*) view tab exists next to *Board*, open its tab menu (▾) → *Delete view*. Keep only the Board view.
3. **Status columns.** In the Board view, the columns come from the built-in *Status* field. Project ⋯ → *Settings* → *Fields* → **Status** → set the options, in this order: `Backlog`, `Ready`, `In progress`, `In review`, `Done` (rename `Todo` → `Backlog`, add `Ready` and `In review`, keep `In progress` and `Done`; drag to reorder). Optionally set the board's column limit for `In progress`.
4. **Custom fields** (Settings → Fields → *New field* → *Single select*):
   - `Version`: `v0.0 Design`, `v0.1`, `v0.2`, `v0.3`, `v0.4`, `v0.5`, `v0.6`, `v0.7`, `v0.8` (as in PLAN.md §15.1). The milestones also include `v0.0.x — Spikes` and `v1.0 — Stable`, so add the options `v0.0.x Spikes` and `v1.0` too, giving every milestone a Version value
   - `Area`: `design`, `viewer`, `player`, `library`, `organise`, `sources`, `extensions`, `platform`, `release`, `infra`
   - `Priority`: `P0`, `P1`, `P2`
   - `Size`: `S`, `M`, `L`
   The same values already exist as repo labels (`area:*`, `P0`–`P2`, `size:*`) and milestones, so the board can also be grouped/filtered by *Labels* and *Milestone* without filling the custom fields by hand.
5. **Link the repo.** Open github.com/AmerAlreyahi/lucidra → *Projects* tab → *Link a project* → **Lucidra Roadmap**.
6. **Bulk-add all issues.** Either (a) in the Board view, bottom of the `Backlog` column → *+ Add item* → type `#` → *Add item from repository* (or paste `repo:AmerAlreyahi/lucidra` in the search) → select all → *Add selected items*; or (b) Project ⋯ → *Workflows* → **Auto-add to project** → *Edit* → repository `AmerAlreyahi/lucidra`, filter `is:issue,pr` (full form `repo:AmerAlreyahi/lucidra is:issue,pr`) → *Save and turn on workflow*. Note: the built-in auto-add only catches items created or updated after it is turned on, so use (a) once for the existing issues. Closed issues (#33, #34) go to `Done`.
7. **Fill fields / status.** Set `Status = Backlog` for open items (the default workflow *Item added to project* can do this), `Done` for closed ones. Set Version/Area/Priority/Size from each issue's milestone and labels (multi-select cards → bulk edit).
8. **Optional: enable `.github/workflows/add-to-project.yml`.** It is a no-op until configured. Create a **classic** PAT with the `project` scope (github.com → Settings → Developer settings → Personal access tokens → Tokens (classic)). In the repo: Settings → *Secrets and variables* → *Actions* → *Secrets* → **New repository secret** `ADD_TO_PROJECT_PAT` = the token; *Variables* → **New repository variable** `LUCIDRA_PROJECT_URL` = `https://github.com/users/AmerAlreyahi/projects/<NUMBER>` (the number is in the project's URL). From then on every new or reopened issue and every new PR is added automatically.
9. **Pin the design review issue.** Open [#32 Design review v0.0](https://github.com/AmerAlreyahi/lucidra/issues/32) → right sidebar *Pin issue* (needs GraphQL, so the agent cannot do it).

Once the board exists it is the **only** progress tracker (PLAN.md §15.1): move cards there; update this mirror when convenient.

## Labels

`area:design` `area:viewer` `area:player` `area:library` `area:organise` `area:sources` `area:extensions` `area:platform` `area:release` `area:infra` · `P0` `P1` `P2` · `size:S` `size:M` `size:L` · `epic` `spike` `design-review`

## v0.0 — Design

Milestone: https://github.com/AmerAlreyahi/lucidra/milestone/1

Design system port, design spec, all screen designs, golden snapshots, interaction specs (PLAN.md §16). Exit gate: kit port compiles with the gallery window and golden tests in CI; screens posted for owner review (staged: PR 1 = kit port + design spec + accent/logo options + Viewer and Player screens; PR 2 = Library, Organise, Settings, Sources screens) and the owner approves the designs. No feature code starts until the owner approves the designs.

| # | Title | Area | Priority | Size | Status |
|---|---|---|---|---|---|
| [1](https://github.com/AmerAlreyahi/lucidra/issues/1) | Kit port: copy OpenCircle kit into lucidra-kit and strip OpenCircle-only widgets | design | P0 | M | Backlog |
| [2](https://github.com/AmerAlreyahi/lucidra/issues/2) | Kit port: renderer-agnostic widgets for wgpu with tiny-skia fallback | design | P0 | M | Backlog |
| [3](https://github.com/AmerAlreyahi/lucidra/issues/3) | Kit port: golden snapshot harness and goldens for both themes, LTR and RTL | design | P0 | M | Backlog |
| [4](https://github.com/AmerAlreyahi/lucidra/issues/4) | Kit port: architecture tests (no drawn shadows, colours only from tokens) | design | P0 | S | Backlog |
| [5](https://github.com/AmerAlreyahi/lucidra/issues/5) | Kit gallery window (both themes, LTR and RTL) | design | P0 | S | Backlog |
| [6](https://github.com/AmerAlreyahi/lucidra/issues/6) | Design spec: docs/design/README.md | design | P0 | M | Backlog |
| [7](https://github.com/AmerAlreyahi/lucidra/issues/7) | Component spec: floating_toolbar | design | P1 | M | Backlog |
| [8](https://github.com/AmerAlreyahi/lucidra/issues/8) | Component spec: scrubber | design | P1 | M | Backlog |
| [9](https://github.com/AmerAlreyahi/lucidra/issues/9) | Component spec: media_grid | design | P1 | L | Backlog |
| [10](https://github.com/AmerAlreyahi/lucidra/issues/10) | Component spec: timeline_rail | design | P1 | S | Backlog |
| [11](https://github.com/AmerAlreyahi/lucidra/issues/11) | Component spec: filter_bar | design | P1 | M | Backlog |
| [12](https://github.com/AmerAlreyahi/lucidra/issues/12) | Component spec: info_panel | design | P1 | S | Backlog |
| [13](https://github.com/AmerAlreyahi/lucidra/issues/13) | Component spec: mini_player | design | P1 | S | Backlog |
| [14](https://github.com/AmerAlreyahi/lucidra/issues/14) | Component spec: now_playing | design | P1 | S | Backlog |
| [15](https://github.com/AmerAlreyahi/lucidra/issues/15) | Component spec: compare_view | design | P1 | S | Backlog |
| [16](https://github.com/AmerAlreyahi/lucidra/issues/16) | Component spec: empty_state | design | P1 | S | Backlog |
| [17](https://github.com/AmerAlreyahi/lucidra/issues/17) | Accent colour and logo: 3 options for the owner | design | P1 | M | Backlog |
| [18](https://github.com/AmerAlreyahi/lucidra/issues/18) | Screens: Viewer | design | P0 | L | Backlog |
| [19](https://github.com/AmerAlreyahi/lucidra/issues/19) | Screens: Player | design | P0 | L | Backlog |
| [20](https://github.com/AmerAlreyahi/lucidra/issues/20) | Screens: Library | design | P1 | L | Backlog |
| [21](https://github.com/AmerAlreyahi/lucidra/issues/21) | Screens: Organise | design | P1 | M | Backlog |
| [22](https://github.com/AmerAlreyahi/lucidra/issues/22) | Screens: Settings and first-run onboarding | design | P1 | M | Backlog |
| [23](https://github.com/AmerAlreyahi/lucidra/issues/23) | Screens: Sources (placeholder) | design | P2 | S | Backlog |
| [24](https://github.com/AmerAlreyahi/lucidra/issues/24) | Flow: Open file → view → next | design | P1 | S | Backlog |
| [25](https://github.com/AmerAlreyahi/lucidra/issues/25) | Flow: Play video → PiP → back | design | P1 | S | Backlog |
| [26](https://github.com/AmerAlreyahi/lucidra/issues/26) | Flow: Add folder → indexing progress → timeline | design | P2 | S | Backlog |
| [27](https://github.com/AmerAlreyahi/lucidra/issues/27) | Flow: Search → save as smart album | design | P2 | S | Backlog |
| [28](https://github.com/AmerAlreyahi/lucidra/issues/28) | Flow: Find duplicates → resolve | design | P2 | S | Backlog |
| [29](https://github.com/AmerAlreyahi/lucidra/issues/29) | Flow: Set wallpaper rule | design | P2 | S | Backlog |
| [30](https://github.com/AmerAlreyahi/lucidra/issues/30) | Design review PR 1: kit port, design spec, accent/logo options, Viewer and Player screens `design-review` | design | P0 | M | Backlog |
| [31](https://github.com/AmerAlreyahi/lucidra/issues/31) | Design review PR 2: Library, Organise, Settings, Sources screens `design-review` | design | P1 | M | Backlog |
| [32](https://github.com/AmerAlreyahi/lucidra/issues/32) | Design review v0.0 `design-review` | design | P0 | S | Backlog |

## v0.0.x — Spikes

Milestone: https://github.com/AmerAlreyahi/lucidra/milestone/2

mpv/iced/wgpu, images, grid, packaging smoke (PLAN.md Phase 0; runs in parallel with Phase D). Exit gate: video plays with GPU path + floating controls on Windows and Linux (macOS may use the fallback path); image spike meets the open-time budget; grid spike scrolls smoothly; written ADRs for every decision taken. Owner reviews spike results before Phase 1.

| # | Title | Area | Priority | Size | Status |
|---|---|---|---|---|---|
| [33](https://github.com/AmerAlreyahi/lucidra/issues/33) | Phase 0 task 1: workspace skeleton, LICENSE, AGENTS.md, docs skeleton, toolchain config | infra | P0 | S | Done |
| [34](https://github.com/AmerAlreyahi/lucidra/issues/34) | Phase 0 task 2: CI matrix and sdlc.json gate | infra | P0 | S | Done |
| [35](https://github.com/AmerAlreyahi/lucidra/issues/35) | Phase 0 task 3: port lucidra-kit and render the kit gallery (goldens in CI) | design | P0 | M | Backlog |
| [36](https://github.com/AmerAlreyahi/lucidra/issues/36) | Spike A: video (mpv-engine + iced/wgpu), libmpv distribution plan, ADR 0002 `spike` | player | P0 | L | Backlog |
| [37](https://github.com/AmerAlreyahi/lucidra/issues/37) | Spike B: image decode and GPU tiles `spike` | viewer | P1 | M | Backlog |
| [38](https://github.com/AmerAlreyahi/lucidra/issues/38) | Spike C: virtualised grid with 100k tiles `spike` | library | P1 | M | Backlog |
| [39](https://github.com/AmerAlreyahi/lucidra/issues/39) | Phase 0 task 7: perf harness | infra | P1 | M | Backlog |
| [40](https://github.com/AmerAlreyahi/lucidra/issues/40) | Phase 0 task 8: fixture generator | infra | P1 | S | Backlog |
| [41](https://github.com/AmerAlreyahi/lucidra/issues/41) | Phase 0 task 9: packaging smoke | release | P1 | L | Backlog |

## v0.1 — Viewer

Milestone: https://github.com/AmerAlreyahi/lucidra/milestone/3

Image viewer (PLAN.md Phase 1, v0.1.0-alpha). Exit gate: budgets for open time and next/prev met on Windows + Linux; golden snapshots for viewer UI; works with keyboard only.

| # | Title | Area | Priority | Size | Status |
|---|---|---|---|---|---|
| [42](https://github.com/AmerAlreyahi/lucidra/issues/42) | Epic: Phase 1 — Viewer (images) → v0.1.0-alpha `epic` | viewer | P1 | — | Backlog |

## v0.2 — Player

Milestone: https://github.com/AmerAlreyahi/lucidra/milestone/4

Video + audio player (PLAN.md Phase 2, v0.2.0-alpha). Exit gate: the VLC-parity checklist (docs/vlc-parity.md, created in this phase, tracking which VLC features exist) has every "P2" row green; 4K60 HEVC plays without dropped frames on tier-1 test machines with hwdec.

| # | Title | Area | Priority | Size | Status |
|---|---|---|---|---|---|
| [43](https://github.com/AmerAlreyahi/lucidra/issues/43) | Epic: Phase 2 — Player (video + audio) → v0.2.0-alpha `epic` | player | P1 | — | Backlog |

## v0.3 — Library

Milestone: https://github.com/AmerAlreyahi/lucidra/milestone/5

Indexer, timeline, search, albums (PLAN.md Phase 3, v0.3.0-alpha). Exit gate: 100k-item library indexes within budget, grid scroll smooth, search ≤ 50 ms, crash-free across a forced kill during indexing (DB integrity check passes on restart).

| # | Title | Area | Priority | Size | Status |
|---|---|---|---|---|---|
| [44](https://github.com/AmerAlreyahi/lucidra/issues/44) | Epic: Phase 3 — Library (studio) → v0.3.0-alpha `epic` | library | P1 | — | Backlog |

## v0.4 — Organise

Milestone: https://github.com/AmerAlreyahi/lucidra/milestone/6

Duplicates, wallpaper manager, map, batch tools (PLAN.md Phase 4, v0.4.0). Exit gate: duplicates finder validated on a fixture set with known duplicates; wallpaper rules work on Windows, GNOME, KDE (and documented status per DE).

| # | Title | Area | Priority | Size | Status |
|---|---|---|---|---|---|
| [45](https://github.com/AmerAlreyahi/lucidra/issues/45) | Epic: Phase 4 — Organise+ → v0.4.0 `epic` | organise | P1 | — | Backlog |

## v0.5 — Sources

Milestone: https://github.com/AmerAlreyahi/lucidra/milestone/7

Immich, OpenSubsonic, Jellyfin (PLAN.md Phase 5, v0.5.0). Exit gate: each adapter tested against a local Docker instance of the server (scripts in scripts/servers/), including auth failure and offline behaviour.

| # | Title | Area | Priority | Size | Status |
|---|---|---|---|---|---|
| [46](https://github.com/AmerAlreyahi/lucidra/issues/46) | Epic: Phase 5 — Self-hosted sources → v0.5.0 `epic` | sources | P1 | — | Backlog |

## v0.6 — Extensions

Milestone: https://github.com/AmerAlreyahi/lucidra/milestone/8

Extension host + AI hooks (PLAN.md Phase 6, v0.6.0). Exit gate: installing, running, cancelling and uninstalling an extension works on all tier-1 OSes; a crashing extension shows an error card and Lucidra stays up.

| # | Title | Area | Priority | Size | Status |
|---|---|---|---|---|---|
| [47](https://github.com/AmerAlreyahi/lucidra/issues/47) | Epic: Phase 6 — Extensions and AI hooks → v0.6.0 `epic` | extensions | P2 | — | Backlog |

## v0.7 — Hub (design)

Milestone: https://github.com/AmerAlreyahi/lucidra/milestone/9

Sync protocol ADR (PLAN.md Phase 7; design only until the owner says go). Exit gate: docs/decisions/00xx-sync.md with the protocol is written before code; no implementation until the owner says go (the plan gives no other gate for this phase).

| # | Title | Area | Priority | Size | Status |
|---|---|---|---|---|---|
| [48](https://github.com/AmerAlreyahi/lucidra/issues/48) | Epic: Phase 7 — Lucidra Hub (sync) — design only `epic` | infra | P2 | — | Backlog |

## v1.0 — Stable

Milestone: https://github.com/AmerAlreyahi/lucidra/milestone/10

Signed installers on all three OSes, docs, polish (PLAN.md Phase 8). Exit gate: the plan gives no explicit Phase 8 gate; working gate = signed installers on Windows, Linux and macOS, the manual release gate of PLAN.md §11 passed (install, open from file manager, play test set, update from previous version), and the owner's explicit OK to publish.

| # | Title | Area | Priority | Size | Status |
|---|---|---|---|---|---|
| [49](https://github.com/AmerAlreyahi/lucidra/issues/49) | Epic: Phase 8 — Release engineering → v1.0 `epic` | release | P1 | — | Backlog |
