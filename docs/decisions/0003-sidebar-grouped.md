# 0003 — Sidebar: A · Grouped, collapsible

- Status: accepted by the owner, 2026-12-06
- Options compared: A Grouped, B Two-level rail, C Places-first, D Minimal + search, E Floating
  overlay (`design/canvas/Sidebar*.dc.html`, picture `design/canvas/sidebars-abc.png`).

## Decision

Sidebar **A**: one floating nav card with icon + label rows under collapsible group headers —
Library (Timeline, Folders, Albums, Favorites), Smart albums (pinned, + New smart album),
Media (Music, Videos), Organise (Duplicates, Wallpapers, Storage), Sources (Immich, Navidrome,
Jellyfin with connection dots); footer with storage meter, Trash and Settings.

- Collapses to a 64 px icon rail (toggle button, Ctrl+B); tooltips name items on hover.
- Group open/closed state and collapsed state are remembered (PLAN.md §5.3 "remember everything").
- RTL: the card sits on the right, chevrons mirror.

## Consequences

- All screens, the kit nav component and `docs/design/README.md` follow A.
- Performance: the nav is static layout; counts come from cached library stats, never a query on
  the UI thread.
