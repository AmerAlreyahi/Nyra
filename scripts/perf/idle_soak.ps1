<#
.SYNOPSIS
  Idle CPU, RAM, handle, GDI/USER object and thread sampler for Nyra on Windows.
.DESCRIPTION
  Companion to scripts/perf/idle_soak.sh (modeled on OpenCircle soak-064-sample.ps1).
  Writes samples.csv and evaluates leak slopes + idle CPU/RAM budgets.
.EXAMPLE
  scripts\perf\idle_soak.ps1 -Seconds 60 -Every 2 -Warmup 10 -- target\release\nyra.exe --no-settings
#>
param(
  [int]$Seconds = 60,
  [int]$Every = 2,
  [double]$Warmup = 10,
  [int]$AppPid = 0,
  [string]$Out = "",
  # private bytes, not the working set: 225-234 MB measured idle on a real DX12 GPU (2026-12-22; the working set
  # there was 136-161 MB, PLAN.md section 2 budget 160 MB)
  [double]$MaxPrivateMb = 250.0,
  [double]$MaxIdleCpuPct = 1.0,
  [Parameter(ValueFromRemainingArguments = $true)][string[]]$Command
)
$ErrorActionPreference = "Stop"
if ($Command.Count -gt 0 -and $Command[0] -eq "--") { $Command = $Command[1..($Command.Count - 1)] }

Add-Type @"
using System;
using System.Runtime.InteropServices;
public static class NyraGdi {
  [DllImport("user32.dll")] public static extern uint GetGuiResources(IntPtr hProcess, uint uiFlags);
}
"@

$tmpDir = ""
if (-not $Out) {
  $tmpDir = Join-Path ([System.IO.Path]::GetTempPath()) ("nyra-soak-" + [guid]::NewGuid().ToString("N"))
  New-Item -ItemType Directory -Path $tmpDir | Out-Null
  $Out = $tmpDir
} else {
  New-Item -ItemType Directory -Force -Path $Out | Out-Null
}

$spawned = $null
try {
  if ($AppPid -eq 0) {
    if ($Command.Count -lt 1) { throw "Provide -AppPid or -- <nyra.exe> [args...]" }
    $exe = (Resolve-Path $Command[0]).Path
    $args = if ($Command.Count -gt 1) { $Command[1..($Command.Count - 1)] } else { @() }
    $spawned = Start-Process -FilePath $exe -ArgumentList $args -PassThru
    $AppPid = $spawned.Id
    Start-Sleep -Seconds 1
  }

  $csv = Join-Path $Out "samples.csv"
  "time,elapsed_s,private_mb,ws_mb,cpu_pct,handles,gdi,user,threads,note" | Out-File $csv -Encoding utf8

  $p = Get-Process -Id $AppPid -EA SilentlyContinue
  if (-not $p) { throw "Process $AppPid not found" }
  $t0 = Get-Date
  $prevTime = $t0
  $prevCpu = $p.TotalProcessorTime.TotalSeconds

  function Sample-Once([string]$note) {
    $proc = Get-Process -Id $AppPid -EA SilentlyContinue
    if (-not $proc) {
      "$(Get-Date -Format s),,,,,,,,,GONE" | Out-File $csv -Append -Encoding utf8
      return $false
    }
    $proc.Refresh()
    $now = Get-Date
    $dt = [math]::Max(($now - $prevTime).TotalSeconds, 0.001)
    $curCpu = $proc.TotalProcessorTime.TotalSeconds
    $cpuPct = (($curCpu - $prevCpu) / $dt) * 100.0
    $script:prevTime = $now
    $script:prevCpu = $curCpu
    $el = ($now - $t0).TotalSeconds
    $row = [string]::Format(
      [Globalization.CultureInfo]::InvariantCulture,
      "{0},{1:F1},{2:F1},{3:F1},{4:F2},{5},{6},{7},{8},{9}",
      (Get-Date -Format s), $el, ($proc.PrivateMemorySize64 / 1MB), ($proc.WorkingSet64 / 1MB),
      $cpuPct, $proc.HandleCount,
      [NyraGdi]::GetGuiResources($proc.Handle, 0),
      [NyraGdi]::GetGuiResources($proc.Handle, 1),
      $proc.Threads.Count, $note
    )
    $row | Out-File $csv -Append -Encoding utf8
    return $true
  }

  $deadline = (Get-Date).AddSeconds($Seconds)
  while ((Get-Date) -lt $deadline) {
    Start-Sleep -Seconds $Every
    if (-not (Sample-Once "")) { break }
  }
  Start-Sleep -Seconds 2
  [void](Sample-Once "rest")

  $slope = Join-Path $PSScriptRoot "soak_slope.py"
  if ((Get-Command python3 -EA SilentlyContinue) -and (Test-Path $slope)) {
    python3 $slope $csv --warmup $Warmup --max-rss-mb $MaxPrivateMb --max-idle-cpu $MaxIdleCpuPct
    exit $LASTEXITCODE
  } else {
    Get-Content $csv
  }
} finally {
  if ($spawned -and -not $spawned.HasExited) { $spawned.Kill(); $spawned.WaitForExit() }
  if ($tmpDir -and (Test-Path $tmpDir)) { Remove-Item -Recurse -Force $tmpDir }
}
