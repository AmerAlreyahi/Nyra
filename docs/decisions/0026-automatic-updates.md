# 0026 — Automatic updates: one small updater, each installer applies its own kind

- Status: **accepted (owner, 2026-12-17)**. Spec: [`docs/specs/updates.md`](../specs/updates.md) (UPD).
- Owner inputs: AGENTS.md "Owner decisions, 2026-12-17": the check is **on by default**, updates
  **reach users automatically**, the switch stays in Settings › Network & privacy; **from v0.2 on,
  every installer on every OS receives later versions automatically**. v0.1.0 has no updater.
- Amends: ADR [0004](0004-windows-msix.md) Consequences ("No custom updater on Windows; Store / App
  Installer handle it"): true again for the Store at 1.0, not for the GitHub channels of v0.2.
- Rules: AGENTS.md rule 3 (drafts until the owner publishes), 4 (owner exception, switch kept),
  5 (no secrets in the repo), "Performance is the first rule" (no idle work, nothing on the UI thread).

## Context

- What ships (v0.1.0 release page; `.github/workflows/ci.yml:216-545`): `Nyra-Setup-x64.exe`
  (Inno Setup 6, per user, `%LOCALAPPDATA%\Programs\Nyra`, AppId `{3EB7365D-…E287}`,
  `packaging/windows/nyra.iss:19`), `nyra-windows-x64.zip`, `nyra-x86_64.AppImage`,
  `nyra-linux-x64.tar.gz`, `Nyra-macos-arm64.dmg` (ad-hoc signed, `packaging/macos/build-dmg.sh:30`),
  `SHA256SUMS.txt`. The **MSIX** is built and test-signed in CI (`ci.yml:393-450`) but was not
  attached to v0.1.0. Nothing is code-signed by a trusted CA.
- There is **no release workflow** yet (handover 2026-12-17 §4): the v0.1.0 assets came from an
  `app-build` run. No network crate is in the tree (`crates/lucidra-app/src/network.rs:18-21`);
  `windows` 0.62, `zbus` 5, `objc2`, `flate2` and `blake3` are (`Cargo.lock`).
- `nyra.iss:28` sets `UsePreviousAppDir=no`: a silent upgrade without `/DIR` would install a
  second copy at the default folder for anyone who picked another one.
- libmpv is loaded lazily by path from beside the binary (ADR 0010). Swapping files under a running
  copy could make the old binary load the new library later, so no channel swaps while running.

## Options considered (verified 2026-12-17)

| Option | Covers | Signature check | Delta | Licence | Why not (or why) |
|---|---|---|---|---|---|
| **Velopack** (Rust core, `vpk` CLI) | Windows Setup + MSI + portable, macOS `.pkg`, Linux AppImage only [1][2][3][4] | SHA-256 of each package in its feed [5]; no publisher key found in its docs | yes [6] | MIT [6] | Its own installer to `%LocalAppData%\{packId}` [2]: replaces Inno, so the AppId, install folder, uninstaller entry and our "Open with" keys all change (migration needed). macOS docs say signing **and notarization are required** [4]. `vpk` needs the .NET 8 SDK in CI [7]. No MSIX, no tar.gz. |
| **`self_update`** crate | single binaries, tar/zip, `.app` swap, multi-file `MoveAll` with rollback [8] | zipsign on archives (feature `signatures`) [8] | no | MIT [9] | Good swap logic, but the GitHub backend uses the REST API, reqwest is the default client, the signatures cover archives only (not Setup exe / MSIX / AppImage), and it does not run installers. 3 of 6 channels. |
| **cargo-dist + axoupdater** | apps installed by dist's shell / PowerShell installers, found through dist's install receipts [10][11] | not documented [10][11] | no | MIT OR Apache-2.0 [11] | Experimental; needs dist's installers instead of ours; 0 of our 6 channels as they are. |
| **cargo-packager-updater** | NSIS, WiX, AppImage, `.app` [12] | `.sig` per artifact [12] | no | — | No Inno, no MSIX, no tar; pulls reqwest (and its async stack) [12]. |
| **MSIX `.appinstaller`** | MSIX installed *from an .appinstaller file*, Windows 10 2004+ [13] | Windows checks the package signature | block map | OS | The OS checks on its own schedule, so the app's switch cannot stop the calls (AC-UPD-4); `ms-appinstaller:` links are off by default since Dec 2023 [14]; an MSIX installed from the `.msix` itself has no App Installer entry [13]. |
| **AppImageUpdate / zsync** | AppImage, `gh-releases-zsync|owner|repo|latest|file.zsync` [15][16] | zsync hash, no publisher key | yes [15] | external tool | The app must ship or find AppImageUpdate to self-update [15]. Kept as a free extra: we embed the update info so AppImageLauncher / Gear Lever users can update too. |
| **Sparkle** (macOS) | `.app`, EdDSA-signed updates [17] | ed25519 | yes | MIT | macOS only; an Objective-C framework embedded in the bundle; ad-hoc signing can stop it from loading under Library Validation; translocated apps can't update [17]. |
| **Small own updater** (chosen) | all 6 channels, each applied by its own installer or an atomic rename | minisign ed25519 on the manifest and every asset | no (v0.2) | ours (GPL) + MIT/Apache crates | ~1 crate, blocking, no async runtime; every hard step (install) is delegated to a proven tool. |

## Decision

1. **One crate, `lucidra-update`** (folder `crates/lucidra-update/`, small files: `feed`, `download`,
   `verify`, `apply/{setup,msix,swap}`, `channel`, `state`). Deps: **`ureq` 3** (MIT OR Apache-2.0,
   blocking, `default-features = false`, rustls with the `ring` provider) [18] and
   **`minisign-verify` 0.3** (MIT, no dependencies, streaming verify) [19]; `flate2` (in the tree)
   + `tar` (MIT/Apache) for the archive channels. No async runtime. Size target ≤ +2.4 MB (owner accepted +2.34 MB, 2026-12-17) on
   `nyra.exe`, measured in the PR.
2. **The channel is a file, not a guess.** Each package writes one line beside the binary:
   `channel` = `setup` (Inno `[Files]`), `zip`, `msix`, `tar`, `appimage` (inside the AppDir; the
   file to replace is `$APPIMAGE`), `dmg` (`Nyra.app/Contents/Resources/channel`); `store` at 1.0.
   No file (cargo run, a distro or Flatpak package later) = **unmanaged**: check and notify only.
   `store` = no self-update (the Store updates it; Store policy [20]).
3. **Feed: GitHub Releases, no API.** Every release carries `nyra-update.json` +
   `nyra-update.json.minisig`, fetched from
   `https://github.com/AmerAlreyahi/Nyra/releases/latest/download/nyra-update.json` [21]
   (drafts and pre-releases are never "latest"; no API rate limit). Manifest:
   `{ "version": "0.3.0", "notes": "<release URL>", "assets": { "<channel>-<os>-<arch>":
   { "name", "size" } } }`. Each asset also has `<name>.minisig`. Request headers: a fixed
   `User-Agent: Nyra` and nothing else: no version, no id (only the IP any download shows).
4. **Verification.** The app embeds **two** minisign public keys (active + spare, ADR 0004's
   minisign model). The manifest must verify against one of them, its `version` must be **greater**
   than the running one (semver; never a downgrade or pre-release), and the downloaded asset must
   verify against its own `.minisig` (streamed while it downloads, checked again right before
   apply). Any failure: the file is deleted, nothing is applied, the row says "Couldn't verify the
   update" and the next attempt is the next check. MSIX and Inno also keep their own checks
   (Windows refuses an MSIX from another publisher).
5. **Timing, no timers.** A check runs on a background thread (spawned after the first frame,
   exits when done; 0 threads at idle) **at start-up** and **when a Nyra window gains focus** if
   the last successful check is ≥ 24 h old (a failed one is retried at most once an hour on the
   same triggers). A tray-only session (music, no window) checks at start-up only. "Check now" in
   Settings always works, even with the switch off (the user asked).
6. **Download in the background, resumable.** To `<cache>/nyra/updates/<version>/<name>.part`,
   64 KiB reused buffer, lowest thread priority; resume with `Range` and accept only `206` +
   `Content-Range`, else restart from 0 (the git-lfs rule [22]; GitHub's CDN range support is not
   documented, so both paths are tested). Renamed to its final name only after it verifies. One
   version kept; older staged versions deleted. **Metered** (Windows connection cost via `windows`;
   Linux NetworkManager `Metered` via `zbus`) or **Saver mode** (ADR 0025): check, don't download;
   the row offers "Download (35 MB)". ponytail: macOS reports unmetered; read `NWPath.isExpensive`
   when a user asks.
7. **Apply when Nyra quits, automatically; "Restart now" is optional.** Updates reach users without
   a click and never interrupt a photo, a film or music. A quiet toast once per version: "Nyra
   0.3.0 is ready. It installs when you close Nyra. · Restart now · ✕" (not shown during full-screen
   video or a slideshow; shown when they end). If Nyra was killed, the update waits for the next
   quit. Per channel:

| Channel | Apply (on quit, or "Restart now" = apply + relaunch) | Elevation | Rollback |
|---|---|---|---|
| Windows Setup | Launch the staged `Nyra-Setup-x64.exe /VERYSILENT /SUPPRESSMSGBOXES /CURRENTUSER /NORESTART /FORCECLOSEAPPLICATIONS /DIR="<current folder>" /LOG="<cache>\update.log"` [23], then exit. `nyra.iss` gains a `[Run]` entry that relaunches only with `/relaunch=1`. Same **AppId**, same folder, same uninstaller. If Windows logs off first: a `HKCU\…\RunOnce` value with the same command, removed after a normal apply. | none (per user, the default). A per-machine install (admin chose "all users") asks UAC once at apply. | Setup exit code ≠ 0 [24] = failed: the old install stays, logged, retried next quit once, then the row shows "Update failed · Retry". |
| MSIX | `PackageManager.AddPackageByUriAsync(file, AddPackageOptions { DeferRegistrationWhenPackagesAreInUse = true })` [25][26]: Windows registers it when Nyra is not running. Release MSIX versions are `X.Y.Z.0`. | none | Windows deploys transactionally; on error the old package stays. Needs the **same signing certificate** every release. |
| Portable zip | Payload `nyra-windows-x64.tar.gz`: extract to `<folder>\.update-<ver>\`, then rename each current file to `*.old` and move the new ones in (same volume; Windows allows renaming a running exe). | none if the folder is writable; else notify only | Any step fails: move the `.old` files back. `.old` deleted on the next good start. |
| tar.gz (Linux) | Same as zip, payload `nyra-linux-x64.tar.gz`. | none if writable (home); `/opt` etc. = notify only | Same. |
| AppImage | Download beside `$APPIMAGE`, `chmod 0755`, `rename()` over it (atomic). Also embeds `gh-releases-zsync|AmerAlreyahi|Nyra|latest|nyra-x86_64.AppImage.zsync` (+ `.zsync` asset) for external updaters [16]. | none if writable | The rename is atomic: old file or new file, never half. Old copy kept as `.old` until the next good start. |
| macOS dmg | Payload `Nyra-macos-arm64.app.tar.gz`, extracted next to the bundle (`.Nyra.app.update`), then two renames. Not quarantined (only opted-in apps set the flag [27]), so no Gatekeeper prompt; the bundle keeps its ad-hoc signature. Translocated or read-only (`/AppTranslocation/`, a dmg) = notify "Move Nyra to Applications to get updates". | none if `/Applications` is writable (admin users); else notify | Rename back on failure; `.old` bundle kept until the next good start. |

8. **Crash on first start of the new version.** For the swap channels a marker `update-pending`
   counts starts of the new version; the first frame clears it. Two starts without a frame put the
   `.old` copy back. ponytail: Setup and MSIX have no post-install rollback; the CI N→N+1 test
   and the owner's draft test cover them.
9. **What the user sees.** Settings › General › Updates: "Check for updates automatically" (switch, on),
   a status line ("Up to date · checked today 09:12", "0.3.0 ready · installs when you close
   Nyra", "Couldn't check · offline", "Updates come from your package manager"), "Check now",
   "What's new" (opens the release page: user-triggered). Network & privacy lists it as a
   `network::FEATURES` entry: *what*: "your IP address, as with any download"; *where*: "github.com
   (GitHub Releases)"; same switch. After an update, one toast: "Updated to 0.3.0 · What's new".
   EN + AR strings, RTL mirrored, both themes. Offline: one failed request, no retry storm, no
   error dialog.
10. **Release workflow** (new `.github/workflows/release.yml`, `workflow_dispatch` with the
    version, run by the owner): build every package (the `app-build` steps, shared) → job
    **`sign`** in the GitHub **Environment `release`** (required reviewer: the owner) with secrets
    `UPDATE_MINISIGN_KEY` + `UPDATE_MINISIGN_PASSWORD`: `minisign -S` on every asset and on
    `nyra-update.json`, `SHA256SUMS.txt` → **`update-e2e`** (spec AC-UPD-1) → `gh release create
    vX.Y.Z --draft --target $GITHUB_SHA`. Never published by CI; the owner tests the draft and
    publishes it; **publishing is the moment users start updating** (within ~24 h). A bad
    published release: turn it back to draft (stops further downloads) and ship X.Y.Z+1 (no
    downgrades).
11. **v0.1.0 users: one manual step.** Release notes and README: "Nyra 0.1.0 can't update itself.
    Install 0.2.0 once over it (Setup upgrades in place, same AppId; AppImage: replace the file;
    macOS: drag over the old app; zip/tar: unpack over the old folder). From 0.2.0 on, updates
    come by themselves." No data migration needed.

## Consequences

- First network code in Nyra: `network::FEATURES` gains its first entry and the dependency guard
  in `network_tests.rs` now expects `ureq`. PRIVACY.md line 10 changes to "on by default, never
  installs a version not signed with Nyra's key, switch in Settings".
- The signing key is now the root of trust for every installed copy. Losing it means the spare key
  must sign the next release; leaking it means rotating to the spare in a release signed by the
  spare. Keys never touch the repo.
- Without paid certificates: SmartScreen still warns on the **first** Setup download from a browser;
  in-app updates are downloaded without a Mark of the Web, so they install silently (to confirm on
  the owner's PC, manual test). macOS keeps the one-time "Open Anyway" on first install [28].
- ponytail: no delta updates (whole package: ~46 MB Windows, mostly libmpv); add Velopack-style
  deltas or zsync for all channels if download size becomes a complaint.
- ponytail: no notify-only mode; the switch is all-or-nothing (off = no calls). Add "Notify me
  instead" if users ask.

## Owner actions

1. **Update signing keys (free, required).** On your PC: `minisign -G -p nyra-update.pub -s
   nyra-update.key` (set a password), and a second, spare pair the same way. Keep both secret
   keys offline (password manager + USB). In GitHub › Nyra › Settings › Environments: create
   `release` with yourself as required reviewer and add secrets `UPDATE_MINISIGN_KEY` (contents of
   `nyra-update.key`) and `UPDATE_MINISIGN_PASSWORD`. Give the agent the two **public** keys
   (`.pub`, not secret) to embed.
2. **MSIX certificate (free, required for the MSIX channel).** Create the stable test certificate
   and set `MSIX_TEST_PFX` / `MSIX_TEST_PFX_PASSWORD` (ADR 0004). Without it every build has a new
   publisher and MSIX updates fail. Users still import the `.cer` once (admin).
3. **Windows code signing (paid, optional).** Not needed for updates. It removes SmartScreen's
   "Unknown publisher" on first install. Azure Artifact Signing is $9.99/month but open to
   individuals only in the USA and Canada [29]; otherwise an OV certificate on a hardware token
   or cloud HSM (~US$200-400/year). The Store signs for free at 1.0.
4. **Apple Developer ID (US$99/year, optional) [28].** Removes "Open Anyway" on first install
   (notarization). Updates work without it. Recommended at 1.0, not for v0.2.
5. **Publish each draft** only after installing it; publishing starts the rollout.

## Sources

[1] https://docs.velopack.io/ · [2] https://docs.velopack.io/packaging/operating-systems/windows ·
[3] https://docs.velopack.io/packaging/operating-systems/linux ·
[4] https://docs.velopack.io/packaging/operating-systems/macos ·
[5] https://docs.velopack.io/reference/cs/Velopack/VelopackAsset/properties/SHA256 ·
[6] https://github.com/velopack/velopack · [7] https://docs.velopack.io/troubleshooting/faq ·
[8] https://github.com/jaemk/self_update · [9] https://crates.io/crates/self_update ·
[10] https://axodotdev.github.io/cargo-dist/book/installers/updater.html ·
[11] https://github.com/axodotdev/axoupdater ·
[12] https://docs.rs/cargo-packager-updater/latest/cargo_packager_updater/ ·
[13] https://learn.microsoft.com/en-us/windows/msix/app-installer/auto-update-and-repair--overview ·
[14] https://www.microsoft.com/en-us/msrc/blog/2023/12/microsoft-addresses-app-installer-abuse ·
[15] https://docs.appimage.org/packaging-guide/optional/updates.html ·
[16] https://appimage-builder.readthedocs.io/en/latest/advanced/updates.html ·
[17] https://sparkle-project.org/documentation/ · [18] https://crates.io/crates/ureq ·
[19] https://crates.io/crates/minisign-verify ·
[20] https://learn.microsoft.com/en-us/windows/apps/publish/store-policies ·
[21] https://docs.github.com/en/repositories/releasing-projects-on-github/linking-to-releases ·
[22] https://sources.debian.org/src/git-lfs/3.6.1-1/tq/basic_download.go ·
[23] https://jrsoftware.org/ishelp/topic_setupcmdline.htm ·
[24] https://jrsoftware.org/ishelp/topic_setupexitcodes.htm ·
[25] https://learn.microsoft.com/en-us/windows/msix/non-store-developer-updates ·
[26] https://learn.microsoft.com/en-us/uwp/api/windows.management.deployment.addpackageoptions.deferregistrationwhenpackagesareinuse ·
[27] https://eclecticlight.co/2025/12/08/who-decides-to-quarantine-files/ ·
[28] https://eclecticlight.co/2024/10/01/living-without-notarization/ ·
[29] https://azure.microsoft.com/en-us/pricing/details/artifact-signing/
