# SPDX-License-Identifier: GPL-3.0-or-later
# Installs a Lucidra MSIX test package (right-click > Run with PowerShell).
#
# Test packages are signed with a test certificate (ADR 0004). Windows installs an MSIX only when
# its signer is trusted in the LOCAL MACHINE "Trusted People" store (the current user's stores do
# not count for MSIX), and writing there needs an administrator: Windows asks once (UAC). The
# package itself is then installed for you, without admin. Once the certificate is trusted, a
# double-click on the .msix installs later builds signed by the same certificate.
$ErrorActionPreference = 'Stop'
$cer = Join-Path $PSScriptRoot 'Lucidra-test.cer'
$msix = Join-Path $PSScriptRoot 'Lucidra-x64.msix'
$cert = New-Object System.Security.Cryptography.X509Certificates.X509Certificate2($cer)
$trusted = Get-ChildItem Cert:\LocalMachine\TrustedPeople |
  Where-Object { $_.Thumbprint -eq $cert.Thumbprint }
if (-not $trusted) {
  Write-Host "Trusting the Lucidra test certificate ($($cert.Subject), $($cert.Thumbprint))..."
  $import = "Import-Certificate -FilePath '$cer' -CertStoreLocation Cert:\LocalMachine\TrustedPeople"
  Start-Process powershell.exe -Verb RunAs -Wait `
    -ArgumentList '-NoProfile', '-ExecutionPolicy', 'Bypass', '-Command', $import
}
Write-Host 'Installing Lucidra...'
Add-AppxPackage -Path $msix
Get-AppxPackage Lucidra | Select-Object Name, Version, InstallLocation | Format-List
Write-Host 'Done: Lucidra is in the Start menu.'
