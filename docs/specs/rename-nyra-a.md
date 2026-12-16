# Rename A: Lucidra becomes Nyra (everything the user sees)

Owner decision 2026-12-15 (`docs/design/owner-decisions-2026-12-07.md`, row "App name"). Rename B
(crates `lucidra-*`, module paths, the GitHub repo) comes later and needs the owner's OK.

- **AC-RENAME-A-1** Given any language, when a string is shown, then it says Nyra (Arabic: نيرا), never Lucidra
  (test `ac_rename_a_1_no_string_says_lucidra`, `crates/lucidra-app/src/i18n/tests.rs`).
- **AC-RENAME-A-2** Given an old `lucidra` config/data/cache folder and no `nyra` one, when the app starts,
  then the folder is renamed; if the rename fails it is copied, verified, and the old folder stays; if both
  exist `nyra` wins and `lucidra` is not touched; fresh installs do nothing
  (tests in `crates/lucidra-core/src/migrate_tests.rs`).
- **AC-RENAME-A-3** The executable is `nyra(.exe)`; the window title, About name, tray ("Show Nyra"), OS media
  session and MPRIS identity say Nyra (`lib_tests`, `background_tests`, `settings_pages_tests`, `os_media` tests).
- **AC-RENAME-A-4** The installers (Inno, MSIX, AppImage, dmg, .desktop) are named Nyra, the Inno AppId is
  unchanged so Nyra upgrades Lucidra in place, the old program folder and shortcuts are removed
  (`crates/lucidra-app/tests/associations.rs`, `tests/rename_packaging.rs`; CI app-build).
- **AC-RENAME-A-5** Goldens with the app name (title bar, About, Settings) are regenerated and looked at.

Out of scope: crate and module names, `LUCIDRA_*` environment variables, the repo URL, the bundle id, icon art.
