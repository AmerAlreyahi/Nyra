# Review: glass styles (`feat/glass-styles`, dde7843..1517eef, base 6c69906)

Reviewer (read-only). Spec `docs/specs/glass-styles.md`; README `docs/design/glass-options/README.md`.

## Review

What was run:
- `cargo test -p lucidra-kit -p lucidra-core -p lucidra-app` on the branch (lavapipe): all green except
  `library::ac_ctx_6` once (a 16 ms timing assertion under load; passes alone, not this branch).
- `glass_styles_gpu` re-run 3x on the branch: 1 of 3 failed (AC-GS-7 assertion, "in smoked").
- The branch merged onto the lead's tip `dafed62` (theme clean-up) with `git merge-tree` (clean, no
  conflicts), built in a scratch copy: kit + core green, app green except the same AC-GS-7 flake
  (failed 2 of 5 runs there).
- `cargo fmt --check` clean for the committed files.

Verified, no finding:
- WGSL `Material` = 9 x vec4f = 144 bytes; `material_gpu` pushes 9 x push4 (`MATERIAL_BYTES` 144). Both sides agree.
- `shadow.w` was written 0.0 by the only writer (`material_gpu`) and read nowhere in the shader before;
  `mix_material` blends it like the rest (one style per frame, so blends are 1 with 1). No other
  primitive writes the struct. The tint slot already existed in the shader; it was fed zeros.
- Saturate runs after the frost (incl. per-channel dispersion) and before dim/tone: CSS order. Linear-light
  Rec.709 luminance (listed difference).
- Edge-burn fix: `p` and `globals.viewport` are both physical target px, so the mapping is scale-free
  (1x / 2x / fractional). Fragment `p` lies in [0.5, w-0.5], so the index stays in [0, dims) with
  `half()` rounding up; Liquid (dims == viewport) is the identity.
- Compose margin: `(2*m0+2)*2*k` is the old value at k = 0.5 and conservative at k = 1. Pyramid level 0
  stays half size; with full-res content `down_first` is a true 2x downsample (the approved spike).
- Style atomic: written by `apply` and read in `glass::draw`, both on the UI thread; the material is
  captured by value into the primitive, so the render side never reads the atomic. A u8 cannot tear.
- No pipeline on switch: `STATS.pipelines` increments in `Pipeline::new` only (gpu.rs:508); the test
  asserts it stays at one over all three styles.
- Liquid texture: `ensure_size` replaces `content` (old texture dropped) when `full_res` flips, so repeated
  switching cannot leak; resize rebuilds as before. The app has one window.
- AC-GS-6 rim: `chrome::surface` drops the rim only when `glass::available()` (enabled, wgpu, support
  known true, a backdrop, not a software adapter). `option_list::frame` keys on `frosting()`, the same
  flag that already drops its fill. Reduce transparency, tiny-skia, software adapters and surfaces with
  no backdrop keep the rim. Midnight AC-TC-4 goldens on the lead tip render on the CPU, so they are unaffected.
- The real photo context menu hides Move to Trash (`context.rs:287`).
- EN + AR strings, settings search row, the AR labels; the segmented control is the same widget and
  column as ReplayGain's.

| Severity | File:line | Finding | Rule | Evidence |
|---|---|---|---|---|
| High | crates/lucidra-app/tests/glass_styles_gpu.rs:341-344 | The AC-GS-7 assertion is flaky: "Reduce transparency draws today's flat card in smoked" fails in about 1 run in 3 (branch 1/3, merged tree 2/5). On CI with three operating systems it will turn the gate red at random. Either find which pixels differ and fix the cause, or compare only the chrome regions with a stated tolerance. | TST-01, AGENTS rule 10 (gate green) | `cargo test -p lucidra-app --test glass_styles_gpu` x3: `panicked at ...:341:13: AC-GS-7: Reduce transparency draws today's flat card in smoked` |
| Medium | docs/perf.md:579 | AC-GS-8 is not met yet. The RTX 3090 / DX12 numbers are missing (the doc says the lead adds them). On lavapipe, Smoked's glass-only cost is 1.25–1.31x, which is at the 1.3x budget or over it. | AC-GS-8, AGENTS rule 12 | perf.md "Glass styles" table and its notes |
| Medium | docs/specs/glass-styles.md:79; crates/lucidra-app/tests/glass_styles_gpu.rs | The test map promises "`sat` applied after blur", but no test proves the shader's saturate. `ac_gs_4` checks only the CPU values, and the "styles differ" check would still pass with the WGSL line removed (Smoked differs in many other ways). | TST-01 | grep: no assertion on saturation or greyness in the GPU test |
| Medium | crates/lucidra-app/src/view/settings.rs:892 | The new Settings › Appearance › Glass row has no golden. `shell-settings-appearance-*` is unchanged, so its viewport does not reach the row. There is no LTR+RTL × Daylight+Sapphire render of the segmented control with the Arabic labels. | AGENTS rule 11, DoD "goldens updated" | `git diff --stat`: no fixture changed under crates/lucidra-app/tests/fixtures |
| Medium | docs/design/glass-styles/*.png | The "goldens" are only written (`LUCIDRA_GLASS_PNG=1`) and never compared, so a later shader change that alters any style passes CI. Compare at least one crop per style against a committed PNG with a tolerance, as the other golden tests do. | TST-03 (frozen look), AGENTS rule 11 | `glass_styles_gpu.rs`: `write_png` only, no `decode_png` / compare |
| Medium | (branch) | The branch is based before the lead's theme clean-up (`dafed62`: three themes removed, Midnight OLED true black). The merge is textually clean and its tests pass apart from the flake above. Open owner question: Tinted (the default) on Midnight OLED gives a lifted navy face (tint L 0.32, strength 0.38 of #38bdf8) on a theme whose point is true black. Rebase, and list this under "Differences" or ask the owner. | ENG-10, design fidelity | `git merge-tree HEAD dafed62` clean; OKLab of #38bdf8 at L 0.32 is sRGB-linear (-0.03, 0.04, 0.15) |
| Low | crates/lucidra-app/tests/glass_styles_gpu.rs:187 | The menu test scene shows "Move to Trash / Del", which the real menu hides (owner: hidden until Lucidra's own trash). The goldens and sheets therefore show a row the app never draws. Drop the row, or list it in "Differences from the renders" as copied from the reference. The RTL menu goldens also use hard-coded English labels (`menu-photo-*-rtl-*`), so they are not what an Arabic user sees. | Design fidelity ("an unlisted difference is a bug") | `menu-photo-sapphire-rtl-smoked-crop@2x.png`: English, right-aligned, with the Trash row |
| Low | crates/lucidra-app/src/view/viewer.rs:270 | Pre-existing, not from this branch: the Viewer toolbar draws a disabled Trash button ("hidden, not dimmed"), and every viewer glass golden shows it. Raise it with the owner separately. | owner-decisions-2026-12-07 | toolbar crops in docs/design/glass-styles/ |
| Low | crates/lucidra-kit/src/glass/material.rs:367 | The test's `DAYLIGHT` is #60a5fa (the README's probe value), but the app's Daylight accent is #2563eb (`themes::accent::LIGHT`). The light goldens are stained with a stronger blue than the reference crops, and the spec does not list this difference. Use `themes::DAYLIGHT.c.accent` in the test and add the difference to the spec. | ENG-02 (one source of truth), design fidelity | themes.rs:231 vs README §3 table row 5 |
| Low | crates/lucidra-kit/src/glass/gpu.rs:637-662 | Liquid's full-size texture is freed only at the next glass frame. After switching away in Settings (no glass on screen), 15.6 MB at 2x stays until media is opened again. Flipping `full_res` also rebuilds the pyramid, although its size does not depend on `full_res`. Documented in perf.md but not marked with a `ponytail:` comment where it lives. | AC-GS-3 ("freed on switching away"), AGENTS ponytail | `ensure_size` runs only from `Primitive::prepare` |
| Low | crates/lucidra-kit/src/chrome.rs:104-117 | The rim is dropped whenever `available()` is true, even if the glass then draws nothing for the frame (`begin` returns false: video before its first frame, image not uploaded). For those frames the flat face shows without its edge. Accept it with a `ponytail:` note. | ENG-10 | gpu.rs:745-760 `return false` paths, then `frame.ok = false` |
| Low | crates/lucidra-app/tests/glass_styles_gpu.rs:384 | The AC-GS-6 check is `d > 0.0`, so a single differing pixel passes. `option_list::frame`'s rim removal (dropdowns on glass) has no test. | TST-01 | test source |
| Low | crates/lucidra-app/src/settings_search.rs:61 | `Spot` scroll fractions were not re-tuned after a section was inserted above Density (Language 0.72 and Motion 0.86 now land a little higher). INDEX lists Glass after Density, while the dialog shows it before. | ENG-10 | settings_search.rs:144-165 vs settings.rs:948 |
| Low | crates/lucidra-kit/src/chrome.rs:68-74 | A test-only `KEEP_RIM` atomic is read on every surface draw in release builds. The cost is negligible and it follows the `force_support` precedent, but it is an extra public test hook. | ARC-12 | — |
| Info | crates/lucidra-kit/src/glass/material.rs:233 | Tint colours lie outside sRGB for most accents (Daylight L 0.92 → linear blue 2.36; Sandstone light → red 1.5) and are clipped per channel. The goldens match the crops, so this is the approved look. Contrast was measured only on Sapphire and Daylight; a one-line contrast assertion per theme would cover Rose, Sandstone, Emerald and Amethyst. | — | python OKLab check in review session |

Commits: one logical change each, conventional messages; trailers per the AGENTS.md GIT-01 exception.

**fix first** (the flaky AC-GS-7 assertion; then the real-GPU numbers, the sat proof, and the Settings-row goldens before the owner PR).

## Break

Breaker (read-only on source; nothing committed). Linux (WSL2), Mesa lavapipe, debug test build.
Harnesses: `/tmp/claude-1000/-home-az-work-MainHub-Apps-lucidra/9fb10524-da88-409d-b061-a668d2c32ee2/scratchpad/breaker-gs/zz_break_gs.rs` (branch HEAD 1517eef exported to `/tmp/claude-1000/-home-az-work-MainHub-Apps-lucidra/9fb10524-da88-409d-b061-a668d2c32ee2/scratchpad/breaker-gs/tree`, plus a scratch-only
`glass::material::TODAY` knob = Liquid's material at half size, i.e. today's behaviour) and
`/tmp/claude-1000/-home-az-work-MainHub-Apps-lucidra/9fb10524-da88-409d-b061-a668d2c32ee2/scratchpad/breaker-gs/base/crates/lucidra-app/tests/zz_break_base.rs` (base 6c69906). Each tree built into its own
`CARGO_TARGET_DIR` (see the process finding). Raw output: `/tmp/claude-1000/-home-az-work-MainHub-Apps-lucidra/9fb10524-da88-409d-b061-a668d2c32ee2/scratchpad/breaker-gs/*.txt`, crops `/tmp/claude-1000/-home-az-work-MainHub-Apps-lucidra/9fb10524-da88-409d-b061-a668d2c32ee2/scratchpad/breaker-gs/png/`, `/tmp/claude-1000/-home-az-work-MainHub-Apps-lucidra/9fb10524-da88-409d-b061-a668d2c32ee2/scratchpad/breaker-gs/detail/`.

What held (no finding):
- **3000 style switches** with a frame each (1440×900 1x), modes: cycle T→L→S on one photo; the same
  with the backdrop changing every frame (video-like); "chaos" (random style + Reduce transparency +
  light/dark + Arabic/RTL every frame). RSS flat (+4 / −8 / +2.5 MB over 3000 frames; on lavapipe GPU
  memory is host RSS, so a texture leak would show). `STATS.pipelines` stays 1. No panic.
- **Sizes** (Tinted → Liquid → Smoked → Tinted): 1×1, 1×1@3x, 320×240@3x, 8000×200, 7680×4320@1x,
  3840×2160@2x, 2560×1440@3x all draw. Liquid at 8K: content texture 132.7 MB vs 33.2 MB (+99.5 MB, as
  documented). 0×0 and 900×8400 px panic inside iced's offscreen harness texture
  (`iced_wgpu.offscreen.source_texture`, limit 8192), before any glass code: a harness limit, not this
  branch; `prepare` already skips a 0-size target.
- **Hostile `[appearance] glass`**: `""`, `1`, `true`, `1e308`, a date, an array, a table, `"Liquid"`,
  `"LIQUID"`, `" liquid"`, NUL, Arabic, RTL-override, a 10 MB string: all load as Tinted with the rest of
  the file kept (`found File`), and save back as `"tinted"`. A duplicate `glass` key makes the whole file
  Corrupt (TOML rule; the existing `.corrupt` copy path). Case-sensitive by design (spec: unknown → tinted).
- Steady per-frame cost (re-measured, see the Medium below): every style equals today's.

| Severity | Steps to reproduce | Expected | Actual | Evidence |
|---|---|---|---|---|
| High | Render the Viewer (Mountains / CityNight, 1440×900 @2x) in Liquid twice: once as built (content texture at window size) and once with the same material at half size (`TODAY` knob). Diff the two frames. | AC-GS-3: Liquid = the approved spike, whose difference from today (README §1.1) is the full-resolution backdrop ("refracted detail at the edge is soft and smeared, vertical streaks in the frost"). Full-res should visibly change the face/edge. | The two 2880×1800 frames are identical to within rounding: bright photo mean \|d\| 0.000, max 1/255; night mean 0.001, max 5/255 in 25 channels. The compose still reads the **≤ 1024 px backdrop copy** (`BACKDROP_MAX`, `Source::Image`), and pyramid level 0 stays half size, so composing it at window size adds no detail. Liquid is therefore today's look + the edge fix + no ring, while it pays +15.6 MB at 2x (+99.5 MB at 8K) and the largest switch hitch (below). Either feed the full-resolution level (the spike composed the media at full resolution) or drop `full_res` and tell the owner. | `brk_liquid_detail`; `/tmp/claude-1000/-home-az-work-MainHub-Apps-lucidra/9fb10524-da88-409d-b061-a668d2c32ee2/scratchpad/breaker-gs/detail/liquid-{full,half}-{bright,night}.png`; content_bytes 20 736 000 vs 5 184 000 confirms the knob |
| Medium | `docs/perf.md` "Glass styles" table, made by `measure()` in `glass_styles_gpu.rs`. Every kind has its own `State` with its own image handle, taken round-robin. | Rows measure what they are labelled. | The "Still photo" row is a frame whose **backdrop just changed** (the previous frame was another kind's handle) **and** whose style switched; the "Backdrop changing every frame" row takes `a` after `a` on even i, so best-of-48 picks the **unchanged** frames. Hence "changing" (17.6 ms) < "still" (28.1 ms) at 1x. Clean re-measure (one State for the switch/still loop; a separate a/b loop for changing; best of 48 interleaved; this machine): **still 2x** flat 28.1, today 35.3, Tinted 35.4, Liquid 35.2, Smoked 35.4 ms (all 1.00×); **backdrop changing 2x** flat 30.5, today 47.1, Tinted 47.5 (1.01× frame, 1.02× glass part), Smoked 47.5 (1.01× / 1.02×), **Liquid 52.0 (1.10× frame, 1.30× glass part)**; 1x changing: Tinted 1.05×, Smoked 0.99×, Liquid 1.06× of today's glass part. So Smoked is well inside 1.3× (the Review's 1.25–1.31× came from the confounded rows), and the doc's "a changing backdrop (video) shows no style above today's" is wrong for Liquid. | `brk_perf`; `/tmp/claude-1000/-home-az-work-MainHub-Apps-lucidra/9fb10524-da88-409d-b061-a668d2c32ee2/scratchpad/breaker-gs/perf.txt` |
| Medium | Contrast of the chrome labels over the glass face, 9 themes × 3 styles × {bright Mountains, night CityNight, solid white, solid black}, bottom toolbar and title pill, 1x; background = glyph-free face pixels (7×7 luma range ≤ 10), WCAG ratio against `text` / `text_sub`. | Text ≥ 4.5:1 (the title pill's "3 / 128" is `text_sub` text); icons (`text_sub`) ≥ 3:1. | `text` is fine everywhere (worst 5.37, Liquid/Graphite/white). **`text_sub` < 4.5:1** in 17/36 Tinted, 18–23/36 Liquid, 0/36 Smoked combos per part. Worst: Liquid Graphite over white **2.66** (icons below 3:1 also Midnight 2.80, Amethyst 2.92 over white; title Graphite over the bright photo 2.94). Default Tinted over the bright photo: title "3 / 128" 3.53 (Graphite) – 4.33 (Titanium), every dark theme < 4.5. Sandstone Tinted (orange stain): 4.75 bright, 4.53 night, **4.47 over black**; Daylight Tinted 4.44 over black; Midnight over black 5.35–5.81 (all styles). Smoked worst 4.56. Not caused by this branch (Liquid = today's material, Tinted improves it), but the default still fails 4.5 for the position text. Owner question: a lighter `text_sub` on glass, or Smoked-like darkening for the title pill. Measured on the branch's themes; recheck after the merge (Midnight true black). | `brk_contrast`; `/tmp/claude-1000/-home-az-work-MainHub-Apps-lucidra/9fb10524-da88-409d-b061-a668d2c32ee2/scratchpad/breaker-gs/contrast.txt`; e.g. `/tmp/claude-1000/-home-az-work-MainHub-Apps-lucidra/9fb10524-da88-409d-b061-a668d2c32ee2/scratchpad/breaker-gs/png/title-bright-graphite-Liquid.png`, `/tmp/claude-1000/-home-az-work-MainHub-Apps-lucidra/9fb10524-da88-409d-b061-a668d2c32ee2/scratchpad/breaker-gs/png/bar-white-graphite-Liquid.png`, `/tmp/claude-1000/-home-az-work-MainHub-Apps-lucidra/9fb10524-da88-409d-b061-a668d2c32ee2/scratchpad/breaker-gs/png/bar-night-sandstone-Tinted.png` |
| Medium (pre-existing, not this branch) | Resize storm over a photo with glass on: 400–1200 frames, each a new random window size (200–2000 × 120–1220). | Memory bounded, as with two alternating sizes. | RSS grows ~0.8 MB per distinct size without a plateau: Liquid 129 → 1101 MB after 1200 sizes; Tinted the same rate; flat (Reduce transparency) plateaus at ~248 MB; two alternating sizes stay at ~250 MB. The base commit 6c69906 shows the same (127 → 812 MB after 800), so the glass styles did not cause it. Not malloc's mmap threshold (`MALLOC_MMAP_THRESHOLD_` fixed: same growth). Possibly lavapipe-only (per-size driver state); **only a real GPU can tell**: drag-resize the Viewer window for 30 s on the RTX 3090 and watch dedicated GPU memory / process memory. | `brk_resize` (BRK_STYLE=liquid/tinted/flat), `brk_resize_base` |
| Low | Same photo @2x: switch styles one frame at a time (`brk_switch_trace`). | AC-GS-8: no hitch (< 16 ms) on a switch. | Tinted ↔ Smoked: no rebuild, 0 ms extra. **Entering Liquid**: +18–24 ms on lavapipe (new 2880×1800 texture + pyramid, regions re-blurred at full size, 1.13 M px); leaving Liquid +13 ms; and the **next** style change after leaving Liquid re-blurs the whole target (+8 ms, 5.18 M px), because after `ensure_size` only that frame's regions are valid and the other style's larger reach is not contained. At 1x: +3–6 ms. On the RTX this should be ~1–2 ms: the lead should time the switch frame there. | `/tmp/claude-1000/-home-az-work-MainHub-Apps-lucidra/9fb10524-da88-409d-b061-a668d2c32ee2/scratchpad/breaker-gs/switch-trace.txt`; `brk_perf` "first-after-switch" column |
| Low | Liquid at 7680×4320, then Reduce transparency on, then Tinted, then 21 flat frames. | AC-GS-3: full-size texture freed on switching away. | RSS stays 411 MB (Tinted with glass: 316 MB) until a glass frame draws again, then drops to 316 MB. Confirms the Review's Low with numbers (~95 MB held at 8K). | `brk_liquid_kept` |
| Medium (process) | Another agent builds a merged scratch tree (`scratchpad/merged`, 9 themes) with `CARGO_TARGET_DIR` = this worktree's `target/`. Cargo hashes workspace members by relative path, so the two trees' artifacts collide and a newer artifact counts as fresh. | Results from the worktree's target come from the worktree's sources. | A build of mine in the worktree linked the merged tree's kit: `THEMES` had 9 entries at run time while `themes.rs` here has 12. Any test numbers or flake rates taken from that target after ~18:40 may come from mixed sources (incl. the AC-GS-7 flake counts). Give each tree its own target dir. | `/proc/<pid>/environ` of the other cargo: `CARGO_TARGET_DIR=.../agent-a6caa02506b2b4198/target`; panic message listing 9 theme ids |

Only a real GPU can show: the switch-frame time and the Liquid allocation on DX12; whether the resize
growth exists outside lavapipe; the steady cost ratios (lavapipe has no real bandwidth limits, so
Liquid's full-size compose may cost relatively more on a GPU, or less); video at 4K through
`Source::Video` (not exercised here: the harness has no video surface).

**7 open** (1 High, 3 Medium of which 1 pre-existing, 1 Medium process, 2 Low).

## Fixes

Branch `feat/glass-styles`, merged with `dafed62` and `90a678b` first. All measured on a clean own target dir.

| Finding | Commit | Test / evidence |
|---|---|---|
| Break High: Liquid's full-size texture had no effect (compose read the <= 1024 px copy) | `b7810a6`, then **superseded by the owner's decision (B), see "Re-review fixes"**: the full-resolution mode is removed | `ac_gs_1_3_styles_differ_and_liquid_composes_at_full_resolution`: Liquid forced to the half-size path vs full on a 6 px checker photo: 893 px differ by 3+ (worst 8) vs 3 px (worst 3) with the fix off; fails with `Slot::backdrop` ignoring `full` |
| Review blocker: AC-GS-7 flaky | `1410bc8` | cause: a frame read back before the renderer settled (the whole frame once differed, max 242, 1 run in 20 on the old tree; the second frame is never the settled one: `draw_state` needs 3). `draw_state` now draws until two frames in a row agree; AC-GS-7 is byte-exact again. 20 of 20 runs of `ac_gs_5_6_7_*` pass (16.3-16.7 s each) |
| `perf.md` mismeasured | (docs), redone again for the drop | `measure()` rewritten (one kind at a time, still = same photo, changing = alternating photos, median, best of 3, "today" = half-size path); table redone with frame and glass ratios; agrees with the breaker's |
| Saturate step untested | `1410bc8` | `ac_gs_4_smoked_saturates_the_frosted_backdrop`: chroma at sat 0.0 < 0.8 < 1.0 under the toolbar (`glass::force_sat`); a shader without the step gives equal chroma |
| Settings Glass row has no goldens | `58ca4d2` | `ac_gs_1_settings_glass_row`: Daylight + Sapphire, LTR + RTL (Arabic labels), plus Midnight (Smoked selected). The dialog scrolls, so the row is rendered on its own (`view::settings::glass_section`) |
| Renders only written, never compared | `1410bc8` | `ac_gs_renders_match_their_goldens` compares 84 crops (tolerance: a channel > 6 off, 1 pixel in 500) where `goldens_comparable()` |
| Liquid's texture held until the next glass frame | `b7810a6`, moot after the drop | same test: switching to Tinted with Reduce transparency (no glass drawn) leaves `content_bytes == 0`; fails with `trim` disabled. The pyramid is kept (`ensure_size` only remakes it on a resize) |
| Menu scene: Trash row, English labels in RTL | `1410bc8` | no Trash row; Arabic labels (the app's own where it has them) in the RTL menu and player renders |
| Daylight test accent `#60a5fa` | `1de75e0` | `material.rs` tests use `themes::DAYLIGHT.c.accent` / `SAPPHIRE` |
| Rim dropped when glass draws nothing | `1de75e0`, **reverted in the re-review commit** | the `false` arm was unreachable when the rim is left out (`glass::available` already implies every condition `draw` returns false on), so the code was dead and had no test. Replaced by a `ponytail:` note at the rim: a video before its first frame (`begin` fails in `prepare`) shows the fill without the 1 px rim for those frames |
| AC-GS-6 weak (`d > 0.0`) | `1410bc8` | now >= 50 px differ by 4+ with the rim kept and 0 without. The dropdown frame (`option_list::frame`) is not covered: its style closure is private (ponytail: add a pure helper if it regresses) |
| Settings search order / scroll | `58ca4d2` | INDEX now Motion, Reduce transparency, Glass, Density, Size (the dialog's order); `Spot::at` re-estimated (ponytail: eyeballed, not measured) |
| `KEEP_RIM` in the shipped path | `1de75e0` | ponytail note (one relaxed load per surface per frame) |
| `ensure_size` "freed at next glass frame" | `b7810a6` | comment rewritten: `trim` frees on the switch |
| Owner: Midnight defaults to Smoked (new AC-GS-9) | `1781807` | `ac_gs_9_*` in core and app; goldens `shell-gs9-glass-midnight`, Midnight renders in `docs/design/glass-styles` |
| Out of scope | | `text_sub` contrast on glass across themes, the Viewer's dimmed Trash button, the resize-storm memory growth (all older than this branch) |

Open: Liquid entering costs one slow frame on lavapipe (+6 ms at 1x, +18 ms at 2x; breaker) against the "no frame hitch" line; to confirm on the RTX 3090.

## Re-review

Fix commits `d6b5ed0..26c2e30` (b7810a6, 1de75e0, 1781807, 58ca4d2, 1410bc8, 26c2e30), reviewer, read-only. Ran
`cargo test -p lucidra-kit -p lucidra-core -p lucidra-app` on its own target dir: all green
(`glass_styles_gpu` 5 tests, 147 s on lavapipe in a debug build; `library::ac_ctx_6` failed once
under parallel load and passed on the rerun; that test is not part of this branch). A probe test in
a throw-away copy of HEAD (now deleted) compared Liquid with `force_half_res(true)`, whole frame at
2880x1800, on the real mock photos.

| Severity | File:line | Finding | Rule | Evidence |
|---|---|---|---|---|
| Medium | crates/lucidra-kit/src/glass/gpu.rs:683 | `release_full` drops `image`, `content`, `first_bind` and `glass_bind`, but it keeps `compose_bind`. That bind group holds a view of the window-sized photo (gpu.rs:825, binding 2), so the photo texture stays alive until the next glass frame. That is the case the fix was written for (Reduce transparency, a page without glass). The test cannot see this: it reads `STATS.content_bytes`, and `release_full` sets that counter to 0 itself. | AC-GS-3, TST-01 | wgpu bind groups keep their resources alive. Fix: `self.compose_bind = None;` in `release_full`, and count the photo's bytes in `STATS` (or add an `image` gauge) so the test proves both textures are gone. |
| Medium | crates/lucidra-app/tests/glass_styles_gpu.rs:556, crates/lucidra-kit/src/testing/golden.rs:16, .github/workflows/ci.yml:51-57 | The fix "Renders only written, never compared" holds only on a local machine. `goldens_comparable()` is Linux-only. The Linux gate runners have no wgpu adapter: no Mesa Vulkan driver is installed and `LUCIDRA_REQUIRE_GPU` is not set, so `gpu_test` skips. The comment "(Linux and macOS CI)" is wrong: CI never compares the 84 crops. | VER-01, TST-03 | Run 48996035766: `ac_chrome_glass_on_the_gpu` finishes in 0.01 s on ubuntu-22.04 and 0.04 s on ubuntu-latest (skipped), against 11 s on macOS and 15 s on Windows. Fix: add `mesa-vulkan-drivers` and `LUCIDRA_REQUIRE_GPU=1` to the Linux gate, or fix the comment and say "local only" in the Fixes table. |
| Medium (owner) | crates/lucidra-app/src/viewer.rs:120, docs/specs/glass-styles.md AC-GS-3 | Liquid now composes the screen-sized level. When the Screen stage is on screen, that is what the window shows, so it matches the spike's "full resolution" in principle (at Full-stage zoom the glass reads the upscaled screen level; this is documented). **On real photos the difference is not visible:** Mountains max 2/255 (0 px off by 3 or more), Sunset max 1/255, CityNight 41 px of 5.18 M off by 6 or more (point lights, max 33). Only the synthetic 6 px full-contrast checker shows 893 px, worst 8. The reason: pyramid level 0 stays at half size, so the frost, which is most of the face, is identical, and only the refraction at the rim reads the full texture. The cost is +3.9 / +15.6 MB of content texture plus a screen-sized photo texture (up to about the same again), 1.17-1.19x of the frame while the backdrop changes (video), and the switch hitch. Plainly: the condition the owner set ("really composes at full resolution") is technically met, but it buys nothing anyone will see. | AC-GS-3, AC-GS-8, AGENTS performance rule | Probe `rr_probe_liquid_full_vs_half`: bright mean 0.0077, max 2; night mean 0.0104, 70 px off by 3 or more; sunset mean 0.0070, max 1. Owner choice: keep it, or drop `full_res` (Liquid = today + edge fix + no ring, no extra memory). |
| Low | crates/lucidra-kit/src/chrome.rs:136-153 | Fixes row "Rim dropped when glass draws nothing" has no test. The evidence is the code. Nothing fails if the `false` branch stops drawing the rim. | TST-01 | `rg` finds no test that draws a `Surface` where `glass::available` is true and `glass::draw` returns false. |
| Low | crates/lucidra-kit/src/glass/mod.rs:240, :249 | `HALF_ONLY` and `FORCE_SAT` are test hooks in the shipped path, not `cfg(test)`. They cannot be: the integration tests use them across crates. Cost: one relaxed load per `full_res()` call and one per glass draw, which is negligible. Unlike `KEEP_RIM`, neither has a `ponytail:` marker. | ENG-11 | `KEEP_RIM` (chrome.rs:69) has the marker; these two say only "Test hook". |
| Low | crates/lucidra-app/src/view/settings.rs:799-803 | `glass_section` was inserted under `appearance()`'s doc comment. rustdoc now attaches the Appearance page text to `glass_section`, and `appearance` has no doc. | ENG-05 | Lines 799-801 (Appearance) run straight into 802-803 (Glass) above `pub fn glass_section`. |
| Low | crates/lucidra-app/src/app.rs:2509 | The AC-GS-9 app test mutates `dark_theme` directly and reads `glass_style()`. It never sends `Message::DarkTheme` or `OsTheme` and never checks `glass::style()`, the value the kit draws with. The code is right (`apply()` runs at the end of `update` and in `view`), but a Midnight to Sapphire switch through messages is not proven. | TST-01 | `update` tail app.rs:648, `view` mod.rs:45. |
| Low | crates/lucidra-core/src/settings.rs:102 | A settings file saved by the earlier build of this branch always has `glass = "tinted"`, and that now reads as a choice, so Midnight stays Tinted. `origin/main` never had the field, so only the owner's test installs from this branch's artifacts are affected. Mention it in the manual test script (delete the line, or pick Smoked once). | AC-GS-9 | `git grep "pub glass" origin/main`: none. |
| Low | crates/lucidra-app/tests/shell.rs (`ac_gs_1_settings_glass_row`), tests/glass_styles_gpu.rs `Goldens::put` | Two more hand-written golden compares (24/ch at 1 in 1000, and 6/ch at 1 in 500) next to `testing::golden::compare`. Neither writes `LUCIDRA_GOLDEN_OUT` on a failure, so CI's golden-diff artifact stays empty for them. It is the existing `check_midnight` pattern. | ENG-03 | golden.rs:75-100 |
| Low | git: 1de75e0, b7810a6 | 1de75e0 mixes the rim fix and the test-accent change. b7810a6 lands the fix without its test (the test came later, in 1410bc8). Moot after the squash-merge. No AI trailers. | GIT-03 | `git log d6b5ed0..HEAD` |
| Low | crates/lucidra-app/src/settings_search.rs:60-66 | `Spot::at` 0.84 / 0.92 / 0.98 are eyeballed but marked `ponytail:`. Low real risk: these are the last three rows of Appearance, so any fraction of 0.84 or more snaps into the bottom viewport, and the row is highlighted. It breaks only if rows are added below them. | ENG-11 | The INDEX order now matches the dialog. |
| Info | crates/lucidra-app/tests/glass_styles_gpu.rs:82-107 | Flake fix: test-only, capped at 9 frames, then `assert!(n < 8, "the frame never settled")`. It cannot loop forever. Animated content (video, a fade) would fail loudly, not hang. The Viewer scenes are still. | TST-02 | Code read. |
| Info | crates/lucidra-kit/src/glass/gpu.rs:515, 671-673 | `trim` is the right hook: iced_wgpu 0.14 calls it after every frame (`lib.rs:154` `engine.trim` → `primitive::Storage::trim`). It acts only on the Liquid→other edge, there is no rebuild on the next glass frame beyond the half-size content texture, and the pyramid is rebuilt only when the size changes. No test proves the pyramid is kept (no `STATS` counter for it). | AC-GS-3 | Code read. |
| Info | tests/glass_styles_gpu.rs:621-626 | A tolerance of 6/channel at 1 pixel in 500 catches a style swap, a lost edge fix, or a returned ring (a ring is about 1.5 % of a toolbar crop). It would miss a drift below 6 levels (for example `sat` 0.8 → 0.9). Adequate. Runtime 147-205 s in debug on lavapipe. The gate job has no `timeout-minutes` (6 h default), so it fits, and today it runs only on macOS and Windows (no goldens there). | TST-03 | Local runs. |

fix first

## Re-review fixes

Merged `d1f9211` (owner: drop Liquid's full-resolution mode) first.

| Finding | Commit | Test / evidence |
|---|---|---|
| Owner: drop full_res (option B) | re-review commit "drop Liquid's full-resolution mode" | `full_res`, `Style::full_res`, `force_half_res`, the screen-sized `Slot::backdrop(full)`, `ensure_size`'s flag and `Pipeline::trim`/`release_full` removed. `ac_gs_1_3_styles_differ_and_liquid_adds_no_memory` asserts every style (Liquid too) holds only the half-size content texture. The Liquid full-vs-half test and the free-on-switch test are gone with the code. Spec AC-GS-3 and the decisions list, `perf.md` updated (Liquid is the baseline) |
| Medium: `release_full` kept `compose_bind` (the photo texture stayed alive) | moot | the function is removed; no screen-sized photo texture exists any more |
| Medium: the golden compare never runs on CI (no wgpu adapter on the Linux gate) | **not done by me: CI is outside my area** | needs the lead: add `mesa-vulkan-drivers` (lavapipe) to the Linux gate job(s) in `.github/workflows/ci.yml` and set `LUCIDRA_REQUIRE_GPU=1` there. The test comment now says the truth: the compare runs on Linux only (`golden::enabled`), not macOS. Debug cost on lavapipe: `glass_styles_gpu` about 143 s |
| Low: no test for the rim fix | removed | the code was unreachable (see the Fixes table row); no test can reach it |
| Low: ponytail markers on the hooks | re-review commit | `HALF_ONLY` is gone; `FORCE_SAT` has the marker |
| Low: `glass_section` under `appearance()`'s doc | re-review commit | doc moved back above `appearance` |
| Low: AC-GS-9 app test sent no messages | re-review commit | now `Message::Mode`, `DarkTheme("midnight")`, `Glass(..)`, `DarkTheme("sapphire")`; asserts `glass_style()` and the new `State::kit_glass()` (what `apply` hands the kit). `glass::style()` itself is not read: it is process-wide and every test's `apply` sets it, so it would race |
| Low: two hand-written golden compares | re-review commit | both use the new `testing::golden::compare_at` (the kit's shared compare: 24 per channel on 0.1 % of the pixels, writes `LUCIDRA_GOLDEN_OUT` on a failure). Looser than my own 6 per channel on 0.2 %; a returned ring or a lost edge fix is still far above it |
| Low: settings saved by an earlier build of this branch hold `glass = "tinted"` (reads as a choice: Midnight stays Tinted) | docs | only test installs from this branch's artifacts: for the manual test, delete the `glass` line from `settings.toml` or choose Smoked once |
| Low: commit hygiene (1de75e0 mixed, b7810a6 without its test) | n/a | squash-merge |


## Re-break

Breaker, read-only on source, nothing committed. Linux (WSL2), Mesa lavapipe, debug builds, each tree in
its own `CARGO_TARGET_DIR`. The brief targeted `26c2e30`; while I worked, `50dca81` (owner option B:
Liquid's full-resolution mode dropped) and `5c7b5a3` (CI runs the glass GPU tests on lavapipe) landed.
Items 1-2 below were measured on `26c2e30` and are closed by `50dca81`; everything marked "open" was
re-checked on `5c7b5a3`. The box was shared with another project's builds (load 6-36 throughout),
so timings are noisy and given as ranges or minima.
Scratch: `/tmp/claude-1000/-home-az-work-MainHub-Apps-lucidra/9fb10524-da88-409d-b061-a668d2c32ee2/scratchpad/breaker-gs2/` (`tree/` = 26c2e30 + harness `crates/lucidra-app/tests/zz_break_gs2.rs`
+ a scratch-only `BRK_GPU`/`BRK_HELD` probe in `Pipeline::trim`; `clean/` = 26c2e30; `head2/` = 5c7b5a3; raw
output `*.txt`, images `png/`, `gout/`).

What held:
- **AC-GS-9, app** (`brk2_gs9_app`, 5c7b5a3 logic unchanged): System mode with Midnight as the dark
  theme: OS light → Daylight/Tinted, OS dark → Midnight/Smoked, OS None → Midnight/Smoked; Mode
  Light/Dark and Midnight ↔ Sapphire all switch the kit's style on the same update (`apply` at the end
  of `update`). Nothing writes `glass` without a `Message::Glass`: theme, mode and OS flips leave it
  `None`, and a default save has no `glass` line.
- **AC-GS-9, hostile `[appearance] glass` on a Midnight dark file** (`zz_brk2_settings.rs`): absent,
  `""`, `"null"`, `"none"`, `"None"`, `false`, `0`, `[]`, `{}`, `"SMOKED"`, `"Smoked"`, `"TINTED"`,
  `"liquid "`, `"aurora"` → unset, Smoked in use, and the line is dropped on save (`found File`). The
  three valid words load as that choice and save back. A duplicate key makes the file Corrupt (the
  existing `.corrupt` path; theme then Sapphire/Tinted). A file saved by the build before `1781807`
  (`glass = "tinted"`) reads as a choice: Midnight stays Tinted (already documented in the Fixes).
- **Switch storms** (`brk2_trim_storm`: every second step enters or leaves Liquid, 1 in 4 toggles Reduce
  transparency, 1 in 5 resizes among 3 sizes; after each step the first frame is compared with the
  settled frame of the same state): 26c2e30 1x 2000 steps, 1x+resize 2000, 2x+resize 600; 5c7b5a3
  1x+resize 1500. No panic, `STATS.pipelines` stays 1, **no first frame after a switch differs from the
  settled one (0 px by 3+)**, RSS bounded (26c2e30: 239 → 251 MB; with resizes 239 → 299 MB, oscillating
  289-322, no trend; 5c7b5a3 with resizes 234 → 275 MB). On 5c7b5a3 every style holds exactly the
  half-size content texture.
- **No switch hitch on 5c7b5a3** (`brk2_switch_trace`, best of 12 per transition, fit layout):
  1x Tinted→Liquid 10.0 ms vs Tinted steady 10.6, Smoked→Liquid 10.8 vs 10.7; 2x Tinted→Liquid 34.7 vs
  34.3, Smoked→Liquid 36.8 vs 35.9. The +10-12 ms (1x) / +24-29 ms (2x) entering Liquid on 26c2e30 is gone.
- **Perf (AC-GS-8)**, 26c2e30, the Tinted/Smoked/half-size paths 5c7b5a3 still runs. Interleaved (blocks of
  8 frames rotating over the kinds, median of 48, best of 3, load 16-18), 2x: today 43.5 / Tinted 43.4
  (1.00x frame) / Smoked 41.8 (0.96x) still; changing 55.6 / 55.1 (0.99x) / 57.1 (1.03x). 1x changing:
  Tinted 1.02x, Smoked 1.03x. The builder's own `ac_gs_8` on the same box (load 16-18): 2x changing
  Tinted 0.92x, Smoked 1.01x; still ratios of the glass part swing 0.55x-1.50x because each kind is
  measured in its own block and the load drifts between blocks. Within that noise this confirms the
  table in `docs/perf.md` (Tinted and Smoked within a few % of Liquid, far inside 1.3x); that table
  needs the quiet box it says it was taken on.
- **Flakes, 26c2e30, 10 runs each** (`/tmp/claude-1000/-home-az-work-MainHub-Apps-lucidra/9fb10524-da88-409d-b061-a668d2c32ee2/scratchpad/breaker-gs2/flake.txt`): `shell ac_gs` 10/10 (0.4-0.5 s), app
  lib `ac_gs` 10/10 (0.2-0.3 s), core `ac_gs` 10/10 (0.1-4.1 s), kit `ac_gs` 10/10 (0.2-0.3 s),
  `glass_styles_gpu` (all five tests) **9/10** (132-181 s per run): see the High below.

Closed by `50dca81` (measured on 26c2e30; recorded for the owner's decision, no action):
1. Liquid full vs half (`force_half_res`), whole frame and toolbar bands, 1x and 2x, the test layout
   and a fit layout whose level is the window's size: bright photo **no visible change** (max 2/255,
   0 px off by 3+); night photo 6-7 % of toolbar px off by 3+, mean 0.65/255, max 14-43 (point lights);
   fine detail (synthetic text strokes, 2 px checker, noise) 17-46 % of toolbar px off by 3+, mean
   1.1-5.1/255. Side by side at 1:1 the bars are indistinguishable
   (`/tmp/claude-1000/-home-az-work-MainHub-Apps-lucidra/9fb10524-da88-409d-b061-a668d2c32ee2/scratchpad/breaker-gs2/png/detail-2x-fit-night-full-over-half.png`,
   `/tmp/claude-1000/-home-az-work-MainHub-Apps-lucidra/9fb10524-da88-409d-b061-a668d2c32ee2/scratchpad/breaker-gs2/png/detail-2x-fit-text-full-over-half.png`). This supports option B.
2. `Pipeline::trim` freed the content texture but not the window-sized photo (the re-review's Medium,
   now with numbers): 3840x2160 @2x with a 7680x4320 level, Liquid → Reduce transparency + Tinted: RSS
   914 → 787 MB and stayed there over 4 flat frames (`BRK_HELD` = the photo still bound in
   `compose_bind`); the next glass frame dropped it to 694 MB. Also: entering Liquid cost +10-12 ms (1x)
   and +24-29 ms (2x), more than the +6/+18 quoted, because it now also uploaded the screen-sized
   photo; `perf.md`'s "up to the same again" for that photo was low (a non-JPEG screen level is up to
   < 2x the fit size per side, `decode.rs` `halve_to`: a 5000x3125 PNG in a 2880x1800 window stays
   5000x3125, 62.5 MB); and Liquid on snapshot-backed glass (menus over the library, the floating
   player) still read the <= 1024 px snapshot while paying the full-size texture. All removed with the code.

| Severity | Steps to reproduce | Expected | Actual | Evidence |
|---|---|---|---|---|
| High | On 5c7b5a3: `LUCIDRA_REQUIRE_GPU=1 LUCIDRA_GOLDEN_OUT=<dir> cargo test -p lucidra-app --test glass_styles_gpu ac_gs_renders_match_their_goldens`, repeated (I ran 10 serially, then 12 more, 4 at a time). | Green every run: CI now runs this on the Linux gates with lavapipe and `LUCIDRA_REQUIRE_GPU` (5c7b5a3), so it must not flake (AGENTS rule 10). | **2 of 22 runs failed**: `viewer-dark-sapphire-ltr-smoked-crop@2x.png: 5994 pixels differ` (serial, load 36) and `viewer-bright-daylight-rtl-smoked-crop@2x.png: 68352 pixels differ` (4 parallel). On 26c2e30 the whole file failed 1 of 10 runs in the same test (`Goldens::put`, line 625). The captured frame has **no photo behind the toolbar**: the stage's grey gradient where the Mountains ridge should be, the glass face itself almost right. Cause: iced_wgpu 0.14 uploads raster images on a background worker thread (`iced_wgpu-0.14.0/src/image/cache.rs:421-464`, `Worker`, `thread::spawn`). `draw_state` (glass_styles_gpu.rs:82-107) stops as soon as two consecutive frames are equal, and two frames drawn before the worker has delivered the photo are also equal. More likely under load, so slow 2-core CI runners are exposed. `ac_gs_1_3`, `ac_gs_4` and `ac_gs_5_6_7` use the same helper (10/10 here, same race). One possible fix: settle until a pixel of the photo outside the chrome is no longer the stage colour, or keep a minimum frame count plus a short wait. | `/tmp/claude-1000/-home-az-work-MainHub-Apps-lucidra/9fb10524-da88-409d-b061-a668d2c32ee2/scratchpad/breaker-gs2/gout/r3k1/glass-styles/viewer-bright-daylight-rtl-smoked-crop@2x.png.png` vs `docs/design/glass-styles/viewer-bright-daylight-rtl-smoked-crop@2x.png`; `/tmp/claude-1000/-home-az-work-MainHub-Apps-lucidra/9fb10524-da88-409d-b061-a668d2c32ee2/scratchpad/breaker-gs2/flake2.txt` (run 1), `/tmp/claude-1000/-home-az-work-MainHub-Apps-lucidra/9fb10524-da88-409d-b061-a668d2c32ee2/scratchpad/breaker-gs2/flake2/run1.txt`, `/tmp/claude-1000/-home-az-work-MainHub-Apps-lucidra/9fb10524-da88-409d-b061-a668d2c32ee2/scratchpad/breaker-gs2/gout-r3k1.txt`, `/tmp/claude-1000/-home-az-work-MainHub-Apps-lucidra/9fb10524-da88-409d-b061-a668d2c32ee2/scratchpad/breaker-gs2/flake.txt` (run 9) |
| Low | Dark mode, Midnight, glass never chosen: Settings › Appearance › Glass shows **Smoked** selected. Click Smoked (the selected pill). Switch the dark theme to Sapphire. (Mirror case: on Sapphire click the selected Tinted, then switch to Midnight.) | AC-GS-9: the theme's default holds "until the user chooses a glass style". Clicking the pill that is already selected changes nothing on screen, so it should not turn into a choice (or the owner says that it counts). | `Message::Glass(Smoked)` stores `Some(Smoked)` and saves `glass = "smoked"`, so Sapphire now shows Smoked instead of Tinted. In the mirror case Midnight shows the navy Tinted face the owner wanted to avoid. Every pill has `on_press`, the chosen one too (`segmented.rs:249`), and `Message::Glass` always stores (app.rs `Message::Glass`). | `brk2_gs9_app`: "click selected Smoked on Midnight → Some(Smoked)"; "then dark sapphire → in use Smoked"; saved `glass = "smoked"` |

**2 open** (1 High: the golden-compare flake; 1 Low: a click on the selected glass pill pins the
theme's default).

## Re-break fixes

| Finding | Commit | Test / evidence |
|---|---|---|
| HIGH: `ac_gs_renders_match_their_goldens` flaked (frames with no photo): iced_wgpu uploads images on a worker thread, so two equal frames can both come before the photo | "test(glass): wait for the photo" | new shared `testing::gpu::settle`: frames until the last three agree **and** the middle quarter holds >= 300 colours (a photo, not the stage), 5 ms between frames, a cap of 300 frames that fails loudly. `draw_state` and the player/menu renders use it; tolerances unchanged. Proof, under parallel load (two streams at once, other projects' builds at load 13-15): `glass_styles_gpu` 30 of 30 green, 151-226 s each; `glass_gpu` 10/10 (5-6 s), `glass_menu_gpu` 10/10 (6-8 s), `float_player_perf` 10/10 (its tests are `#[ignore]`d), kit `glass_support` 10/10 (0.9 s). The other GPU tests were not changed: none failed |
| LOW: clicking the shown style saved it as a choice | "fix(app): clicking the shown glass style is not a choice" | `Message::Glass` is a no-op while nothing was chosen and the style equals the one in use; `ac_gs_9_clicking_the_shown_style_is_not_a_choice` covers Midnight -> click Smoked -> Sapphire = Tinted and Sapphire -> click Tinted -> Midnight = Smoked, nothing saved; a different style, then the same click, is saved |
