# UPD — Automatic updates through every installer

- Status: **draft for the owner** (2026-12-17). v0.2 build order item 14.
- Decision: **ADR [0026](../decisions/0026-automatic-updates.md)** (channels, feed, signing,
  apply-on-quit, rollback, release workflow, owner actions).
- Owner: the check is on by default; updates reach users automatically; the switch stays in
  Settings › Network & privacy; v0.2 must receive every later version through every installer on
  every OS (AGENTS.md "Owner decisions, 2026-12-17").
- Tests carry the criterion: `ac_upd_<n>_…`. Unit tests live in `crates/lucidra-update/tests/`;
  the end-to-end ones are the `update-e2e` CI job (one per OS) and its script
  `scripts/update-e2e/<os>.{sh,ps1}`, which the release workflow also runs before making a draft.

## Test harness (how N → N+1 runs in CI without a real release)

- Feature `update-e2e` (never in release builds; guard below) lets the binary take three
  overrides: the feed base URL (a local `python3 -m http.server` on `127.0.0.1`), an extra public
  key (a minisign pair made fresh in the job and thrown away), and the version it reports.
- The job builds the app once with the feature and packages it twice with the **real** packaging
  scripts: package **N** reporting `0.0.1` and package **N+1** reporting the Cargo version (Inno
  `AppVersion`, MSIX `Version`, `Info.plist`, file names as in a release). It writes and signs a
  manifest and every asset exactly as `release.yml` does (one shared script).
- `nyra --self-test-update` runs the real path headless: check → download → verify → apply as on
  quit → exit 0, or a non-zero code with the reason on stderr.

## Acceptance criteria

**AC-UPD-1 Every channel updates from N to N+1.** Given package N installed the way a user
installs it, when the installed `nyra --self-test-update` runs against the local feed, then it
exits 0 and the next start reports N+1 and passes `--self-test-image photo.jpg`:
(a) **Setup** on `windows-latest`: N installed with `/VERYSILENT /CURRENTUSER` into a **non-default**
folder (`/DIR=%TEMP%\Nyra custom`); after the update, `HKCU\…\Uninstall\{3EB7365D-…E287}_is1`
has `DisplayVersion` = N+1, the same `InstallLocation`, exactly one uninstall entry, and
`%LOCALAPPDATA%\Programs\Nyra` was not created; the "Open with" keys still point at the folder.
(b) **MSIX**: `Get-AppxPackage Nyra*` shows N+1 after Nyra has exited and is started once
(deferred registration).
(c) **Portable zip**: unpacked into a temp folder; afterwards every file equals N+1's and no
`.update-*` folder is left; `*.old` files are gone after the second start.
(d) **tar.gz** on `ubuntu-22.04`: same as (c).
(e) **AppImage**: run as `$APPIMAGE` (`APPIMAGE_EXTRACT_AND_RUN=1`; the script asserts `$APPIMAGE`
is set); afterwards the file at that path equals N+1 byte for byte and is mode `0755`.
(f) **macOS**: `Nyra.app` copied from the N dmg into `~/Applications`; afterwards its
`CFBundleShortVersionString` is N+1, `codesign --verify` passes, and it carries no
`com.apple.quarantine` attribute.
(g) **Unmanaged** (no `channel` file): the check finds N+1, the status says "Updates come from your
package manager", nothing is downloaded.

**AC-UPD-2 A bad signature is refused, nothing changes.** For each of: manifest signed with an
unknown key; manifest valid but an asset's `.minisig` from another file; asset changed by one byte
after signing; manifest `version` equal to or lower than the running one (replay of an old
release); a pre-release version; a manifest whose asset is missing for this channel. Then
`--self-test-update` exits non-zero with a reason naming the check, the staged file is deleted, and
the installed files are byte-identical to before (hash of the install folder / AppImage / bundle).
Unit level: `verify` rejects each case without touching the disk.

**AC-UPD-3 No network at idle.** Given the switch on and a check done less than 24 h ago, when Nyra
sits idle for 10 minutes with a window shown, hidden to the tray, and minimised, then it opens no
socket (Linux: `strace -f -e trace=connect` on the CI runner; all OS: an injected `Net` trait
counting calls = 0) and has no update thread alive. A window focus within 24 h makes no call; a
focus after 24 h makes exactly one check.

**AC-UPD-4 Switch off = no calls.** Given "Check for updates automatically" off, when Nyra starts, gains
focus, runs a day (injected clock) and quits, then zero requests are made and nothing staged is
applied (a staged update from before the switch was turned off is deleted). "Check now" makes
exactly one check and, if an update exists, shows it with "Download and install" (one click).
Default on a fresh profile: on (owner exception, rule 4), and `network::FEATURES` lists the entry
with that switch.

**AC-UPD-5 Download resumes and survives offline.** Given a download cut at 40 % (the test server
drops the connection), when the next check runs, then it sends `Range: bytes=<n>-` and completes
from there when the server answers `206`, and restarts from 0 when it answers `200` or `416`; the
final file verifies either way. Offline (no route): one failed request, status "Couldn't check ·
offline", no dialog, no retry before an hour has passed. Metered (injected) or Saver mode: the
check runs, the download does not; the row offers "Download (N MB)".

**AC-UPD-6 A failed apply rolls back.** For the swap channels (zip, tar.gz, AppImage, macOS):
make step k of the apply fail for every k (injected failure after each rename); the old version is
complete and starts, and no `.update-*`, `.part` or half-renamed file is left. A new version that
crashes before its first frame twice (test build that exits 1) gets the `.old` copy put back on
the third start. Setup: a Setup that exits 4 (`/DForceFail` test build of the script) leaves N
installed and starting, the status says "Update failed · Retry", and a second automatic try happens
once only.

**AC-UPD-7 What the user sees, EN + AR, LTR + RTL.** Goldens of Settings › General › Updates in
the four states (up to date, ready, couldn't check, package manager), the "ready" toast and the
"Updated to X" toast, in Daylight and Sapphire, LTR (English) and RTL (Arabic), compared with the
approved board (not drawn yet: board `SettingsGeneral-Updates`, owner OK before building). Every
string exists in all 10 languages (missing = English, as today), the version number stays LTR
inside Arabic text, the toast never shows during full-screen video or a slideshow and shows once
when it ends.

**AC-UPD-8 Never on the UI thread, nothing at start.** No `ureq`, file I/O or signature check in
`update`/`view` code paths (source guard, below). Cold start with the switch on, a check due and
a slow server (5 s delay) is within ±2 % of the switch-off start (`scripts/perf/`), and the first
frame never waits for the check. A staged update adds no work at start (apply is at quit).

## Guard (every later change must pass)

1. `ac_upd_guard_release_has_no_overrides`: the release build (`cargo build --release` without
   `update-e2e`) contains neither the override env names nor the test-key code path
   (`cfg` test + a `strings` check on the CI binary).
2. `ac_upd_guard_ui_thread`: `ureq::`, `std::fs::` and `minisign_verify::` appear only under
   `crates/lucidra-update/` and its job runner, never in `crates/lucidra-app/src/view/` or
   `update.rs`.
3. `ac_upd_guard_network_list`: a network crate in `cargo tree -p lucidra-app` requires a
   `network::FEATURES` entry (extends the existing test).
4. `ac_upd_guard_keys`: exactly two embedded public keys, both parse; no file named `*.key` or
   containing the minisign "encrypted secret key" header line is tracked by git.
5. `ac_upd_guard_appid`: `nyra.iss` AppId is `{3EB7365D-601B-4B45-AAB0-8370E50DE287}` (never
   changes, publishing handover §4).
6. `update-e2e` runs in `release.yml` before the draft is made: a release whose packages can't update
   is never drafted.

## Budgets (block the merge; numbers before → after in the PR, COM-11)

| Measure | Budget |
|---|---|
| Cold start (PLAN §2 ≤ 300 ms) | unchanged within noise (±2 %), check due or not |
| Idle CPU / threads | 0 % / no update thread after the check ends |
| Idle RAM (≤ 80 MB) | +0 after the check ends; ≤ 1 MB while downloading (64 KiB buffer) |
| `nyra` binary size | ≤ +2.4 MB per OS (owner accepted +2.34 MB, 2026-12-17; measured in `app-build`'s size step) |
| Check | 1 request ≤ 2 KB manifest + 1 signature; ≤ 1 per 24 h unless "Check now" |

## Out of scope

- Delta updates (whole packages in v0.2; ADR 0026 ponytail).
- The Microsoft Store channel (1.0; the Store updates it, `channel = store` turns self-update off).
- A "notify only" mode and update rings or staged rollouts.
- Code signing with paid certificates (owner actions 3-4 in ADR 0026).
- Distro packages, Flatpak, Homebrew (unmanaged: notify only).
- Updating v0.1.0 (it has no updater: one manual install, ADR 0026 §11).
- Intel macOS (no x64 dmg today).

## Open points for the owner

1. The board `SettingsGeneral-Updates` (row + toasts) needs drawing and your OK before building.
2. If `AddPackageByUriAsync` refuses to update Nyra's own MSIX without the restricted
   `packageManagement` capability (Microsoft's page says both [25]), declare it in
   `AppxManifest.xml` for the GitHub MSIX only. AC-UPD-1(b) shows which on the runner.
3. Per-machine Setup installs ask UAC once at apply. Alternative: notify only for them.

[25] https://learn.microsoft.com/en-us/windows/msix/non-store-developer-updates
