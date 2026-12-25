# SPDX-License-Identifier: GPL-3.0-or-later
# Downloads the pinned ANGLE (OpenGL ES on Direct3D 11, ADR 0029) and unpacks libEGL.dll and
# libGLESv2.dll. Google publishes no builds of it; Electron's official release holds Chromium's, and
# publishes its checksums. (43 is the last major version with the two as files of their own.)
# usage (CI): pwsh packaging/windows/fetch-angle.ps1 <out dir>
# Writes ANGLE_DIR to $GITHUB_ENV when it exists.
param([Parameter(Mandatory = $true)][string]$Out)
$ErrorActionPreference = 'Stop'
$version = 'v43.10.1'
$sha256 = 'ff9986831bf094c492caa2cfc34c0a8a769841f0973866f23f24388b8041c15a'
$archive = Join-Path $env:RUNNER_TEMP 'electron.zip'
Invoke-WebRequest "https://github.com/electron/electron/releases/download/$version/electron-$version-win32-x64.zip" -OutFile $archive
$got = (Get-FileHash $archive -Algorithm SHA256).Hash.ToLower()
if ($got -ne $sha256) { throw "SHA256 $got differs from the pinned $sha256" }
New-Item -ItemType Directory -Force $Out | Out-Null
7z e $archive "-o$Out" libEGL.dll libGLESv2.dll -y | Out-Null
Remove-Item $archive
foreach ($dll in 'libEGL.dll', 'libGLESv2.dll') {
  if (-not (Test-Path (Join-Path $Out $dll))) { throw "$dll is not in the archive" }
}
if ($env:GITHUB_ENV) { "ANGLE_DIR=$((Resolve-Path $Out).Path -replace '\\','/')" >> $env:GITHUB_ENV }
