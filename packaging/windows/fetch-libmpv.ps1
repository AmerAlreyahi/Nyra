# SPDX-License-Identifier: GPL-3.0-or-later
# Downloads the pinned shinchiro/mpv-winbuild-cmake libmpv (ADR 0002, ADR 0010), checks it against
# GitHub's own asset digest and the pinned MPV_WIN_SHA256 (when set), and unpacks libmpv-2.dll.
# usage (CI, GH_TOKEN set): pwsh packaging/windows/fetch-libmpv.ps1 <out dir>
# Writes MPV_DLL and MPV_ASSET to $GITHUB_ENV when it exists.
param([Parameter(Mandatory = $true)][string]$Out)
$ErrorActionPreference = 'Stop'
if (-not $env:MPV_WIN_TAG) { throw 'MPV_WIN_TAG is not set' }
$rel = gh api "repos/shinchiro/mpv-winbuild-cmake/releases/tags/$env:MPV_WIN_TAG" | ConvertFrom-Json
$asset = $rel.assets | Where-Object { $_.name -match '^mpv-dev-x86_64-\d{8}-git-[0-9a-f]+\.7z$' } | Select-Object -First 1
if (-not $asset) { throw "no mpv-dev-x86_64 asset in release $env:MPV_WIN_TAG" }
$archive = Join-Path $env:RUNNER_TEMP 'mpv-dev.7z'
Invoke-WebRequest $asset.browser_download_url -OutFile $archive
$sha = (Get-FileHash $archive -Algorithm SHA256).Hash.ToLower()
Write-Host "asset $($asset.name) sha256 $sha (GitHub digest: $($asset.digest))"
if ($asset.digest -and $asset.digest -ne "sha256:$sha") { throw "SHA256 differs from GitHub's asset digest" }
if ($env:MPV_WIN_SHA256 -and $env:MPV_WIN_SHA256 -ne $sha) { throw 'SHA256 differs from the pinned MPV_WIN_SHA256' }
if (-not $env:MPV_WIN_SHA256) { Write-Host "::warning::MPV_WIN_SHA256 not pinned yet; pin $sha" }
if ($env:GITHUB_STEP_SUMMARY) {
  "### libmpv (Windows)`n| tag | asset | sha256 |`n|---|---|---|`n| $env:MPV_WIN_TAG | $($asset.name) | ``$sha`` |" >> $env:GITHUB_STEP_SUMMARY
}
New-Item -ItemType Directory -Force $Out | Out-Null
7z e $archive "-o$Out" libmpv-2.dll -y | Out-Null
$dll = Join-Path (Resolve-Path $Out) 'libmpv-2.dll'
if (-not (Test-Path $dll)) { throw 'libmpv-2.dll is not in the archive' }
Write-Host "libmpv-2.dll: $((Get-Item $dll).Length) bytes"
if ($env:GITHUB_ENV) {
  "MPV_DLL=$($dll -replace '\\','/')" >> $env:GITHUB_ENV
  "MPV_ASSET=$($asset.name)" >> $env:GITHUB_ENV
}
