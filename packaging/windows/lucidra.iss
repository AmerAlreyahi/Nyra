; SPDX-License-Identifier: GPL-3.0-or-later
; Lucidra's TEST installer (Inno Setup 6), until MSIX signing exists (ADR 0004: MSIX stays the
; release format). Per-user: no admin, installs to %LOCALAPPDATA%\Programs\Lucidra, a Start-menu
; shortcut, an optional desktop shortcut, an uninstaller in Settings > Apps.
;
; CI (app-build): iscc /DAppVersion=<Cargo version> /DSource=<staged folder> /DOutDir=<dir> lucidra.iss
#ifndef AppVersion
  #define AppVersion "0.0.0"
#endif
#ifndef Source
  #define Source "..\..\dist\lucidra-windows-x64"
#endif
#ifndef OutDir
  #define OutDir "..\..\dist\upload"
#endif

[Setup]
; (one id for every Lucidra build: a new one replaces the old in place)
AppId={{3EB7365D-601B-4B45-AAB0-8370E50DE287}
AppName=Lucidra
AppVersion={#AppVersion}
AppVerName=Lucidra {#AppVersion} (test build)
AppPublisher=Lucidra
VersionInfoVersion={#AppVersion}
DefaultDirName={autopf}\Lucidra
DefaultGroupName=Lucidra
DisableProgramGroupPage=yes
PrivilegesRequired=lowest
PrivilegesRequiredOverridesAllowed=dialog
ArchitecturesAllowed=x64compatible
ArchitecturesInstallIn64BitMode=x64compatible
MinVersion=10.0.17763
OutputDir={#OutDir}
OutputBaseFilename=Lucidra-Setup-x64
SetupIconFile=..\icons\lucidra.ico
UninstallDisplayIcon={app}\lucidra.exe
UninstallDisplayName=Lucidra
LicenseFile={#Source}\LICENSE.txt
Compression=lzma2
SolidCompression=yes
WizardStyle=modern
CloseApplications=yes

[Languages]
Name: "en"; MessagesFile: "compiler:Default.isl"
; ponytail: English wizard only; add compiler:Languages\Arabic.isl once its Inno version is pinned.

[Tasks]
Name: "desktopicon"; Description: "{cm:CreateDesktopIcon}"; GroupDescription: "{cm:AdditionalIcons}"; Flags: unchecked

[Files]
Source: "{#Source}\lucidra.exe"; DestDir: "{app}"; Flags: ignoreversion
Source: "{#Source}\LICENSE.txt"; DestDir: "{app}"; Flags: ignoreversion
Source: "{#Source}\LICENSES\*"; DestDir: "{app}\LICENSES"; Flags: ignoreversion recursesubdirs
; libmpv for audio and video (ADR 0010), next to lucidra.exe, and its notice
Source: "{#Source}\libmpv-2.dll"; DestDir: "{app}"; Flags: ignoreversion
Source: "{#Source}\NOTICE-libmpv.txt"; DestDir: "{app}"; Flags: ignoreversion

[Icons]
Name: "{autoprograms}\Lucidra"; Filename: "{app}\lucidra.exe"
Name: "{autodesktop}\Lucidra"; Filename: "{app}\lucidra.exe"; Tasks: desktopicon

[Run]
Filename: "{app}\lucidra.exe"; Description: "{cm:LaunchProgram,Lucidra}"; Flags: nowait postinstall skipifsilent
