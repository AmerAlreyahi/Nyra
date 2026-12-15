# Spec SET: Settings pages General, Shortcuts, Network & privacy, About

- Source: ADR 0007 (owner 2026-12-06); boards `design/canvas/SettingsModal-{General,Shortcuts,Privacy,About}.dc.html`.
  AGENTS.md "Design fidelity": rows, copy, order and states of the boards; a row whose feature does
  not exist is **hidden, not shown dead** (listed under "Differences").
- Code: `crates/lucidra-app/src/view/settings/{general,shortcuts,network,about}_page.rs`,
  `view/shortcuts.rs` (`SHEET`, the one source), `network.rs` (`FEATURES`), `settings_search.rs`,
  `crates/lucidra-core/src/settings.rs` (`General`), `scripts/third-party.py`.

## Acceptance criteria

- **AC-SET-1 Start page.** Given a fresh settings file, when Lucidra starts, then it opens on the
  page that was open last (the existing behaviour, now the "Last page" choice); when Settings ›
  General › Start page is "Timeline", then it opens on the Timeline whatever was open last.
- **AC-SET-2 Help.** Given General, when "Open shortcuts" is pressed, then the `?` sheet opens.
- **AC-SET-3 Shortcuts page.** Given Settings › Shortcuts, then it lists General, Viewer and Player
  groups from `view::shortcuts::SHEET` (the sheet's own data: no second list), keys as keycaps,
  mirrored arrows in RTL.
- **AC-SET-4 Search.** Given a shortcut's label typed in the Settings search, then it is a hit
  ("label · Shortcuts"), Enter opens the page and marks the row; every `SHEET` row has an entry
  built from the table.
- **AC-SET-5 Network & privacy.** Then the page says "No account. No telemetry.", lists what runs
  on this computer ("Library, viewer, player: Nothing, Local"), and under "Kept on this computer"
  the thumbnail cache (size, Clear) and the resume positions (count, Clear forgets them all).
- **AC-SET-6 Truthful list.** The table lists exactly `network::FEATURES`, every one off in a fresh
  settings file; while it is empty no network library is a direct dependency of any Lucidra crate
  (the test fails when one joins without a feature entry).
- **AC-SET-7 About.** Then it shows the logo, "Lucidra", the Cargo version, the build id, the
  licence id (Cargo's `GPL-3.0-or-later`), a "View licence" action that shows the bundled LICENSE
  text in the page (and "Hide licence"), a GitHub link that opens only on a click, the author card
  and the credits.
- **AC-SET-8 Credits.** The Rust libraries list is every direct dependency of the workspace's crates
  with its Cargo licence, in a scrollable list (`assets/third-party.txt`, written by
  `python3 scripts/third-party.py`; a test fails when it is stale).
- **AC-SET-9 Goldens.** The four pages in Daylight and Sapphire, LTR and RTL, and in OLED
  (`shell-settings-{general,shortcuts,network,about}-*`), About with the licence open.
- Perf: nothing runs while a page is closed; the licence text is shaped only while it is open;
  the libraries list is 34 lines read from a `&'static str`.

## Differences from the boards (the owner approves each)

General
1. **Hidden: "Open files in" (Viewer / Library)**: files always open in the Viewer.
2. **Hidden: "Single window"**: single instance is always on and decided before Settings load.
3. **Hidden: "Remember window size and position"**: the window is always remembered.
4. **Hidden: "Start Lucidra when you log in"** (Startup section): not implemented.
5. **Hidden: "Confirm before moving to Trash"**: Del moves to Trash without a question (Undo).
6. Start page: the board shows "Timeline" chosen; the built default is **Last page** (today's behaviour).
7. Sections are "Basics" and "Help" (the board's "Startup" and "Safety & help" would be empty).

Shortcuts
8. **Hidden: "Reset all", click-to-record, "Not set" boxes**: keys cannot be changed yet.
9. Rows have no second line (the sheet's data has none) and its groups are General, Viewer, Player
   (the board's Viewer rows such as Compare, Zen mode "Press the new keys" are not Lucidra's keys).

Network & privacy
10. **Hidden: the four board rows** (Check for updates, Map tiles, Online video links, Self-hosted
    sources): none of those features exists; the code has no network use at all (mpv runs with
    `ytdl=no`). A line says so; each arrives as one `FEATURES` entry with its switch.
11. **Hidden: "Credentials / In keyring"**: nothing is stored yet.
12. The heading is "What leaves your computer" without "· all off".

About
13. **Hidden: "Website" chip** (no site), **"Star Lucidra"**, **"All licences" / "Show all (14)"**
    (the whole list is shown in a scroll box).
14. The author's picture is a letter on the accent tint (no portrait file); the app card uses the
    real logo (`lucidra_kit::logo`) in place of the board's ▶ tile.
15. "Made by others" lists the bundled assets (mpv, FFmpeg, OpenCircle kit, Lucide, fonts,
    libjpeg-turbo) by hand, then every Rust library from Cargo's metadata; SQLite and iced are in the
    generated list (`rusqlite`, `iced`).
16. The licence opens in the page (a scroll box); the "Privacy" chip goes to Settings › Network &
    privacy instead of a web page.
