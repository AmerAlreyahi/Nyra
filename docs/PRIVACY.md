# Privacy

Nyra is local-first. These are commitments, enforced in review:

- **No telemetry, no analytics, no crash reporting to anyone.**
- **No account.** Nyra never asks you to sign in to use it.
- **No network call you did not trigger or enable**, with one disclosed exception, the update check:
  - *Updates* (on by default): one small request to github.com about once a day. A newer version is downloaded and
    installed automatically, applied when you quit, and only if it is signed with Nyra's key. GitHub sees your IP
    address, as with any download. Switch it off in Settings › Network & privacy.
  - *Smart categories model* (32 MB, once): from Nyra's own GitHub release, checked against a fixed SHA-256. It starts
    only when you press a button that names its size, and nothing about your photos is sent.
  - *Faces model* (39 MB, once), only if you turn on face grouping and agree to the download; checked the same way.
  - *Names of a CD's songs*, only when you press Find: the number and lengths of its songs go to musicbrainz.org.
  - *Cast to a TV*: Nyra asks your own network for TVs only while that page is open. When you pick one, it fetches the film
    from this computer, and only it can, until you stop. Nyra sends nothing outside your network. (The TV
    is its maker's, and may talk to them as it always does.)
  - Anything you start yourself, such as opening a link or a stream URL. Future network features (your own Immich,
    Navidrome/OpenSubsonic or Jellyfin server, map tiles, extensions that declare network access) are off until you
    turn them on.
- **On-device analysis.** Smart categories and face grouping run on this computer, in a helper process with no network
  code, which reads only Nyra's own cached thumbnails. Face grouping is off by default; "Delete all face data" in
  Settings removes every face, person and name.
- **Your library stays where it is.** Nyra indexes your folders in place; it never copies, uploads or moves your
  media unless you ask it to. Deletes go to the system Recycle Bin and Nyra's Trash, restorable for 30 days.
- **Your files change only when you change them.** Turning a photo turns its file (JPEG, HEIC and PNG, without quality
  loss), so other apps show it turned too; rename and delete do what they say. Nothing else writes to a photo: tags go
  to XMP sidecar files beside it, and only if you turn that on.
- **Your data is yours.** The catalogue (a SQLite database) and caches live in your user data and cache folders and
  can be deleted at any time. The cache is always safe to delete.
- **Secrets** (server passwords, API keys) are stored only in the operating system's keyring, never in config files
  or logs.

Questions: open an issue at https://github.com/AmerAlreyahi/Nyra/issues.
