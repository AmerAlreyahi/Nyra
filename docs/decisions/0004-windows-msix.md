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
- Unsigned MSIX builds in CI only test the package layout; they do not install on normal machines.
