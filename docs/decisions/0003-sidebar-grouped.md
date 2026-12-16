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

## Amendment (owner, 2026-12-06): Sources move to Settings

Connected servers (Immich, Navidrome/OpenSubsonic, Jellyfin) merge their media into the normal
views (Timeline, Music, Videos) with a source badge (PLAN.md §8 Phase 5), so the sidebar's Sources
group was only a setup screen. It is removed; connections are managed in Settings › Sources.
Sidebar groups: Library, Smart albums, Media, Organise; footer: storage meter, Trash, Settings.
If a server later offers views with no local equivalent (e.g. Jellyfin series, Immich shared
albums), they can be pinned into the sidebar as individual items, not as a permanent group.
