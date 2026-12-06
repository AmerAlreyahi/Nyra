# 0009 — Custom title bar: Lucidra draws its own 48 px bar

- Status: accepted by the owner, 2026-12-06 (after the first Windows test: "give me something
  real … with normal title bar"; then chose "a custom title bar exactly like the designs and
  OpenCircle", keeping snap layouts, double-click to maximise and drag)
- Supersedes: [0006](0006-shell-window.md) point 1 (native decorations). Point 2 (Settings is a
  dialog) stands.
- Source: `design/canvas/LibraryTimeline.dc.html` (the 48 px bar), design spec §10.1;
  OpenCircle's `src/shared/kit/header.rs` (caption events, resize edges) and `src/app/windows.rs`
  (double-click timing), ported with their MIT notice.

## Context

The first Windows build opened with Windows' bright default title bar above the dark app, one bar
more than the designs. The owner wants the designs' bar. The cost ADR 0006 named is real: an
undecorated window must emulate drag, double-click, resize edges and the snap-layout flyout, and
on Wayland the decorations are the client's.

## Decision

1. **Undecorated window** (`decorations: false`) on Windows and Linux. The 48 px bar is the title
   bar: the Lucidra mark (22 px) and name, back / forward, the search field centred (both sides
   208 px, so it is centred on the window), and the window buttons drawn by the kit
   (`header::window_buttons`): 40 × 32, `radius::CONTROL` corners (no full-height slabs: the
   owner's "no sharp edges"), `hover` under the cursor, Close `CLOSE_HOVER` red with a white glyph,
   tooltips in EN/AR. Not in the Tab order, as native caption buttons.
2. **Drag:** a press on the bar's free space (a press its controls do not take; the mark and name
   included) starts the OS's move (`window::drag`: Win32's move loop, so Aero snap to screen
   edges works; Wayland `xdg_toplevel.move`; X11 `_NET_WM_MOVERESIZE`). A second press within
   400 ms maximises / restores instead (OpenCircle's timing).
3. **Resize:** invisible 6 px strips along every edge and corner (`header::with_edges`) start the
   OS's resize (`window::drag_resize`; Wayland `xdg_toplevel.resize`). None while maximised.
4. **Snap layouts (Windows 11):** the window procedure is subclassed in `lucidra-platform::snap`
   (`SetWindowLongPtrW`, no iced or winit patch): `WM_NCHITTEST` over the maximise button answers
   `HTMAXBUTTON`, so Windows shows the flyout on hover. That button's presses then arrive as
   non-client messages: the subclass maximises / restores itself (`ShowWindow`) and never enters
   the system's caption tracking; its hover comes back to the app through a channel subscription
   (iced sees the pointer leave there) and the kit draws it hot. The rectangle is computed in the
   subclass from the client width, `GetDpiForWindow` and the bar's layout constants, so nothing
   crosses per frame.
5. **Window look:** Windows 11 rounds the corners (`CornerPreference::Round`) and keeps the shadow
   (`undecorated_shadow`); Lucidra draws a 1 px `rim` with 8 px corners inside it (none while
   maximised).
6. **Direction (research):** native RTL windows mirror their caption — Win32 mirroring
   (`WS_EX_LAYOUTRTL`) puts the caption buttons at the left, as Edge, Chrome, Firefox and Office do
   in Arabic; GTK mirrors a header bar in an RTL locale. So the window buttons follow the UI
   direction: right in English, left in Arabic, Close outermost.
7. **macOS:** native traffic lights kept (`decorations: true` with `title_hidden`,
   `titlebar_transparent`, `fullsize_content_view`): they float over the bar's left 72 px, which
   stay empty; no kit buttons; the OS resizes.
8. **Keyboard:** Alt+F4, Win+arrows, Win+Z and Alt+Space stay the OS's (the window keeps its
   maximise box and thick frame styles; winit removes only the caption).

## Consequences

- One bar, as the designs. Its free space must stay free: new controls in the bar take presses,
  everything else drags.
- While a dialog is open its dim covers the bar; the window buttons are drawn over the dim and
  keep working; the dim's own press closes the dialog (no drag there).
- ponytail: the snap subclass, the Windows console attach and the monitor clamp are verified on
  the owner's Windows 11 machine and CI builds only (no Windows here); its hover is redrawn by a
  message, a frame later than a client hover.
- ponytail: Linux draws all three buttons (KDE's default) and does not read GNOME's
  `gtk-decoration-layout` (default: close only); read it when a GNOME user asks.
- ponytail: macOS keeps the traffic lights at the left in both directions (an RTL macOS system
  language moves them right); read `NSApp.userInterfaceLayoutDirection` when it shows.
- ponytail: on Linux and Windows 10 the window corners are square (the rim is rounded inside
  them); rounded corners there need a transparent window (compositing cost) — not worth it now.
- ponytail: maximised, the Close button is 8 px from the screen corner (Fitts: the corner pixel
  does not close); widen its hit area to the corner if the owner asks.
