# 2026-12-15 — Settings pages: General, Shortcuts, Network & privacy, About

Branch `claude/settings-pages` (from `claude/sleepy-cannon-e4uhiu`). Spec `docs/specs/settings-pages.md` (AC-SET-1..9).

## Built
- Four page files under `view/settings/`; `setting_row` and `heading` moved to `widgets.rs` and shared by Player, Library and the new pages.
- `view/shortcuts.rs`: `SHEET` table (group, label, keys, mirrored keys) is the one source for the `?` sheet, the page and the search (`settings_search::SHORTCUTS`, built from the table at compile time).
- `network.rs` `FEATURES` (empty: the code has no network use; mpv runs with `ytdl=no`), a test fails if a network crate becomes a direct dependency while it is empty.
- `Settings.general.start_last`; `Message::{StartLast, ClearResume, AboutLicence, OpenLink}`; `State.build_id`, `State.about_licence`; `lucidra-build-id` is now a dependency of the app (dependency-direction test updated).
- `scripts/third-party.py` writes `assets/third-party.txt` (34 direct deps); a test keeps it current.

## Differences from the boards (owner approves)
See "Differences" in the spec (16 items): hidden General rows (Open files in, Single window, Remember window, Start at login, Confirm trash), no key recording/Reset all, the four network rows and Credentials hidden because the features do not exist, no Website/Star chips, letter avatar, Start page default is Last page.

## Verified
Tests per AC (lib), the start-page test fails with the boot change off, goldens looked at (Sapphire LTR About/Shortcuts, Daylight RTL Network). CI: see the PR run.
