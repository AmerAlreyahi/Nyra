# Microsoft Store: Nyra (from Partner Center, owner, 2026-12-15)

The app is reserved in Partner Center as **Nyra** (MSIX or PWA app, "In draft"). These values go
into the MSIX `AppxManifest.xml` exactly (case, spaces and punctuation must match):

| Manifest field | Value |
|---|---|
| `Package/Identity/Name` | `AmerAlreyahi.Nyra` |
| `Package/Identity/Publisher` | `CN=658C22F3-C82E-4F84-82B5-7503977789C2` |
| `Package/Properties/PublisherDisplayName` | `Amer Alreyahi` |
| `Package/Properties/DisplayName` | `Nyra` (the reserved name) |
| Package Family Name (PFN) | `AmerAlreyahi.Nyra_4ywyx2kvm9z1y` |
| Store ID | `9NNHBVW1W06D` |

These are public identifiers, not secrets.

## Plan (publishing session, after the trademark check and rename B)

- One x64 MSIX built in `release.yml` with the Windows SDK's `MakeAppx`/`MakePri`, uploaded
  **unsigned** (the Store re-signs it; no certificate is bought). A self-signed test copy for local
  install only, its key thrown away with the runner.
- Version mapping: the Store forbids 0 as the first part, so `X.Y.Z → (X+1).Y.Z.0`
  (0.1.0 → 1.1.0.0), the same rule as OpenCircle.
- `runFullTrust` (justification: "a desktop photo, video and music app packaged from Win32").
- `windows.fileTypeAssociation` "Open with" for the image, video and audio types the app opens.
- **Set as wallpaper:** a packaged app's new files under AppData are redirected to a private
  per-package folder that Windows' wallpaper setter cannot see. Write the wallpaper copy to a
  folder Windows can read (e.g. Pictures\Nyra) or map the path (OpenCircle study: `shareable`).
- The bundled mpv DLL ships inside the package (no downloaded code).
- Store assets from `packaging/icons/make-icons.py` (Square44/150, Wide310x150, StoreLogo, 300×300 tile).
- Privacy policy URL (required for Win32/Desktop Bridge apps): `docs/privacy.md` on GitHub.
- Reference study (OpenCircle): requirements, manifest template, CI commands and VM test list.
