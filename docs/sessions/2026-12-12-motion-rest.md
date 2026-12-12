# 2026-12-12 — the missing soft animations (`docs/specs/motion-rest.md`)

Builder, branch `feat/motion-rest` off `742399d`. Not pushed.

## Done

- Dialogs (AC-MR-1): `Fades::dialog` follows `state.modal`; the view draws the open dialog or a copy of
  the one just closed through the new kit `modal::layered` / `over_fading` (dim at the scope's opacity,
  card scaled 0.98 → 1 about the window centre). Settings, the `?` sheet (library and Player) and the
  Remove-folder confirm all go through it.
- Submenus (AC-MR-2): `Fades::sub` (`motion::SUBMENU`), the submenu card is wrapped in the fade;
  a menu closed by a choice still disappears whole and at once.
- Viewer zoom (AC-MR-4): `zoom::Glide` (pose = zoom + pan, eased with `Soft` over `ZOOM`), the Viewer
  keeps `view` as the target and `drawn` as the frame; `Msg::Frame` and a frame clock only while it
  glides.
- Thumbnails (AC-MR-6): `Library::fresh` + `thumb_alpha`; `tile()` draws the plain tile under the
  picture while it fades.
- Rules (AC-MR-7): reduced motion and the CPU renderer test per animation; kit `motion::set_reduced`
  is now available to the app's tests (feature `testing`); `SUBMENU` pace added.

## Skipped (with reasons)

- AC-MR-3 toolbar morph: no toolbar body swap exists in the app.
- AC-MR-5 slideshow crossfade: there is no slideshow (only a dimmed button).

## Verified

Unit tests `ac_mr_*` (fail with each change turned off: checked by disabling `follow_dialog` /
`follow_sub`, `Glide::new` and the thumbnail registration), goldens `library-motion-*` (first and last
frames, 2 themes × LTR/RTL; reduced motion first = last), `tests/motion_rest_perf.rs`, numbers in
`docs/perf.md`. Gate results in the final message of the task.

## Next

Owner: the manual script in the spec on a real GPU (zoom feel, dialog scale, scroll with fades).
When a selection bar or a slideshow lands, wire `MORPH` / `CROSSFADE` the same way (a `Fader` in
`fades.rs`; the zoom's `Glide` shows the retargeting pattern).
