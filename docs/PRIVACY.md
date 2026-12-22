# Privacy

Nyra is local-first. These are commitments, enforced in review:

- **No telemetry, no analytics, no crash reporting to anyone.**
- **No account.** Nyra never asks you to sign in to use it.
- **No network call you did not trigger or enable**, with one disclosed exception, the update check:
  - *Updates* (on by default): Nyra downloads a small signed file from GitHub to see whether a newer version exists,
    and installs a signed update automatically, applied when you quit. GitHub sees your IP address, as with any
    download. Switch it off in Settings › Network & privacy.
  - *Model downloads*, only after you agree: the smart-categories model (about 71 MB) and, if you turn on face
    grouping, the faces model (about 39 MB), each from GitHub, once.
  - Anything you start yourself, such as opening a link. Future network features (your own Immich, Navidrome or
    Jellyfin server, map tiles, extensions) are off until you turn them on.
- **Your library stays where it is.** Nyra indexes your folders in place; it never copies, uploads or moves your
  media unless you ask it to. Deletes go to the system Recycle Bin and Nyra's Trash, restorable for 30 days.
- **On-device analysis.** Smart categories and face grouping run on your PC, in a separate low-priority helper.
  Face grouping is off by default; "Delete all face data" in Settings removes every face, person and name.
- **Your files are never rewritten.** Tags go to XMP sidecar files only if you turn that on; the photo file itself is
  never changed.
- **Your data is yours.** The catalogue (a SQLite database) and caches live in your user data and cache folders and
  can be deleted at any time. The cache is always safe to delete.
- **Secrets** (server passwords, API keys) are stored only in the operating system's keyring, never in config files
  or logs.

Questions: open an issue at https://github.com/AmerAlreyahi/Nyra/issues.
