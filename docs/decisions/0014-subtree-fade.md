# 0014 — Subtree fade: group opacity through the kit's colours

- Status: proposed by the builder 2026-12-12 (owner's "next work": "soft fade for floating widgets
  and menus"; motion tokens approved 2026-12-07, `docs/design/motion.md`)
- Code: `crates/lucidra-kit/src/fade.rs`, `crates/lucidra-app/src/fades.rs`

## Context

iced 0.14 cannot draw a group of widgets at an opacity (no layer alpha on either renderer). The
approved motion asks chrome, menus, the floating player and the floating panel to fade (enter
140–200 ms on `Soft`, exit faster on `Exit`, reduced motion instant). README §4.7 planned
`fade::scoped(alpha, ..)`.

## Options

1. **Multiply every colour of the subtree by the scope's alpha** (chosen). The kit's theme is a
   thread-local; inside a scope `themes::current()` answers a faded copy (made once per theme and
   1/32 step, ≤ 12 × 32 small structs), so every kit colour — chosen at view time or in a style
   closure at draw time — fades; fixed tokens go through `fade::apply`; the Liquid Glass fades by
   its coverage ("presence"). A scope may also move (≤ 4 px) or scale (≥ 0.98, about the anchor)
   the drawing. Cost: none at rest (alpha 1 is the plain path, goldens unchanged); while it runs,
   the same draw with other colours — no texture, no extra pass. Works on both renderers.
   Limit: each widget fades on its own (mid-fade a little of a card shows through a label on it),
   which at 100–200 ms is not visible.
2. *Render the subtree to a texture and composite it with alpha (wgpu):* true group opacity, but
   needs a second iced renderer (own text and image caches) or iced internals, and costs an extra
   pass per frame. Rejected for now (the upgrade path if (1) ever shows its limit).
3. *Cover the subtree with what lies behind at 1 − alpha:* needs the backdrop at full resolution
   every frame. Rejected.

## Decision

Option 1. Pictures in a scope take its alpha as their opacity (the floating player's art, the
minimap picture and veil, the scrubber's preview); nested scopes multiply, at build and at draw
time alike; a software wgpu adapter counts as the CPU renderer. The app keeps one `fade::Fader` per thing (`fades::Fades`), turned after every update
toward what the state shows; a 16 ms frame clock (`motion::frames`) is subscribed **only while one
moves**; at rest the views draw exactly as before. Reduced motion, and the CPU renderer (no frame
to spare for a fade; also every thread that has not drawn yet: goldens and tests), make every
fader instant. A page that opens or closes (the Viewer, the Player) brings and takes its chrome at
once; a menu item chosen closes the menu at once (a menu whose rows change while open, as the
Player's gaining Audio, does not fade again: it is keyed by its place); a dismissed menu fades out as a drawn-only copy
(`context_menu::ghost`) while the page is live again.
