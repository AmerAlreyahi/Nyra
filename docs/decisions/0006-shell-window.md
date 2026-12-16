# 0006 — Shell window: native decorations, Settings as a dialog

- Status: point 1 (native decorations) **superseded by [0009](0009-custom-title-bar.md)**; point 2
  (Settings dialog) accepted (owner, 2026-12-06)
- Date: 2026-12-06

## Context

The canvas mockups draw a custom 48 px title bar with the logo and window buttons. A custom
title bar (`decorations: false`) loses Windows 11 snap layouts on the maximise button and must
emulate drag, resize edges, double-click and the system menu; on Wayland it also needs
client-side decorations that differ per compositor.

## Decision

1. The library window uses the **OS's native decorations**. The 48 px bar (back, forward, the
   search field) is inside the window, under the OS title bar, made of rounded controls on the
   pane (no full-width band: owner's "no sharp edges" rule).
2. **Settings is a dialog**, not a page: a centred floating card over the dimmed window
   (`kit::modal`), its inner nav at the start side. It is not a route in the back/forward stack.
   While it is open only it is a keyboard focus scope; the focus returns on close.

## Consequences

- One title bar more in height than the mockups (OS bar + 48 px). A custom title bar can be
  revisited later per platform if the owner wants it, at the cost above.
- Window size, position and maximised state come from the OS's events and are remembered.
