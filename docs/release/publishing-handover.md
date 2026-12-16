# Nyra: handover for the publishing session

> **Owner decision, 2026-12-16 (supersedes the 1.0.0 and "publish now" parts below):** the next
> and first public version is **0.1.0**, and Nyra is not published (Microsoft Store, GitHub
> release) until the Immich, Navidrome / OpenSubsonic, Jellyfin and SIQE integrations are in
> (PLAN.md §15.2). So the version stays 0.x, the Store keeps the `X+1` mapping in `ms-store.md`
> (0.1.0 → 1.1.0.0), and the changelog starts at 0.1.0. The repo metadata, the docs rebrand and
> Rename B still apply now.

_Written 2026-12-16 by the local lead for the owner and the next agent. Read with `AGENTS.md`,
`docs/NEXT_SESSION.md`, `docs/STATUS.md` and `docs/release/ms-store.md`._

## 1. Where things stand

- **All work is on `claude/sleepy-cannon-e4uhiu`.** Nothing is on `main` yet. The latest build
  (everything below) is installed on the owner's Windows PC. CI run and commit: see §8.
- **What the app has:** the Viewer, the Player (video and music, background music with a tray icon,
  media keys), the Library (Timeline, Videos, Music, Folders, Favorites, search), Settings
  (Appearance with 9 themes and OLED, General, Library, Viewer, Player, Shortcuts, Network and
  privacy, About), wallpaper, trash with Undo, rename, slideshow, A-B loop, and 10 languages:
  English, Arabic, German, Spanish, French, Indonesian, Italian, Malay, Brazilian Portuguese and Turkish.
- **Rename A is done.** Everything the user sees says Nyra (Arabic نيرا): window, tray, installer
  `Nyra-Setup-x64.exe`, `nyra.exe`, data folders (`lucidra` folders move to `nyra` on first start,
  never deleted on failure).
- **Not renamed yet (Rename B, §4):** the repo, the code crates `lucidra-*`, `LUCIDRA_*` env
  names, the macOS bundle id, links inside the app.

## 2. Why "Nyra" (the case for the name)

The owner picked Nyra on 2026-12-15 from a shortlist (Mirae, Lunyx, Iluna, Noira, Elyra, Lumyra,
Lunae, Nyra). Why it wins:

1. **It means what the app is.** Nyra sounds like the Arabic **نيّرة** (*nayyira*): "shining,
   luminous, full of light". It also echoes **Nyx**, the night in Greek myth. Together: *light in
   the night*. That is the logo exactly: a window opening onto a moonlit night. Photos, films and
   music are the things you sit with in the evening; Nyra is the window that lights them up.
2. **It works in both of the app's first languages.** Arabic speakers hear a real, beautiful word,
   and English speakers hear a soft, modern name. It is written نيرا in the Arabic UI.
3. **One way to say it, one way to spell it.** Four letters, two syllables (NY-ra). Nobody has to
   ask how to pronounce it or how to type it, and it can't be misspelt in search.
4. **It was free where it matters.** It was the one name on the list that the Microsoft Store
   allowed (the owner reserved it, Store ID `9NNHBVW1W06D`), while Elyra and others were taken.
5. **It is calm, not technical.** The app's promise is fast, private and beautiful. Names like
   "PhotoMax" or "MediaHub" sound like tools; Nyra sounds like a place you keep your memories.
   It fits next to Photos, Music and VLC without copying any of them.
6. **It grows with the app.** It isn't tied to photos only (as "Lucidra", "lucid", hinted at
   images), so music, video, albums and the AI features later all fit under it.

**Still to check before publishing:** trademarks for "Nyra" in software (Jordan, EU, US) and the
domain names (§6).

## 3. The owner's steps (in this order)

1. **Rename the repo** on GitHub (`lucidra` → `nyra`). GitHub redirects old links and clones, but
   update everything listed in §4 right after.
2. **Merge everything into `main`.** Open a PR from `claude/sleepy-cannon-e4uhiu` into `main` (or
   update PR #50) and squash or merge it. After that, one feature per PR, from fresh branches off `main`.
3. **Start the publishing session** with this file.

## 4. Rename B (the agent, right after the repo rename)

- Update the local clone's remote URL (`git remote set-url origin …/nyra.git`).
- **Links inside the app:** About's Source code, Licence and Credits and the GitHub profile links,
  and the update or help links if any (`rg "AmerAlreyahi/lucidra"`). Add a test that no link
  points to the old repo.
- Badges and links in `README.md`, `CONTRIBUTING.md`, `SECURITY.md`, `PRIVACY.md`, the issue
  templates, `docs/`, CI workflow names, and the project board ("Lucidra Roadmap" → "Nyra Roadmap").
- Crates `lucidra-*` → `nyra-*` and `lucidra_*` identifiers; `LUCIDRA_*` env names → `NYRA_*`
  (read both for one release); the macOS bundle id `io.github.ameralreyahi.Lucidra` → `….Nyra`;
  the test helper bins `lucidra-raw`, `lucidra-grab`. One PR, pure rename, every test and golden
  unchanged.
- Never rename the Windows installer AppId (it keeps upgrades working).

## 5. Docs, README and GitHub (the agent)

- **README:** status is still "pre-alpha, nothing to install": change it to the real state with
  download links. Add one line on the name (from §2). Insert **real screenshots** from the app on
  the owner's PC (Timeline, Viewer, Music with the song view, Settings › Appearance, Search, one
  in Arabic), in light and dark.
- **Store assets folder:** create `packaging/store/` (name to confirm) with: the Store
  screenshots (at least 1366×768, up to 10, light and dark, one Arabic), the icons and tiles from
  `packaging/icons/make-icons.py`, the listing texts (short and long description, "what's new",
  keywords, in English and Arabic, later the other 8), and the cover images.
- **GitHub metadata:** repo description, website, topics (`photos`, `video-player`,
  `music-player`, `media-library`, `rust`, `iced`, `privacy`, `offline`, `gpl`, `windows`,
  `linux`, `macos`), and the **social preview image** (1280×640): the picture shown when the repo
  link is shared.
- **Cover image ideas** for the social preview and Store hero: (a) the logo's moonlit window
  opening onto a wall of the user's photos; (b) the app on a dark desk at night with the screen's
  glow as the only light; (c) a split of the Timeline, the song view and the Viewer under the
  Nyra wordmark; (d) Arabic and English side by side ("Nyra · نيرا").
- **Small files:** `CONTRIBUTING.md`, `SECURITY.md` and the issue templates still say Lucidra in
  places. `CHANGELOG.md` doesn't exist yet: start it with 1.0.0.
- **Translations:** credit the translators in Credits. Add a "help improve translations" note
  pointing to `docs/translations/README.md`.

## 6. Before publishing (owner decisions or checks)

| Item | Who | Note |
|---|---|---|
| Trademark search for "Nyra" (software class 9, Jordan, EU, US) | owner (agent can prepare the search links) | before spending on assets |
| Domain (nyra.app / getnyra.app / nyra.photos …) | owner | optional for 1.0; the Store needs a support contact and the privacy URL |
| **Privacy policy as a public URL** | agent | the Store requires a web link. `PRIVACY.md` exists; publish it with GitHub Pages or link the file on GitHub |
| **Version 1.0.0** | agent | the app is still `0.0.0`. Releasing as 1.0.0 means the Store version is plainly `1.0.0.0`, so drop the `X+1` mapping in `ms-store.md` (it was only for 0.x versions) and keep `X.Y.Z.0` from now on |
| Release notes | agent | from `docs/STATUS.md` "Done" |
| Store listing | owner submits; agent drafts | description, category (Photo & video), age rating questionnaire, support contact, screenshots from the store assets folder |
| Unsigned `.exe` outside the Store | owner | GitHub Release installers show "Unknown publisher" in SmartScreen. Accept for 1.0, or buy a signing certificate later; the Store version is signed by Microsoft |
| GitHub Release | owner's OK | a draft from `release.yml` with installers, checksums and SBOM; never published without the owner's OK |

## 7. Known gaps (not blocking 1.0, listed so nothing is forgotten)

- The tray icon and the new blurred dialogs need the owner's real-screen check (they pass in tests).
- Multi-select in the library (select many, then act): after 1.0, issue #53.
- Flaky tests to fix: macOS `ac_rot_1_a_flagged_film_reports_its_quarter_turns` (player rotation,
  passed on re-run), the macOS animated test, the exit-fade test.
- Later list: GPU video path (HDR, frame rate), picture-in-picture, drag and drop out of the app,
  film title clean-up, feature tips, smart albums, the Organise page, Chinese/Japanese/Korean via the
  system's fonts, and the flaky macOS animated test and the exit-fade test.
- Owner questions still open: liked songs (♥), Timeline chip order, start page default, installer
  wizard images, a transparent app icon, whether the song view opens with Up next shown, whether the
  first start follows the Windows language (today it always starts in English), a lean libmpv (size).
- Small fixes found today: the Settings search placeholder is cut mid-word in German and French
  (needs an ellipsis); Settings rows lose their text at 720x480 (a separate session was started
  for it); `lang_english` / `lang_arabic` strings are no longer used (delete them everywhere).

## 8. Latest build

- **Commit `339c77d9`** on `claude/sleepy-cannon-e4uhiu` (docs after it). **CI run 49747764570: all
  jobs green** on Windows, Ubuntu (latest + 22.04) and macOS (macOS after one re-run: the flaky
  `ac_rot_1` rotation test, 200x200 vs 160x90, untouched code), plus msrv, typos, deny, structure.
- After `65d9377a`: a new theme retakes the blurred page behind Settings; the film card's × fades
  on its own corner (its fader was never stepped); the installer has OpenCircle's look (navy side
  panel with the logo, icon tile, pale pages) and no licence page.
- Artifacts: `nyra-windows-x64` (`Nyra-Setup-x64.exe` 46 MB, `Nyra-x64.msix`, portable
  `nyra-windows-x64.zip`), `nyra-linux-x64`, `nyra-macos-arm64`. Installed on the owner's PC (laptop: the owner installs from the run's artifact).
- **Size:** installed ~158 MB, of which `libmpv-2.dll` is 123 MB (the generic mpv/FFmpeg build) and
  `nyra.exe` 35 MB (already stripped, LTO). A lean libmpv with only the formats Nyra plays could cut
  the installer to ~25-30 MB: after 1.0 unless the owner says otherwise.
- **Owner's quick check on this build:** About (soft glow, "Solution Architect"), Settings › General ›
  Language (pick Deutsch, then back), the song view on a wide window (Up next toggles, cover centred),
  Settings and Search over a colourful page with Reduce transparency off (the page is blurred, not
  black), the film card's × only from its corner, the logo over the sidebar icons.
