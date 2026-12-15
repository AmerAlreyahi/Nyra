# 2026-12-15 — music keeps playing when the window is closed (spec BG)

Branch `claude/background-music` (from `claude/sleepy-cannon-e4uhiu`). Spec: `docs/specs/background-music.md`.

## What was built

- `app/background.rs`: `on_close(keep, item, tray)` (the one decision), the tooltip, the tray state, the
  tray's event channel (a `Slot`, subscribed only while a tray exists), `reveal()` (shared with the
  single-instance forward in `open.rs`). `close()` now drops the tray first, then the unchanged teardown.
- `lucidra-platform/src/tray/`: `Tray` over `tray-icon` on Windows/macOS; a `None`-returning stub on Linux.
  The handler forwards only a left-button release and the menu clicks: moves and hovers never wake the app.
- Hide = iced `window::Mode::Hidden` (winit `set_visible(false)`): the HWND lives on, so SMTC and media keys
  keep working. Tray made on the first hide only. Tray icon visible only while hidden.
- Settings › Player switch `background_music` (on by default), search entry, EN + AR strings.
- No tray (Linux) or the tray could not be made: ✕ minimises (never hidden without a way back).

## Dependency (AGENTS rule 9)

`tray-icon` 0.24.2 =pinned (0.25+ need Rust 1.90+, MSRV is 1.89), MIT OR Apache-2.0, `default-features = false`
(no gtk, libappindicator, libxdo), Windows and macOS only; Linux builds none of it. New crates in `Cargo.lock`:
`tray-icon`, `muda`, `keyboard-types`, `crossbeam-channel` (source lines: 2.8k, 9.9k, 3.2k, 7.8k; only what
the tray uses is linked). Direct `Shell_NotifyIconW` was weighed: no crate on Windows, but macOS would need a
second hand-written `NSStatusItem` + menu backend, neither testable from here.
**Measured release size and build time deltas: not measurable on this Linux host (the crates are not built
here); read them from the CI `app-build` artefacts of this branch against its base — see the PR.**

## Verified

- Unit and state tests (`app/background_tests.rs`, `tray/tests.rs`, settings test); one mutation (Hide→Quit) fails 5 of them.
- `cargo clippy` for `x86_64-pc-windows-msvc` and `aarch64-apple-darwin` (`--no-default-features`) type-checks the tray.
- NOT verified: a real tray on Windows or macOS (no display here): the manual script below.

## Ponytails

Song ends while hidden: the app keeps running hidden (AC-BG-6). macOS menu-bar icon is the coloured app icon,
not a template image. Menu labels are re-read at each hide (a language change shows next hide).

## Manual test script (owner's Windows PC)

1. Play a song. Click ✕: the window disappears, the music continues, a Lucidra icon shows in the notification area; hover shows "Title — Artist".
2. Press the keyboard Play/Pause and Next media keys, and use the Windows media panel (Win+volume flyout): they work while hidden.
3. Next track: the tooltip changes. Left-click the icon: the window returns focused and the tray icon goes.
4. Hide again; right-click the icon: Show Lucidra · Play / Pause · Next · Previous · Quit all work. Quit: music stops, the icon vanishes, the process ends (Task Manager).
5. Alt+F4 and the taskbar's right-click › Close window behave like ✕.
6. Settings › Player › "Keep playing music when the window is closed" off: ✕ quits. Search "tray" finds it. Switch language to Arabic: the string and menu are Arabic.
7. With nothing loaded, or a film playing: ✕ quits.
8. Hide, then launch Lucidra again (or open a file with it): the hidden window comes back.
9. Idle: hidden for a minute, Task Manager shows 0 % CPU.
