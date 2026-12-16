# 2026-12-15 — ghost pages and double exposures in fades (branch `claude/ghost-fade`)

Owner reports (real Windows GPU): Settings Sources drawn over a dim Appearance page; the song
view half-clear over Music after Back; the song stage over the cover grid; Music and Videos pages
overlapping on a sidebar switch.

## Root cause

Not a stale glass snapshot (the Settings dialog and the song stage use no `glass::live`; `glass::snapshot`
is keyed by open/close of the menu layer and is not involved). Reproduced on lavapipe with real wgpu
frames (`crates/lucidra-app/tests/ghost_fade_gpu.rs`):

1. **Two full layers faded with one opacity each over one surface** (`Switch` for pages and
   Settings pages, `Crossfade` for bodies and words, `stage_out` for the song stage leaving, the dialog
   card). Both layers are see-through during the move: a double exposure by construction. The
   fade is "every kit colour times alpha", so a page's opaque card background fades too.
2. **Canvas drawings ignored the fade scope** (`theme_preview` mini windows, look minis draw with
   fixed colours): the old Settings page's mode and theme cards stayed fully opaque for the whole
   260 ms slide and then vanished at once. Measured: at 256 ms the frame still differed from the
   finished page by a mean 8.6 (frame 16, then exactly 0 at 272 ms).

## Fix (one rule, in the kit)

- `fade::first_half` / `fade::second_half`: the old layer is gone by half of the move, the new one
  comes in during the other half; used by `Switch` (all page switches, Settings pages) and
  `Crossfade::pages` (Timeline/Videos/Favorites bodies, song words). Slideshow pictures keep the
  overlapping `Crossfade::new` (opaque pictures).
- Song stage leaving (`stage_out`): its words fade first over its own opaque backdrop, which then
  fades over the library.
- Dialog card (`modal::layered`): opaque after a third of the fade.
- Canvas previews apply `fade::apply` to their colours.
- Goldens `motion/mid-*` of the gallery regenerated (the switch's mid frame now shows one page).

## Evidence

`ghost_fade_gpu`: the Settings test fails without the fix (256 ms: diff 8.58), the stage test fails
(frame 2, 25 off the page/backdrop/words segments; the screenshot case was about 220 before the
words got their own opaque backdrop), all four pass with it. The page-switch test is a sanity check
(one page at a time) and also passes before the fix: it does not discriminate.

## Not done

- No capture on the owner's PC; the glass-snapshot hypothesis was checked by reading
  `glass/snapshot.rs` and its callers (context menu, floating player), not by a Windows run.
- Viewer / Player open and close were already opaque from frame 0 (`hero_look`, alpha 1).

## Settings: the window behind it is blurred (owner, same day)

`modal::layered_blurred` (Settings only): `glass::snapshot` over the page (captured once when the
dialog first draws, kept while open, retaken only after a resize) and `glass::veil` (glass with no
shape under the dim; OLED adds `MODAL_BLACK`). The blur is the glass's own (13 pt at half
resolution), not a new 24 px blur. No glass (CPU, Reduce transparency, software adapter): the dim
alone, as before (the CPU goldens are unchanged by it).
Measured on lavapipe with `tests/settings_blur_gpu.rs` (1280 x 800, release): capture 2.2 to 4.4 ms,
first open frame 5.3 to 10.5 ms (the Light run includes making the glass pipeline); debug build 15 ms
capture. Exactly one capture across 60 frames and a page switch. Within the 8 ms budget in release.
