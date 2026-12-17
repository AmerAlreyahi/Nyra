# Privacy

Nyra is local-first. These are commitments, enforced in review:

- **No telemetry, no analytics, no crash reporting to anyone.**
- **No account.** Nyra never asks you to sign in to use it.
- **No network call you did not trigger or explicitly enable.** Every network feature has a
  switch in Settings and is **off by default**. Examples of features that use the network only
  when you turn them on or use them:
  - the update check (on by default, one small request to github.com about once a day, switch in
    Settings; it never installs a version that is not signed with Nyra's key);
  - map tiles (OpenStreetMap) in the map view;
  - opening a stream URL you typed;
  - connecting to your own Immich, Navidrome/OpenSubsonic or Jellyfin server;
  - extensions that declare network access (shown before install);
  - the one-time model download of Smart categories (32 MB, from Nyra's own GitHub release,
    checked against a fixed SHA-256): it starts only when you press a button that names its size,
    and nothing about your photos is sent. Tagging itself runs on this computer, in a helper
    process with no network code, and reads only Nyra's own cached thumbnails.
- **Your library stays where it is.** Nyra indexes your folders in place; it never copies,
  uploads or moves your media unless you ask it to.
- **Your data is yours.** The catalogue (a SQLite database) and caches live in your user data and
  cache folders and can be deleted at any time. The cache is always safe to delete.
- **Secrets** (server passwords, API keys) are stored only in the operating system's keyring,
  never in config files or logs.
- **Stripping metadata.** Export lets you remove EXIF and GPS data.
