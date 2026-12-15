# Spec BG: closing the window while music plays

Owner decision (2026-12-15, `docs/design/owner-decisions-2026-12-07.md` "Closing while music plays"):
closing the window while music plays keeps the music playing in the background, as Spotify does.

## Acceptance criteria

- **AC-BG-1 Close hides while music is current.** With a song playing, or paused with a song loaded
  (`State::current_item() == Some(Song)`), the window's close request (✕, Alt+F4, the taskbar's Close
  window) hides the window instead of quitting. The window is hidden, never destroyed (Windows SMTC and
  macOS need its handle), playback and the OS media registration continue.
- **AC-BG-2 Nothing to keep, or a film: quit.** With nothing loaded, or a video current, ✕ quits with the
  same teardown as before (OS media unregistered, queue and place saved, mpv stopped).
- **AC-BG-3 The switch.** Settings › Player › "Keep playing music when the window is closed", on by default
  (old settings files read as on). Off: ✕ always quits. A Settings search entry, EN + AR strings.
- **AC-BG-4 Tray icon.** Windows notification area and macOS menu bar, made on the first hide (never at
  start-up), shown while hidden, hidden again when the window is back. The app icon; the tooltip is
  "Title — Artist" of the current song and follows track changes while hidden. Left click shows and focuses
  the window. The menu: Show Lucidra · Play/Pause · Next · Previous · Quit. Event-driven: 0 CPU idle (no
  timer, no polling).
- **AC-BG-5 Tray Quit.** Stops playback and exits with today's teardown (same code path as ✕-quits).
  Tray Show brings the window back (also a second launch of Lucidra, ADR 0015, shows it).
- **AC-BG-6 Song ends while hidden.** The app keeps running hidden with its tray (ponytail: the most common
  behaviour; the user quits from the tray).
- **AC-BG-7 No tray, no hiding.** Where there is no tray (Linux: no StatusNotifierItem dependency, the
  `--no-default-features` CI build avoids C libs), or the tray could not be made, ✕ **minimises** the window
  (music keeps playing; MPRIS controls it). A window is never hidden without a way back.
- **AC-BG-8 Decision is one pure function** (`app::background::on_close`), unit tested for every input.

## Out of scope

Video picture-in-picture (after v0.1.0, owner decision); tray on Linux; launch at login; a "closing keeps
music playing" first-time hint.

## Dependency

`tray-icon` 0.24.2 (tauri-apps, MIT OR Apache-2.0), `default-features = false`, Windows and macOS only.
New crates: `tray-icon`, `muda` (its menu), `keyboard-types`, `crossbeam-channel`. Why not direct
`Shell_NotifyIconW`: it would fit Windows with no crate, but macOS needs an `NSStatusItem`+menu in objc2 too,
two untested hand-written unsafe backends against one maintained one. Size and build-time numbers:
`docs/sessions/2026-12-15-background-music.md`.
