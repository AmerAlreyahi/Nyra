# About page, ⋯ on the wide player bar, Up next in shuffle order (owner, 2026-12-15)

Out of scope: a "Report an issue" link; changing the narrow bar's menu; reordering the stored
queue (shuffle only changes what Up next shows and what its row actions mean).

## 1. Settings › About = `design/canvas/SettingsAbout-Approved-B1-2.dc.html`

- **AC-ABOUT-1 Card.** Given Settings › About, then, centred top to bottom: the logo (120 px), "Lucidra"
  (36 / 700), the tagline "A fast, private home for your photos, videos and music.", three pills
  (Version x.y.z from Cargo, Build <id>, GPL-3.0), a row of three links (Source code, Licence,
  Credits) and the creator chip ("Amer Alreyahi", "Creator · @AmerAlreyahi", a divider, "GitHub").
  No "Report an issue". English and Arabic.
- **AC-ABOUT-2 Glow.** The logo sits on a radial glow of the theme's accent (18 % in the middle,
  nothing at 92 px), built once for both renderers (`lucidra_kit::glow`).
- **AC-ABOUT-3 Panels.** Licence and Credits are closed on opening; each link toggles its text under
  the card (the bundled LICENSE; the bundled assets and every Rust library); a search hit on either
  opens it.
- **AC-ABOUT-4 Links.** Source code opens the repository and GitHub opens github.com/AmerAlreyahi,
  only on a click (nothing is fetched by drawing the page).
- **AC-ABOUT-5 Avatar.** The owner's photo is bundled round at 96 and 192 px (small files), the
  bigger one when 36 px at the screen's scale needs more than 96 px; drawn in a 2 px gap and a 2 px
  accent ring.
- **AC-ABOUT-6 Goldens.** Sapphire, Daylight and OLED, LTR and RTL.

## 2. ⋯ on the wide Player control bar

- **AC-MORE-1.** Given the wide bar, then its end has the ⋯ button, and it opens the narrow bar's own
  menu (one menu, not two): Video size, speed and the other overflow rows.
- **AC-MORE-2.** Goldens of the wide bar with the menu open.

## 3. Up next in the order it plays

- **AC-SHUF-1.** With shuffle on, Up next lists the upcoming rows in play order: the second row is
  what Next plays (20 seeds).
- **AC-SHUF-2.** Every row action (play, focus, remove, move, play next) acts on the song its row
  shows; removing a row removes that song.
- **AC-SHUF-3.** With shuffle off nothing changes.
