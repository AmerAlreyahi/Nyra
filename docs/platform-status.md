# Platform status

_Updated as features land. "—" = not started._

| Area | Windows 10/11 | Linux X11 | Linux Wayland | macOS |
|---|---|---|---|---|
| Tier | 1 | 1 | 1 | 2 |
| Builds in CI | ✅ | ✅ | ✅ | ✅ |
| GPU backend | D3D12 (planned) | Vulkan (planned) | Vulkan (planned) | Metal (planned) |
| Video (libmpv) | spike | spike | spike | spike |
| Image viewer | — | — | — | — |
| Library | — | — | — | — |
| Media keys / now playing | — (SMTC) | — (MPRIS) | — (MPRIS) | — (MPNowPlaying) |
| Sleep inhibit | — | — | — (idle-inhibit) | — |
| Wallpaper manager | — | — (per-DE adapters) | — (per-DE adapters) | — |
| File associations | — (installer) | — (.desktop) | — (.desktop) | — (Info.plist) |
| Packaging | — (setup + zip) | — (AppImage, deb, rpm, Flatpak) | same | — (.app, .dmg) |

## Known gaps

- Wayland: always-on-top for the mini player and global hotkeys depend on the compositor.
- Wallpaper on Linux depends on the desktop environment (GNOME, KDE, XFCE, wlroots/Hyprland
  adapters planned); unknown desktops show an honest "not supported here".
