# 0004 — Windows packaging: MSIX (Microsoft Store + signed .msix) and a portable zip

- Status: accepted by the owner in principle on 2026-12-06 ("sure" to Store / signed .msix / both,
  read as **both**; confirm before Phase 8 work starts)
- Replaces: the Setup exe / MSI line of PLAN.md §8 Phase 8 for Windows.

## Decision

- **MSIX** is the Windows installer: full-trust desktop app, file associations, "Open with" and
  "start with Windows" declared in the package manifest.
- Distributed through the **Microsoft Store** (Store signs it; updates through the Store) and as a
  **signed `.msix` on GitHub Releases** (signing via Azure Trusted Signing or an owner certificate;
  updates via an App Installer file).
- A **portable zip** stays for machines that block sideloading.
- Built in Windows CI with the Windows SDK (`makeappx`, `signtool`); `cargo-packager` (no MSIX
  support) remains for Linux and macOS.

## Consequences

- Package data lives in the per-package app data folder; caches remain safe to delete.
- No custom updater on Windows (Store / App Installer handle it); the minisign model stays for
  Linux/macOS artefacts.
- Unsigned MSIX builds do not install on normal machines; CI test-signs them (amendment below).

## Amendment (2026-12-06): test installers until signing exists

The owner's first Windows test asked for "something real, not using command line". Until MSIX
signing (Store or Trusted Signing) exists, CI's `app-build` job makes **test** builds, never
published (artifacts only):

- **`Lucidra-Setup-x64.exe`** — an Inno Setup installer (`packaging/windows/lucidra.iss`): per
  user, no admin (`%LOCALAPPDATA%\Programs\Lucidra`), Start-menu shortcut, optional desktop
  shortcut, uninstaller in Settings > Apps. It is the **test** installer only: **MSIX stays the
  release format**; the Inno script goes when signed MSIX ships.
- **`Lucidra-x64.msix`** — the release format, previewed (`packaging/msix/AppxManifest.xml`, built
  with the SDK's `makeappx`, signed with `signtool`): full trust (`runFullTrust`), version =
  Cargo's three parts + the CI run number (each test build upgrades the last). **No file-type
  associations yet**: Lucidra opens no file passed to it until the viewer and player land, so
  "Open with Lucidra" would be a broken promise; they are declared with that feature (jpg, png,
  webp, heic, mp3, flac, mp4, mkv … per PLAN.md §5).
- The portable zip stays.

**Test signing.** A test MSIX is signed with a **test certificate** until Store / Trusted Signing
exists. The manifest's `Publisher` is the certificate's subject (CI fills it in). Windows installs
an MSIX only if its signer is trusted in **Local Machine > Trusted People** (the current user's
stores do not count), which needs admin once: `Install-Lucidra-MSIX.ps1`, shipped next to the
package with the public `Lucidra-test.cer`, asks for UAC once, imports the certificate there and
installs the package for the user (`Add-AppxPackage`). CI installs it on the runner the same way
as a smoke test.

- Repository secrets **`MSIX_TEST_PFX`** (the PFX, base64) and **`MSIX_TEST_PFX_PASSWORD`** set:
  every build is signed with that one stable certificate, so the owner trusts it **once**.
- Not set (or a fork's pull request): each build makes a new self-signed certificate
  (`New-SelfSignedCertificate`, never stored, its random password masked) and ships its `.cer`;
  each such build must be trusted anew.

The owner creates the stable certificate once on Windows (PowerShell), keeps the PFX private, and
never commits it:

```powershell
$cert = New-SelfSignedCertificate -Type Custom -Subject 'CN=Lucidra Test' `
  -FriendlyName 'Lucidra test signing' -KeyUsage DigitalSignature `
  -CertStoreLocation Cert:\CurrentUser\My -NotAfter (Get-Date).AddYears(3) `
  -TextExtension @('2.5.29.37={text}1.3.6.1.5.5.7.3.3', '2.5.29.19={text}')
$password = Read-Host -AsSecureString 'PFX password'
Export-PfxCertificate -Cert $cert -FilePath "$env:USERPROFILE\lucidra-test.pfx" -Password $password
[Convert]::ToBase64String([IO.File]::ReadAllBytes("$env:USERPROFILE\lucidra-test.pfx")) | Set-Clipboard
# GitHub > lucidra > Settings > Secrets and variables > Actions > New repository secret:
#   MSIX_TEST_PFX          = (paste: the base64 now on the clipboard)
#   MSIX_TEST_PFX_PASSWORD = the password typed above
```
