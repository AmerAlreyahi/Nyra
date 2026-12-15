# 2026-12-15 — zoom keys, About links, transparent images

Branch `claude/zoom-keys-about-links` (from `claude/sleepy-cannon-e4uhiu`), three commits.

## 1. Video zoom
- Root cause: `video/events.rs` mapped Z to `ZoomKey::Mode` and ignored the key's `repeat` flag; a held Z sent a stream of
  repeats, each toggling the mode (a toggle off also reset the zoom). Reproduced: six press/repeat events gave mode
  `[on, off, on, off, on, off]`, then the wheel changed the volume (50 to 55), not the zoom.
  The wheel in the mode did zoom and wheel-down did step down the ladder; those were not the fault.
- Fix: no mode at all. Ctrl + wheel zooms about the pointer (x1.1 a notch, fit to 800 %, stops at fit with the pan reset). Wheel table in the spec.
  Ctrl+Shift was already the 1 s seek (the "Ctrl" doc comment was wrong); nothing moved. Alt+= / - / 0 and Alt+arrows stay.
- Double click on a zoomed picture resets; toasts: zoom pill and volume note replace each other.
- Turned (iPhone) films: the picture's size was the stored one and the pan went to mpv unturned; now display size and a turned pan (`zoom::view`).
  Verified by test only (no rotated film on a real mpv here): check on the owner's PC with an iPhone portrait clip.

## 2. About
Licence and Credits are rows that open `LICENSE` and `CREDITS.md` (new, written by `scripts/third-party.py`, replaces `assets/third-party.txt`)
on GitHub. State `about_licence` and its message are gone; the panel-open golden is deleted.

## 3. Transparent images
Glow instead of the checker; tag in the name pill. See `docs/specs/viewer-transparent.md`.

## Next
CI on all three OSes; the owner checks the Ctrl + wheel feel and a rotated clip.
