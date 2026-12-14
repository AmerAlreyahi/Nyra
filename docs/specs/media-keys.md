# Spec MK: media keys and the OS "now playing" panel

Audio-player spec, out of scope 1: "Media keys and OS now-playing (SMTC / MPRIS / MPNowPlayingInfoCenter
via `souvlaki`) — next PR". The keyboard's media keys and the OS panels (Windows media flyout / SMTC, macOS
Now Playing, Linux MPRIS) should control Lucidra's current song or film.

## Acceptance criteria

- **AC-MK-1 Keys work.** Play/Pause, Next, Previous, Stop media keys (and headset buttons) control the
  current media, song or film, even when Lucidra is not focused. The OS session is registered only while
  there is a current media, so Lucidra never takes the keys from other apps when it has nothing playing.
- **AC-MK-2 The OS panel shows it.** Title, artist, album, cover art (from the shared cover lookup
  `covers.rs`, as a private temp file or a URL the OS accepts; never fetched from the network), duration,
  position, playing/paused. Seeking from the panel (where the OS supports it) seeks Lucidra. Updates are
  event-driven (on change, position at most once per second while playing), never a polling loop when paused.
- **AC-MK-3 One place, off the UI thread.** OS side in lucidra-platform, glue in the app, fed by the existing
  current-media state; OS callbacks arrive as app Messages; nothing blocks the UI thread; the controls call
  the existing player commands (no second way to play/pause).
- **AC-MK-4 Off switch.** Settings › Player › "Media keys and system controls", on by default; off
  unregisters. EN + AR strings.
- **AC-MK-5 Clean.** Closing the media, stopping or quitting unregisters (no ghost entry in the OS panel).
  Linux without a D-Bus session bus: silently off.
- **AC-MK-6 Proof.** Unit tests of the adapter with a fake OS backend; a real-backend smoke test where CI
  can (Linux MPRIS on a session bus via `dbus-run-session`; Windows/macOS: registration succeeds or skips
  visibly); binary size delta; the `souvlaki` dependency justified (AGENTS rule 9).

## Out of scope

Queue/playlist in the OS panel, rating buttons, lock-screen artwork tuning.

## Differences from the designs

- **Settings › Player placement:** "Media keys and system controls" sits at the bottom of the existing **Audio** card on Settings › Player (so the page keeps its two-card `Video` / `Audio` layout without adding an unspec'd third card), even though the switch controls both songs and films.
