# 2026-12-16 owner fixes (from his Windows screenshots)

## AC-OF-1 title bar logo
The start group (mark, name, back, forward) moves in by `MARK_INSET` (26 px) so the mark's left
edge sits over the sidebar rows' icon column (`sidebar::ICON_INSET` = slot 8 + row pad 6 + cell
margin 8, plus the body gutter 12, less the bar's 8 px padding). Mirrored with `dir::pad`; macOS
keeps its 72 px traffic-light gap unchanged. Test: `tests/title_bar_logo.rs` measures the mark's
ink against the Collapse icon's on the real render (both themes, LTR and RTL).
Goldens: every full-window golden redrawn; only the bar's start group (y 13-34, x up to ~178, or
mirrored) differs, checked by pixel diff on favorites and fg-card goldens.

## AC-OF-2 film card x
At this branch's tip the x was already gated by a 64 px hot corner (a0590218), not by the whole
card. The zone is now 56 px (the x's 8 px inset, its 44 px, a 4 px margin). Test:
`tests/float_close_zone.rs` sweeps the real view: the zone is a 56 px square at the end corner
(LTR right, RTL left) and nothing else; the fade target follows the corner only. Stop with the
Resume toast is `review_resume_after_stop_on_a_film_card` (unchanged). The song pill has no x
here, so nothing changes for it.
If the owner still sees the x over the centre, his build predates a0590218 or a stale enter
(the pointer left the window from the corner) is the cause; not reproducible in the sweep.

## AC-OF-2 root cause (lead)
`fades.rs` showed the x while `lucidra_kit::focus::holding()` was true, and that hold is global:
any Tab or key on any control held the film card's x up wherever the pointer was. Now
`focus::holding_on(id)` remembers which stop holds; the card (`CARD_ID`) and its x (`CLOSE_ID`)
carry ids and only they count (`float_player::holds_close`). A window `CursorLeft` also sends
`CloseZone(false)`, so a pointer leaving from the corner cannot leave the x up. Tests: AC-OF-2b/2c
in `tests/float_close_zone.rs`, AC-OF-2d in `app_tests.rs`.

## Film x, second report (claude/film-x-hover)
Owner: x shows with the pointer ~100 px away, not while on it. Cause: `Fades::tick` did not step
`float_close` (it was in `moving()` but not in `tick()`), so on a GPU renderer (fades animate;
the CPU renderer jumps) its opacity stayed at the value of the last `set`: about 0 when the
pointer entered, the full value when it left. Fix: one line, `float_close` in `tick`. The hot zone
itself was already where the x is drawn (AC-OF-3 measures drawn box vs zone for 4 film shapes, both
corners, LTR and RTL). AC-OF-4 runs the update and tick clock with the CPU shortcut off.
