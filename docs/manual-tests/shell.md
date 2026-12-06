# Manual test: the app shell

For the owner, on Windows 11 and Ubuntu (X11 and Wayland). About 15 minutes. Get the test build
from CI (`app-build` artifacts, see `docs/STATUS.md`) and install it as in its `README-run.txt`
(Windows: `Lucidra-Setup-x64.exe`; Linux: `lucidra-x86_64.AppImage`; macOS: the `.dmg`), or build:
`cargo build --release -p lucidra-app`, run `target/release/lucidra` (`.exe` on Windows).
Settings live in `%APPDATA%\lucidra\settings.toml` (Windows) / `~/.config/lucidra/settings.toml`
(Linux); delete the file to start fresh.

## Install (Windows)
A. Double-click `Lucidra-Setup-x64.exe` (SmartScreen: More info → Run anyway). No admin prompt.
   Tick "Create a desktop shortcut" once to check it. Finish with "Launch Lucidra" ticked: the
   app opens. Start menu → Lucidra and the desktop shortcut both start it, with the Lucidra icon
   (Start menu, taskbar, Alt+Tab, the exe's Properties → Details shows the version).
B. Settings → Apps → Installed apps lists Lucidra (icon, version); Uninstall removes it and its
   shortcuts (your settings file stays).
C. MSIX (release format preview): right-click `Install-Lucidra-MSIX.ps1` → Run with PowerShell;
   accept the one UAC prompt (it trusts `Lucidra-test.cer` in Local Machine → Trusted People).
   Lucidra installs and is in the Start menu. Uninstall it the same way as B. With the stable test
   certificate set up (ADR 0004), a later `.msix` then installs by double-click.
D. Double-click `lucidra.exe` from the portable zip: the app opens and **no black console window**
   opens with it. In PowerShell, `.\lucidra.exe --version` still prints `Lucidra 0.0.0` there.

## Start and window
1. `lucidra --version` prints `Lucidra 0.0.0`.
2. Start it. The window opens in about a blink, **fully on the screen** (never partly off it),
   centred on the main monitor the first time, with **Lucidra's own dark title bar** (no Windows
   bar above it): the Lucidra mark and name, back / forward, the search field in the middle,
   and minimise / maximise / close at the right (at the left in Arabic). Windows 11: the window's
   corners are rounded and it has a shadow; Linux: no second (system) title bar, KDE and GNOME.
   - Hover each window button: a rounded highlight and its name as a tooltip; Close turns red.
   - **Windows 11: rest the pointer on maximise: the snap-layout flyout appears**; pick a layout:
     the window snaps. Click maximise: it maximises (the glyph becomes Restore); click again.
   - Drag the bar's empty space (or the mark / name): the window moves; drag it to the screen's
     top / sides: Windows snaps it (Linux: as your desktop does). Drag a maximised window down:
     it restores and follows the pointer.
   - Double-click the bar's empty space: maximise; again: restore.
   - Resize from every edge and corner (the pointer shows the resize arrows at the very edge).
   - Win+↑ / Win+↓ / Win+← / Win+→, Win+Z and Alt+F4 work as in any window; Alt+Space opens the
     window menu (Windows).
   - Open Settings (Ctrl+,): the window buttons still work over the dimmed window.
   - Unplug a second monitor the window was on (or lower the resolution), start again: it opens
     on a remaining screen, fully visible.
3. `lucidra --measure-startup` prints `PERF first_frame_ms=…` and exits. Run it 5 times and
   note the median (wgpu), then with `--tiny-skia`. Please send both numbers.
4. Leave it idle 10 s: Task Manager / `top` shows ~0 % CPU. Note its memory (budget 80 MB).

## Navigation
5. Click every sidebar row: each shows its title and an "Arrives with …" placeholder; the
   clicked row has the soft accent fill.
6. Back / forward buttons, Alt+← / Alt+→ and the mouse's side buttons step through what you
   visited; going somewhere new after going back drops the forward steps.
7. Ctrl+B collapses the sidebar to the icon rail (hover an icon: its name); again expands it.
   Click a group header (e.g. ORGANISE): it closes; the chevron turns.
8. Ctrl+K puts the caret in the search field (typing works; no search yet).
9. `?` (outside the search field) opens the shortcut sheet; Esc closes it.
10. Tab walks the controls with a soft highlight; Enter / Space presses.

## Settings
11. Ctrl+, (or the gear in the sidebar footer) opens Settings centred over the dimmed window.
    Tab stays inside it. Esc, the X, or a click on the dim closes it; the focus goes back to
    what had it.
12. Appearance: pick Light, Dark, System. With System, switch the OS between light and dark:
    the app follows without a restart. Pick other colour themes for light and dark.
13. App language → العربية: every shell string turns Arabic and the layout mirrors (sidebar on
    the right, back button on the right; Alt+→ now goes back). Switch back to English.
14. Reduce motion and Density switch and are kept (Density changes nothing yet: by design).

## Remembered
15. Change the theme, language, collapse the sidebar, close a group, go to Music, move and
    resize the window, then close it. Start again: all of it comes back, window included.
16. Maximise, close, start: it opens maximised; un-maximise: it returns to the earlier size.
17. Write junk into `settings.toml` and start: it opens with defaults, no crash; after the
    first change the junk file is kept as `settings.toml.corrupt`.

Report anything that differs, with a screenshot.
