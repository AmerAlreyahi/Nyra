# Privacy

Nyra keeps your photos, videos, music and everything it learns about them on your own computer.

- **No account, no telemetry, no analytics.** Nyra does not collect or send usage data.
- **Your media never leaves your PC.** The library, smart categories, face groups and tags are stored in a local
  database in your user folder. Smart categories and face grouping run on your PC, in a separate low-priority helper.
- **Face grouping is off by default.** When you turn it on, face data stays local; Settings has a Face data row with
  "Delete all face data".
- **Network use, and only this:**
  - *Update check* (on by default): Nyra downloads a small signed file from GitHub to see if a newer version exists,
    and downloads the update if there is one. GitHub sees your IP address, as with any download. Switch it off in
    Settings › Network & privacy.
  - *Category model download* (only after you agree): about 71 MB from GitHub, once.
  - Anything else you start yourself, such as opening a link.
- **Your files are never changed** without an action of yours. Deletes go to the system Recycle Bin and Nyra's Trash,
  where they stay restorable for 30 days. Tags are written to XMP sidecar files only if you turn that on; the photo
  file itself is never rewritten.

Questions: open an issue at https://github.com/AmerAlreyahi/Nyra/issues.
