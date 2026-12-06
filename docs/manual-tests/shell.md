# Manual test: the app shell

For the owner, on Windows 11 and Ubuntu (X11 and Wayland). About 10 minutes. Build:
`cargo build --release -p lucidra-app`, run `target/release/lucidra` (`.exe` on Windows).
Settings live in `%APPDATA%\lucidra\settings.toml` (Windows) / `~/.config/lucidra/settings.toml`
(Linux); delete the file to start fresh.

## Start and window
1. `lucidra --version` prints `Lucidra 0.0.0`.
2. Start it. The window opens in about a blink, with the OS's own title bar (Windows: hover the
   maximise button: the snap layouts appear; Wayland: the compositor's decorations).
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
