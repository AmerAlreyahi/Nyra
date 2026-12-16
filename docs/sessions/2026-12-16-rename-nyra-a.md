# 2026-12-16 — Rename A: Lucidra becomes Nyra (everything the user sees)

Branch `claude/rename-nyra-a` off `claude/sleepy-cannon-e4uhiu` (5276db6d). Spec: `docs/specs/rename-nyra-a.md`.
Owner decision 2026-12-15 (`docs/design/owner-decisions-2026-12-07.md`, "App name").

## Changed vs kept (`rg -i lucidra` over the non-code text and the code strings)

| Area | Changed to Nyra / نيرا | Deliberately kept |
|---|---|---|
| Strings | all of `i18n/en.rs` and `i18n/ar.rs` (Arabic: نيرا, also where it was لوسيدرا), About name (`APP_NAME`), tagline page, tray "Show Nyra", errors, toasts, empty states, Settings text and search entries (they read the same tables) | none (test AC-RENAME-A-1 scans every table) |
| Window / OS | window title and title bar (`APP_NAME`), Linux `application_id`, SMTC / macOS now-playing `display_name`, MPRIS identity, bus name `org.mpris.MediaPlayer2.nyra`, desktop entry, wake-lock reason, mpv `audio-client-name`, `--help`, `nyra:` log prefixes | |
| Binary | `[[bin]] name = "nyra"`, `default-run`, `build.rs` (ProductName, FileDescription, CompanyName, OriginalFilename, InternalName, icon path), tests using `CARGO_BIN_EXE_nyra`, `sdlc.json` build | crate `lucidra-app`, `lucidra-core`, … and every `lucidra_*` identifier; helper bins `lucidra-raw` / `lucidra-grab` (test-only, not shipped) |
| Windows installer | `packaging/windows/nyra.iss`: AppName, AppVerName, shortcuts, `{autopf}\Nyra`, `Nyra-Setup-x64`, uninstall name, ProgIDs `Nyra.Image` / `Nyra.Video`, `Applications\nyra.exe`; `UsePreviousAppDir=no`; `[InstallDelete]` removes the old `{autopf}\Lucidra` program folder and the old Start-menu and desktop shortcuts; `[Registry]` deletes the old `Lucidra.Image`, `Lucidra.Video`, `Applications\lucidra.exe` keys | **AppId GUID unchanged**; old `OpenWithProgids` values (harmless, dangling) |
| MSIX | manifest Identity / DisplayName / Application, file-type names, `Install-Nyra-MSIX.ps1`, `Nyra-x64.msix`, `Nyra-test.cer` | publisher display "(test build)" wording only renamed |
| Linux | `nyra.desktop` (Name, Exec, Icon, StartupWMClass), AppImage `nyra-x86_64.AppImage`, AppDir, icon names | |
| macOS | `Nyra.app`, `Nyra-macos-arm64.dmg`, CFBundleName / DisplayName / Executable / IconFile | **bundle id `io.github.ameralreyahi.Lucidra`** (identity; Rename B with the signing identity) |
| Icons | files renamed `nyra-*.png`, `nyra.ico`, `nyra.icns`; `make-icons.py` | the icon art itself (no wordmark in it; the owner owns the logo) |
| CI | artifacts `nyra-windows-x64` / `nyra-linux-x64` / `nyra-macos-arm64`, binary steps, all packaged names, issue template | `LUCIDRA_*` env vars, `-p lucidra-*`, the `add-to-project` workflow ("Lucidra Roadmap", the board's name), repo URLs |
| User data | config / data / cache folders `lucidra` → `nyra` (+ instance runtime folder), one-time migration `lucidra-core::migrate` | `LUCIDRA_DATA_DIR`, `LUCIDRA_CONFIG_DIR`, `LUCIDRA_CACHE_DIR` env names (developer-facing) ; socket/pipe prefix `lucidra-<key>` and magic `LUCIDRA1` (internal wire names) |
| Docs | README (title, "What Nyra is", licence line), PRIVACY, CREDITS (and its generator), STATUS heading + download names, NEXT_SESSION, manual-tests, spec, this note | PLAN, AGENTS, CONTRIBUTING, SECURITY, CODE_OF_CONDUCT, ADRs, past session notes, results files (history) |
| Repo | | `AmerAlreyahi/lucidra` URLs everywhere (Source code, Licence, Credits, badges, clone commands): GitHub redirects after Rename B |
| Test fixtures | | EXIF Make / camera strings "Lucidra" inside generated test media and `scripts/fixtures.sh` (data, not UI) |

Not applicable: the wallpaper copy folder is `<data dir>/wallpapers` (moves with the data folder); no Pictures
subfolder named Lucidra exists in the code. `docs/release/ms-store.md` already says Nyra (Identity
`AmerAlreyahi.Nyra`, DisplayName `Nyra`); the test manifest's Identity is plain `Nyra` (a test package; the Store
identity is filled at submission).

## Migration (`crates/lucidra-core/src/migrate.rs`, run from `main` once, not with `--no-settings`)

For config (`%APPDATA%`), data (`%LOCALAPPDATA%`) and, off Windows, cache: if `nyra` does not exist and `lucidra`
does, rename it (atomic). If the rename fails: copy to `nyra.migrating`, check names / kinds / sizes match, then
rename that into place; the old folder is never deleted (it stays on every outcome). Both exist: keep `nyra`, do
not touch `lucidra`. Folders named by `LUCIDRA_*_DIR` are never moved. One `nyra:` line on stderr per result.
Windows keeps the cache inside the data folder, so it moves with it. Tests: fresh, rename, both exist, rename fails
→ copy, copy fails → old untouched, verify.

The library DB stores the user's media paths only; thumbnails are found by id under the cache dir and the
wallpaper copies by name under the data dir, so no stored path needs rewriting. **One side effect:** a wallpaper
the app set before the move points at the old `lucidra\wallpapers\<id>.jpg`; the OS keeps showing it until restart,
then the user sets it again (the old file is gone after a rename).

## Evidence
See the final report (gate output, CI run id) and the golden review below.

CI run 49691310585 on `dbdeeff9`: all 11 jobs green (Windows gate failed once on
`app::exit_fade_tests::ac_ex_1_the_song_stage_exit_fades_through_every_frame`, a test and area this change does not
touch: it sets process-wide fade/motion flags and passed on the re-run; reported as a flake, not fixed here). The
Windows `app-build` artifact `nyra-windows-x64` holds `Nyra-Setup-x64.exe`, `Nyra-x64.msix`, `Nyra-test.cer`,
`Install-Nyra-MSIX.ps1` and `nyra-windows-x64.zip`. Goldens: 475 PNGs regenerated (every full-window shot carries the
title bar name); looked at About (Daylight LTR, Sapphire RTL), General (Sapphire LTR) and the Sapphire RTL timeline:
the only change is Nyra / نيرا in the title bar, About card, tagline and page captions. Added string `app_name`
(Arabic نيرا) so the Arabic title bar and About card show نيرا; the OS window title stays Latin "Nyra".
Test-first proof: with `UsePreviousAppDir=yes` the packaging test fails; the migrate module did not compile its tests
before it existed.
