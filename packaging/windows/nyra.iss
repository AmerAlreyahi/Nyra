; SPDX-License-Identifier: GPL-3.0-or-later
; Nyra's TEST installer (Inno Setup 6), until MSIX signing exists (ADR 0004: MSIX stays the
; release format). Per-user: no admin, installs to %LOCALAPPDATA%\Programs\Nyra, a Start-menu
; shortcut, an optional desktop shortcut, an uninstaller in Settings > Apps.
;
; CI (app-build): iscc /DAppVersion=<Cargo version> /DSource=<staged folder> /DOutDir=<dir> nyra.iss
#ifndef AppVersion
  #define AppVersion "0.0.0"
#endif
#ifndef Source
  #define Source "..\..\dist\nyra-windows-x64"
#endif
#ifndef OutDir
  #define OutDir "..\..\dist\upload"
#endif

[Setup]
; (the same id as every Lucidra build: Nyra upgrades an existing Lucidra install in place)
AppId={{3EB7365D-601B-4B45-AAB0-8370E50DE287}
AppName=Nyra
AppVersion={#AppVersion}
AppVerName=Nyra {#AppVersion} (test build)
AppPublisher=Nyra
VersionInfoVersion={#AppVersion}
DefaultDirName={autopf}\Nyra
DefaultGroupName=Nyra
; An upgrade (manual or silent) lands in the folder the user installed to (UsePreviousAppDir is
; on by default); only the old Lucidra folder is not reused: see InitializeSetup/DefaultDirName below.
DisableProgramGroupPage=yes
PrivilegesRequired=lowest
PrivilegesRequiredOverridesAllowed=dialog
ArchitecturesAllowed=x64compatible
ArchitecturesInstallIn64BitMode=x64compatible
MinVersion=10.0.17763
OutputDir={#OutDir}
OutputBaseFilename=Nyra-Setup-x64
SetupIconFile=..\icons\nyra.ico
UninstallDisplayIcon={app}\nyra.exe
UninstallDisplayName=Nyra
Compression=lzma2
SolidCompression=yes
WizardStyle=modern
; OpenCircle's installer look (owner, 2026-12-16): a navy side panel with the logo and a cyan edge,
; the icon tile at the top, pale pages; no licence page (LICENSE.txt is still installed)
WizardImageFile=wizard\side-100.bmp,wizard\side-150.bmp,wizard\side-200.bmp
WizardSmallImageFile=wizard\small-100.bmp,wizard\small-150.bmp,wizard\small-200.bmp
WizardImageStretch=no
CloseApplications=yes
; Explorer refreshes "Open with" at once (review should-fix 10); also makes the installer call SHChangeNotify, so the Start menu drops the old icon
ChangesAssociations=yes

[Languages]
Name: "en"; MessagesFile: "compiler:Default.isl"
; ponytail: English wizard only; add compiler:Languages\Arabic.isl once its Inno version is pinned.

[Tasks]
Name: "desktopicon"; Description: "{cm:CreateDesktopIcon}"; GroupDescription: "{cm:AdditionalIcons}"; Flags: unchecked

[InstallDelete]
; the YouTube helpers of the version before: their files change names from one to the next
Type: filesandordirs; Name: "{app}\tube"
; Upgrading a Lucidra install (same AppId): the old program folder (only the program: no user data lives
; here, it is in %APPDATA%\lucidra and %LOCALAPPDATA%\lucidra, which Nyra moves itself) and the old shortcuts.
Type: filesandordirs; Name: "{autopf}\Lucidra"
Type: files; Name: "{autoprograms}\Lucidra.lnk"
Type: files; Name: "{autodesktop}\Lucidra.lnk"

[Files]
Source: "{#Source}\nyra.exe"; DestDir: "{app}"; Flags: ignoreversion
; the tagging helper (ADR 0022): its own executable beside nyra.exe
Source: "{#Source}\nyra-tag.exe"; DestDir: "{app}"; Flags: ignoreversion
Source: "{#Source}\LICENSE.txt"; DestDir: "{app}"; Flags: ignoreversion
Source: "{#Source}\LICENSES\*"; DestDir: "{app}\LICENSES"; Flags: ignoreversion recursesubdirs
; libmpv for audio and video (ADR 0010), next to nyra.exe, and its notice
Source: "{#Source}\libmpv-2.dll"; DestDir: "{app}"; Flags: ignoreversion
Source: "{#Source}\NOTICE-libmpv.txt"; DestDir: "{app}"; Flags: ignoreversion
; ANGLE: films stay on the graphics card (ADR 0029)
Source: "{#Source}\libEGL.dll"; DestDir: "{app}"; Flags: ignoreversion
Source: "{#Source}\libGLESv2.dll"; DestDir: "{app}"; Flags: ignoreversion
; the helpers of YouTube links (ADR 0032)
Source: "{#Source}\tube\*"; DestDir: "{app}\tube"; Flags: ignoreversion recursesubdirs
; for the PCs whose graphics driver brings no Vulkan: libmpv does not load without one
Source: "{#Source}\compat\vulkan-1.dll"; DestDir: "{app}\compat"; Flags: ignoreversion

[Registry]
; "Open with" Nyra for the image types the Viewer opens (AC-VIEW-1) and the video types the
; Player opens (AC-VIDEO-1), per user (HKA = HKCU
; here). Nyra is only added to each type's Open with list (OpenWithProgids): the default
; app stays the user's choice. The list equals lucidra_media::image::format::extensions()
; (test crates/lucidra-app/tests/associations.rs).
Root: HKA; Subkey: "Software\Classes\Nyra.Image"; ValueType: string; ValueName: ""; ValueData: "Image (Nyra)"; Flags: uninsdeletekey
Root: HKA; Subkey: "Software\Classes\Nyra.Image\DefaultIcon"; ValueType: string; ValueName: ""; ValueData: "{app}\nyra.exe,0"
Root: HKA; Subkey: "Software\Classes\Nyra.Image\shell\open\command"; ValueType: string; ValueName: ""; ValueData: """{app}\nyra.exe"" ""%1"""
Root: HKA; Subkey: "Software\Classes\Applications\nyra.exe"; ValueType: string; ValueName: "FriendlyAppName"; ValueData: "Nyra"; Flags: uninsdeletekey
Root: HKA; Subkey: "Software\Classes\Applications\nyra.exe\shell\open\command"; ValueType: string; ValueName: ""; ValueData: """{app}\nyra.exe"" ""%1"""
Root: HKA; Subkey: "Software\Classes\Applications\nyra.exe\SupportedTypes"; ValueType: string; ValueName: ".jpg"; ValueData: ""
Root: HKA; Subkey: "Software\Classes\Applications\nyra.exe\SupportedTypes"; ValueType: string; ValueName: ".jpeg"; ValueData: ""
Root: HKA; Subkey: "Software\Classes\Applications\nyra.exe\SupportedTypes"; ValueType: string; ValueName: ".jpe"; ValueData: ""
Root: HKA; Subkey: "Software\Classes\Applications\nyra.exe\SupportedTypes"; ValueType: string; ValueName: ".jfif"; ValueData: ""
Root: HKA; Subkey: "Software\Classes\Applications\nyra.exe\SupportedTypes"; ValueType: string; ValueName: ".png"; ValueData: ""
Root: HKA; Subkey: "Software\Classes\Applications\nyra.exe\SupportedTypes"; ValueType: string; ValueName: ".apng"; ValueData: ""
Root: HKA; Subkey: "Software\Classes\Applications\nyra.exe\SupportedTypes"; ValueType: string; ValueName: ".gif"; ValueData: ""
Root: HKA; Subkey: "Software\Classes\Applications\nyra.exe\SupportedTypes"; ValueType: string; ValueName: ".webp"; ValueData: ""
Root: HKA; Subkey: "Software\Classes\Applications\nyra.exe\SupportedTypes"; ValueType: string; ValueName: ".bmp"; ValueData: ""
Root: HKA; Subkey: "Software\Classes\Applications\nyra.exe\SupportedTypes"; ValueType: string; ValueName: ".dib"; ValueData: ""
Root: HKA; Subkey: "Software\Classes\Applications\nyra.exe\SupportedTypes"; ValueType: string; ValueName: ".tif"; ValueData: ""
Root: HKA; Subkey: "Software\Classes\Applications\nyra.exe\SupportedTypes"; ValueType: string; ValueName: ".tiff"; ValueData: ""
Root: HKA; Subkey: "Software\Classes\Applications\nyra.exe\SupportedTypes"; ValueType: string; ValueName: ".ico"; ValueData: ""
Root: HKA; Subkey: "Software\Classes\Applications\nyra.exe\SupportedTypes"; ValueType: string; ValueName: ".tga"; ValueData: ""
Root: HKA; Subkey: "Software\Classes\Applications\nyra.exe\SupportedTypes"; ValueType: string; ValueName: ".qoi"; ValueData: ""
Root: HKA; Subkey: "Software\Classes\Applications\nyra.exe\SupportedTypes"; ValueType: string; ValueName: ".jxl"; ValueData: ""
Root: HKA; Subkey: "Software\Classes\Applications\nyra.exe\SupportedTypes"; ValueType: string; ValueName: ".svg"; ValueData: ""
Root: HKA; Subkey: "Software\Classes\Applications\nyra.exe\SupportedTypes"; ValueType: string; ValueName: ".cr2"; ValueData: ""
Root: HKA; Subkey: "Software\Classes\Applications\nyra.exe\SupportedTypes"; ValueType: string; ValueName: ".cr3"; ValueData: ""
Root: HKA; Subkey: "Software\Classes\Applications\nyra.exe\SupportedTypes"; ValueType: string; ValueName: ".nef"; ValueData: ""
Root: HKA; Subkey: "Software\Classes\Applications\nyra.exe\SupportedTypes"; ValueType: string; ValueName: ".arw"; ValueData: ""
Root: HKA; Subkey: "Software\Classes\Applications\nyra.exe\SupportedTypes"; ValueType: string; ValueName: ".dng"; ValueData: ""
Root: HKA; Subkey: "Software\Classes\Applications\nyra.exe\SupportedTypes"; ValueType: string; ValueName: ".raf"; ValueData: ""
Root: HKA; Subkey: "Software\Classes\Applications\nyra.exe\SupportedTypes"; ValueType: string; ValueName: ".orf"; ValueData: ""
Root: HKA; Subkey: "Software\Classes\Applications\nyra.exe\SupportedTypes"; ValueType: string; ValueName: ".rw2"; ValueData: ""
Root: HKA; Subkey: "Software\Classes\Applications\nyra.exe\SupportedTypes"; ValueType: string; ValueName: ".pef"; ValueData: ""
Root: HKA; Subkey: "Software\Classes\Applications\nyra.exe\SupportedTypes"; ValueType: string; ValueName: ".srw"; ValueData: ""
Root: HKA; Subkey: "Software\Classes\Applications\nyra.exe\SupportedTypes"; ValueType: string; ValueName: ".heic"; ValueData: ""
Root: HKA; Subkey: "Software\Classes\Applications\nyra.exe\SupportedTypes"; ValueType: string; ValueName: ".heif"; ValueData: ""
Root: HKA; Subkey: "Software\Classes\Applications\nyra.exe\SupportedTypes"; ValueType: string; ValueName: ".hif"; ValueData: ""
Root: HKA; Subkey: "Software\Classes\Applications\nyra.exe\SupportedTypes"; ValueType: string; ValueName: ".mkv"; ValueData: ""
Root: HKA; Subkey: "Software\Classes\Applications\nyra.exe\SupportedTypes"; ValueType: string; ValueName: ".mp4"; ValueData: ""
Root: HKA; Subkey: "Software\Classes\Applications\nyra.exe\SupportedTypes"; ValueType: string; ValueName: ".m4v"; ValueData: ""
Root: HKA; Subkey: "Software\Classes\Applications\nyra.exe\SupportedTypes"; ValueType: string; ValueName: ".mov"; ValueData: ""
Root: HKA; Subkey: "Software\Classes\Applications\nyra.exe\SupportedTypes"; ValueType: string; ValueName: ".webm"; ValueData: ""
Root: HKA; Subkey: "Software\Classes\Applications\nyra.exe\SupportedTypes"; ValueType: string; ValueName: ".avi"; ValueData: ""
Root: HKA; Subkey: "Software\Classes\Applications\nyra.exe\SupportedTypes"; ValueType: string; ValueName: ".wmv"; ValueData: ""
Root: HKA; Subkey: "Software\Classes\Applications\nyra.exe\SupportedTypes"; ValueType: string; ValueName: ".flv"; ValueData: ""
Root: HKA; Subkey: "Software\Classes\Applications\nyra.exe\SupportedTypes"; ValueType: string; ValueName: ".ts"; ValueData: ""
Root: HKA; Subkey: "Software\Classes\Applications\nyra.exe\SupportedTypes"; ValueType: string; ValueName: ".m2ts"; ValueData: ""
Root: HKA; Subkey: "Software\Classes\Applications\nyra.exe\SupportedTypes"; ValueType: string; ValueName: ".mts"; ValueData: ""
Root: HKA; Subkey: "Software\Classes\Applications\nyra.exe\SupportedTypes"; ValueType: string; ValueName: ".mpg"; ValueData: ""
Root: HKA; Subkey: "Software\Classes\Applications\nyra.exe\SupportedTypes"; ValueType: string; ValueName: ".mpeg"; ValueData: ""
Root: HKA; Subkey: "Software\Classes\Applications\nyra.exe\SupportedTypes"; ValueType: string; ValueName: ".ogv"; ValueData: ""
Root: HKA; Subkey: "Software\Classes\Applications\nyra.exe\SupportedTypes"; ValueType: string; ValueName: ".3gp"; ValueData: ""
Root: HKA; Subkey: "Software\Classes\Applications\nyra.exe\SupportedTypes"; ValueType: string; ValueName: ".vob"; ValueData: ""
Root: HKA; Subkey: "Software\Classes\Applications\nyra.exe\SupportedTypes"; ValueType: string; ValueName: ".asf"; ValueData: ""
Root: HKA; Subkey: "Software\Classes\Applications\nyra.exe\SupportedTypes"; ValueType: string; ValueName: ".divx"; ValueData: ""
Root: HKA; Subkey: "Software\Classes\Applications\nyra.exe\SupportedTypes"; ValueType: string; ValueName: ".mxf"; ValueData: ""
Root: HKA; Subkey: "Software\Classes\Applications\nyra.exe\SupportedTypes"; ValueType: string; ValueName: ".rm"; ValueData: ""
Root: HKA; Subkey: "Software\Classes\Applications\nyra.exe\SupportedTypes"; ValueType: string; ValueName: ".rmvb"; ValueData: ""
Root: HKA; Subkey: "Software\Classes\Applications\nyra.exe\SupportedTypes"; ValueType: string; ValueName: ".3g2"; ValueData: ""
Root: HKA; Subkey: "Software\Classes\Applications\nyra.exe\SupportedTypes"; ValueType: string; ValueName: ".f4v"; ValueData: ""
Root: HKA; Subkey: "Software\Classes\Applications\nyra.exe\SupportedTypes"; ValueType: string; ValueName: ".m2v"; ValueData: ""
Root: HKA; Subkey: "Software\Classes\Applications\nyra.exe\SupportedTypes"; ValueType: string; ValueName: ".m1v"; ValueData: ""
Root: HKA; Subkey: "Software\Classes\Applications\nyra.exe\SupportedTypes"; ValueType: string; ValueName: ".mpe"; ValueData: ""
Root: HKA; Subkey: "Software\Classes\Applications\nyra.exe\SupportedTypes"; ValueType: string; ValueName: ".ogm"; ValueData: ""
Root: HKA; Subkey: "Software\Classes\Applications\nyra.exe\SupportedTypes"; ValueType: string; ValueName: ".dv"; ValueData: ""
Root: HKA; Subkey: "Software\Classes\Applications\nyra.exe\SupportedTypes"; ValueType: string; ValueName: ".mk3d"; ValueData: ""
Root: HKA; Subkey: "Software\Classes\Applications\nyra.exe\SupportedTypes"; ValueType: string; ValueName: ".qt"; ValueData: ""
Root: HKA; Subkey: "Software\Classes\Applications\nyra.exe\SupportedTypes"; ValueType: string; ValueName: ".tp"; ValueData: ""
Root: HKA; Subkey: "Software\Classes\Applications\nyra.exe\SupportedTypes"; ValueType: string; ValueName: ".trp"; ValueData: ""
Root: HKA; Subkey: "Software\Classes\.jpg\OpenWithProgids"; ValueType: string; ValueName: "Nyra.Image"; ValueData: ""; Flags: uninsdeletevalue
Root: HKA; Subkey: "Software\Classes\.jpeg\OpenWithProgids"; ValueType: string; ValueName: "Nyra.Image"; ValueData: ""; Flags: uninsdeletevalue
Root: HKA; Subkey: "Software\Classes\.jpe\OpenWithProgids"; ValueType: string; ValueName: "Nyra.Image"; ValueData: ""; Flags: uninsdeletevalue
Root: HKA; Subkey: "Software\Classes\.jfif\OpenWithProgids"; ValueType: string; ValueName: "Nyra.Image"; ValueData: ""; Flags: uninsdeletevalue
Root: HKA; Subkey: "Software\Classes\.png\OpenWithProgids"; ValueType: string; ValueName: "Nyra.Image"; ValueData: ""; Flags: uninsdeletevalue
Root: HKA; Subkey: "Software\Classes\.apng\OpenWithProgids"; ValueType: string; ValueName: "Nyra.Image"; ValueData: ""; Flags: uninsdeletevalue
Root: HKA; Subkey: "Software\Classes\.gif\OpenWithProgids"; ValueType: string; ValueName: "Nyra.Image"; ValueData: ""; Flags: uninsdeletevalue
Root: HKA; Subkey: "Software\Classes\.webp\OpenWithProgids"; ValueType: string; ValueName: "Nyra.Image"; ValueData: ""; Flags: uninsdeletevalue
Root: HKA; Subkey: "Software\Classes\.bmp\OpenWithProgids"; ValueType: string; ValueName: "Nyra.Image"; ValueData: ""; Flags: uninsdeletevalue
Root: HKA; Subkey: "Software\Classes\.dib\OpenWithProgids"; ValueType: string; ValueName: "Nyra.Image"; ValueData: ""; Flags: uninsdeletevalue
Root: HKA; Subkey: "Software\Classes\.tif\OpenWithProgids"; ValueType: string; ValueName: "Nyra.Image"; ValueData: ""; Flags: uninsdeletevalue
Root: HKA; Subkey: "Software\Classes\.tiff\OpenWithProgids"; ValueType: string; ValueName: "Nyra.Image"; ValueData: ""; Flags: uninsdeletevalue
Root: HKA; Subkey: "Software\Classes\.ico\OpenWithProgids"; ValueType: string; ValueName: "Nyra.Image"; ValueData: ""; Flags: uninsdeletevalue
Root: HKA; Subkey: "Software\Classes\.tga\OpenWithProgids"; ValueType: string; ValueName: "Nyra.Image"; ValueData: ""; Flags: uninsdeletevalue
Root: HKA; Subkey: "Software\Classes\.qoi\OpenWithProgids"; ValueType: string; ValueName: "Nyra.Image"; ValueData: ""; Flags: uninsdeletevalue
Root: HKA; Subkey: "Software\Classes\.jxl\OpenWithProgids"; ValueType: string; ValueName: "Nyra.Image"; ValueData: ""; Flags: uninsdeletevalue
Root: HKA; Subkey: "Software\Classes\.svg\OpenWithProgids"; ValueType: string; ValueName: "Nyra.Image"; ValueData: ""; Flags: uninsdeletevalue
Root: HKA; Subkey: "Software\Classes\.cr2\OpenWithProgids"; ValueType: string; ValueName: "Nyra.Image"; ValueData: ""; Flags: uninsdeletevalue
Root: HKA; Subkey: "Software\Classes\.cr3\OpenWithProgids"; ValueType: string; ValueName: "Nyra.Image"; ValueData: ""; Flags: uninsdeletevalue
Root: HKA; Subkey: "Software\Classes\.nef\OpenWithProgids"; ValueType: string; ValueName: "Nyra.Image"; ValueData: ""; Flags: uninsdeletevalue
Root: HKA; Subkey: "Software\Classes\.arw\OpenWithProgids"; ValueType: string; ValueName: "Nyra.Image"; ValueData: ""; Flags: uninsdeletevalue
Root: HKA; Subkey: "Software\Classes\.dng\OpenWithProgids"; ValueType: string; ValueName: "Nyra.Image"; ValueData: ""; Flags: uninsdeletevalue
Root: HKA; Subkey: "Software\Classes\.raf\OpenWithProgids"; ValueType: string; ValueName: "Nyra.Image"; ValueData: ""; Flags: uninsdeletevalue
Root: HKA; Subkey: "Software\Classes\.orf\OpenWithProgids"; ValueType: string; ValueName: "Nyra.Image"; ValueData: ""; Flags: uninsdeletevalue
Root: HKA; Subkey: "Software\Classes\.rw2\OpenWithProgids"; ValueType: string; ValueName: "Nyra.Image"; ValueData: ""; Flags: uninsdeletevalue
Root: HKA; Subkey: "Software\Classes\.pef\OpenWithProgids"; ValueType: string; ValueName: "Nyra.Image"; ValueData: ""; Flags: uninsdeletevalue
Root: HKA; Subkey: "Software\Classes\.srw\OpenWithProgids"; ValueType: string; ValueName: "Nyra.Image"; ValueData: ""; Flags: uninsdeletevalue
Root: HKA; Subkey: "Software\Classes\.heic\OpenWithProgids"; ValueType: string; ValueName: "Nyra.Image"; ValueData: ""; Flags: uninsdeletevalue
Root: HKA; Subkey: "Software\Classes\.heif\OpenWithProgids"; ValueType: string; ValueName: "Nyra.Image"; ValueData: ""; Flags: uninsdeletevalue
Root: HKA; Subkey: "Software\Classes\.hif\OpenWithProgids"; ValueType: string; ValueName: "Nyra.Image"; ValueData: ""; Flags: uninsdeletevalue
; the video types the Player opens (AC-VIDEO-1): lucidra_player::video::EXTENSIONS
Root: HKA; Subkey: "Software\Classes\Nyra.Video"; ValueType: string; ValueName: ""; ValueData: "Video (Nyra)"; Flags: uninsdeletekey
Root: HKA; Subkey: "Software\Classes\Nyra.Video\DefaultIcon"; ValueType: string; ValueName: ""; ValueData: "{app}\nyra.exe,0"
Root: HKA; Subkey: "Software\Classes\Nyra.Video\shell\open\command"; ValueType: string; ValueName: ""; ValueData: """{app}\nyra.exe"" ""%1"""
Root: HKA; Subkey: "Software\Classes\.mkv\OpenWithProgids"; ValueType: string; ValueName: "Nyra.Video"; ValueData: ""; Flags: uninsdeletevalue
Root: HKA; Subkey: "Software\Classes\.mp4\OpenWithProgids"; ValueType: string; ValueName: "Nyra.Video"; ValueData: ""; Flags: uninsdeletevalue
Root: HKA; Subkey: "Software\Classes\.m4v\OpenWithProgids"; ValueType: string; ValueName: "Nyra.Video"; ValueData: ""; Flags: uninsdeletevalue
Root: HKA; Subkey: "Software\Classes\.mov\OpenWithProgids"; ValueType: string; ValueName: "Nyra.Video"; ValueData: ""; Flags: uninsdeletevalue
Root: HKA; Subkey: "Software\Classes\.webm\OpenWithProgids"; ValueType: string; ValueName: "Nyra.Video"; ValueData: ""; Flags: uninsdeletevalue
Root: HKA; Subkey: "Software\Classes\.avi\OpenWithProgids"; ValueType: string; ValueName: "Nyra.Video"; ValueData: ""; Flags: uninsdeletevalue
Root: HKA; Subkey: "Software\Classes\.wmv\OpenWithProgids"; ValueType: string; ValueName: "Nyra.Video"; ValueData: ""; Flags: uninsdeletevalue
Root: HKA; Subkey: "Software\Classes\.flv\OpenWithProgids"; ValueType: string; ValueName: "Nyra.Video"; ValueData: ""; Flags: uninsdeletevalue
Root: HKA; Subkey: "Software\Classes\.ts\OpenWithProgids"; ValueType: string; ValueName: "Nyra.Video"; ValueData: ""; Flags: uninsdeletevalue
Root: HKA; Subkey: "Software\Classes\.m2ts\OpenWithProgids"; ValueType: string; ValueName: "Nyra.Video"; ValueData: ""; Flags: uninsdeletevalue
Root: HKA; Subkey: "Software\Classes\.mts\OpenWithProgids"; ValueType: string; ValueName: "Nyra.Video"; ValueData: ""; Flags: uninsdeletevalue
Root: HKA; Subkey: "Software\Classes\.mpg\OpenWithProgids"; ValueType: string; ValueName: "Nyra.Video"; ValueData: ""; Flags: uninsdeletevalue
Root: HKA; Subkey: "Software\Classes\.mpeg\OpenWithProgids"; ValueType: string; ValueName: "Nyra.Video"; ValueData: ""; Flags: uninsdeletevalue
Root: HKA; Subkey: "Software\Classes\.ogv\OpenWithProgids"; ValueType: string; ValueName: "Nyra.Video"; ValueData: ""; Flags: uninsdeletevalue
Root: HKA; Subkey: "Software\Classes\.3gp\OpenWithProgids"; ValueType: string; ValueName: "Nyra.Video"; ValueData: ""; Flags: uninsdeletevalue
Root: HKA; Subkey: "Software\Classes\.vob\OpenWithProgids"; ValueType: string; ValueName: "Nyra.Video"; ValueData: ""; Flags: uninsdeletevalue
Root: HKA; Subkey: "Software\Classes\.asf\OpenWithProgids"; ValueType: string; ValueName: "Nyra.Video"; ValueData: ""; Flags: uninsdeletevalue
Root: HKA; Subkey: "Software\Classes\.divx\OpenWithProgids"; ValueType: string; ValueName: "Nyra.Video"; ValueData: ""; Flags: uninsdeletevalue
Root: HKA; Subkey: "Software\Classes\.mxf\OpenWithProgids"; ValueType: string; ValueName: "Nyra.Video"; ValueData: ""; Flags: uninsdeletevalue
Root: HKA; Subkey: "Software\Classes\.rm\OpenWithProgids"; ValueType: string; ValueName: "Nyra.Video"; ValueData: ""; Flags: uninsdeletevalue
Root: HKA; Subkey: "Software\Classes\.rmvb\OpenWithProgids"; ValueType: string; ValueName: "Nyra.Video"; ValueData: ""; Flags: uninsdeletevalue
Root: HKA; Subkey: "Software\Classes\.3g2\OpenWithProgids"; ValueType: string; ValueName: "Nyra.Video"; ValueData: ""; Flags: uninsdeletevalue
Root: HKA; Subkey: "Software\Classes\.f4v\OpenWithProgids"; ValueType: string; ValueName: "Nyra.Video"; ValueData: ""; Flags: uninsdeletevalue
Root: HKA; Subkey: "Software\Classes\.m2v\OpenWithProgids"; ValueType: string; ValueName: "Nyra.Video"; ValueData: ""; Flags: uninsdeletevalue
Root: HKA; Subkey: "Software\Classes\.m1v\OpenWithProgids"; ValueType: string; ValueName: "Nyra.Video"; ValueData: ""; Flags: uninsdeletevalue
Root: HKA; Subkey: "Software\Classes\.mpe\OpenWithProgids"; ValueType: string; ValueName: "Nyra.Video"; ValueData: ""; Flags: uninsdeletevalue
Root: HKA; Subkey: "Software\Classes\.ogm\OpenWithProgids"; ValueType: string; ValueName: "Nyra.Video"; ValueData: ""; Flags: uninsdeletevalue
Root: HKA; Subkey: "Software\Classes\.dv\OpenWithProgids"; ValueType: string; ValueName: "Nyra.Video"; ValueData: ""; Flags: uninsdeletevalue
Root: HKA; Subkey: "Software\Classes\.mk3d\OpenWithProgids"; ValueType: string; ValueName: "Nyra.Video"; ValueData: ""; Flags: uninsdeletevalue
Root: HKA; Subkey: "Software\Classes\.qt\OpenWithProgids"; ValueType: string; ValueName: "Nyra.Video"; ValueData: ""; Flags: uninsdeletevalue
Root: HKA; Subkey: "Software\Classes\.tp\OpenWithProgids"; ValueType: string; ValueName: "Nyra.Video"; ValueData: ""; Flags: uninsdeletevalue
Root: HKA; Subkey: "Software\Classes\.trp\OpenWithProgids"; ValueType: string; ValueName: "Nyra.Video"; ValueData: ""; Flags: uninsdeletevalue

; Lucidra's old "Open with" entries (they point at the exe that is gone). ponytail: the extensions' own
; OpenWithProgids values for Lucidra.Image stay (Windows ignores a missing ProgID); remove them one by one if one shows up.
Root: HKA; Subkey: "Software\Classes\Lucidra.Image"; Flags: deletekey dontcreatekey
Root: HKA; Subkey: "Software\Classes\Lucidra.Video"; Flags: deletekey dontcreatekey
Root: HKA; Subkey: "Software\Classes\Applications\lucidra.exe"; Flags: deletekey dontcreatekey

[Icons]
Name: "{autoprograms}\Nyra"; Filename: "{app}\nyra.exe"
Name: "{autodesktop}\Nyra"; Filename: "{app}\nyra.exe"; Tasks: desktopicon

[Run]
Filename: "{sys}\ie4uinit.exe"; Parameters: "-show"; Flags: runhidden skipifdoesntexist; StatusMsg: "Refreshing the icon cache..."
Filename: "{app}\nyra.exe"; Description: "{cm:LaunchProgram,Nyra}"; Flags: nowait postinstall skipifsilent

[Code]
// ADR 0026: the updater finds out how Nyra was installed from this file (`setup`): the next
// version is then applied by running its Setup silently over this folder.
procedure CurStepChanged(CurStep: TSetupStep);
begin
  if CurStep = ssPostInstall then
    SaveStringToFile(ExpandConstant('{app}\channel'), 'setup' + #13#10, False);
end;

function IsRelaunch: Boolean;
begin
  Result := ExpandConstant('{param:relaunch|0}') = '1';
end;

// The pale page colour of OpenCircle's installer (#F0F7FF; TColor is $00BBGGRR).
procedure InitializeWizard;
var
  Pale: TColor;
begin
  Pale := $00FFF7F0;
  WizardForm.Color := Pale;
  WizardForm.WelcomePage.Color := Pale;
  WizardForm.FinishedPage.Color := Pale;
  WizardForm.InnerPage.Color := Pale;
  WizardForm.MainPanel.Color := Pale;
  // Setup offers the folder of the previous install (an upgrade stays where the user put it);
  // the old Lucidra folder is the exception: Nyra gets its own, [InstallDelete] cleans the old one.
  if SameText(ExtractFileName(RemoveBackslash(WizardDirValue)), 'Lucidra') then
    WizardForm.DirEdit.Text := ExpandConstant('{autopf}\Nyra');
end;
