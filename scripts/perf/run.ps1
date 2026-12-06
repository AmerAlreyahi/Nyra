<#
.SYNOPSIS
  Lucidra perf harness for Windows (PLAN.md §2, §8 Phase 0 task 7). Same output as run.sh.

.DESCRIPTION
  Runs a binary N times and prints min / median / p95 / max of:
    wall_ms   process start -> exit
    rss_mb    peak working set (sampled every ~5 ms, plus the OS peak counter before exit)
    <key>     every "PERF <key>=<number>" line the binary prints on stdout
  Idle mode (-IdleSeconds S): let the process run S seconds, read its working set, then stop it.

.EXAMPLE
  scripts\perf\run.ps1 -N 10 -- target\release\tiles.exe img.jpg --exit-after 1
.EXAMPLE
  scripts\perf\run.ps1 -N 10 -Json perf.json -Label "owner laptop, release" -- target\release\imgbench.exe one preview-turbo-dct photo-24mp.jpg --iters 1
.EXAMPLE
  scripts\perf\run.ps1 -N 5 -IdleSeconds 5 -- target\release\lucidra.exe photo.jpg
#>
param(
  [int]$N = 20,
  [int]$Warmup = 2,
  [double]$IdleSeconds = 0,
  [string]$Json = "",
  [string]$Label = "",
  [Parameter(ValueFromRemainingArguments = $true)][string[]]$Command
)
$ErrorActionPreference = "Stop"
if ($Command.Count -gt 0 -and $Command[0] -eq "--") { $Command = $Command[1..($Command.Count - 1)] }
if ($Command.Count -lt 1) { Write-Error "usage: run.ps1 [-N 20] [-Warmup 2] [-IdleSeconds S] [-Json out] [-Label text] -- <binary> [args...]"; exit 2 }
$exe = (Resolve-Path $Command[0]).Path
$exeArgs = if ($Command.Count -gt 1) { $Command[1..($Command.Count - 1)] } else { @() }

$series = @{}
function Add-Sample($k, $v) { if (-not $series.ContainsKey($k)) { $series[$k] = New-Object System.Collections.Generic.List[double] }; $series[$k].Add([double]$v) }

function Quote-Arg([string]$a) { if ($a -match '[\s"]') { '"' + ($a -replace '"', '\"') + '"' } else { $a } }

function Run-Once([bool]$record) {
  $psi = New-Object System.Diagnostics.ProcessStartInfo
  $psi.FileName = $exe
  $psi.Arguments = ($exeArgs | ForEach-Object { Quote-Arg $_ }) -join " "
  $psi.UseShellExecute = $false
  $psi.RedirectStandardOutput = $true
  $psi.RedirectStandardError = $true
  $sw = [System.Diagnostics.Stopwatch]::StartNew()
  $p = [System.Diagnostics.Process]::Start($psi)
  $outTask = $p.StandardOutput.ReadToEndAsync()
  $errTask = $p.StandardError.ReadToEndAsync()
  $peak = 0
  if ($IdleSeconds -gt 0) {
    Start-Sleep -Milliseconds ([int]($IdleSeconds * 1000))
    $p.Refresh(); $ws = $p.WorkingSet64
    $p.Kill(); $p.WaitForExit()
    if ($record) { Add-Sample "idle_rss_mb" ([math]::Round($ws / 1MB, 1)) }
  } else {
    while (-not $p.HasExited) {
      try { $p.Refresh(); if ($p.PeakWorkingSet64 -gt $peak) { $peak = $p.PeakWorkingSet64 } } catch {}
      Start-Sleep -Milliseconds 5
    }
    $p.WaitForExit()
    $sw.Stop()
    if ($record) {
      Add-Sample "wall_ms" $sw.Elapsed.TotalMilliseconds
      if ($peak -gt 0) { Add-Sample "rss_mb" ([math]::Round($peak / 1MB, 1)) }
    }
  }
  $out = $outTask.Result
  [void]$errTask.Result
  if ($record) {
    foreach ($line in ($out -split "`r?`n")) {
      if ($line -match '^PERF ([A-Za-z0-9_]+)=([0-9.]+)') { Add-Sample $Matches[1] $Matches[2] }
    }
  }
}

for ($i = 0; $i -lt $Warmup; $i++) { Run-Once $false }
for ($i = 1; $i -le $N; $i++) { Run-Once $true; Write-Host -NoNewline "`rrun $i/$N" }
Write-Host ""

function Stats($vals) {
  $s = $vals | Sort-Object
  $n = $s.Count
  $med = if ($n % 2) { $s[[int](($n - 1) / 2)] } else { ($s[$n / 2 - 1] + $s[$n / 2]) / 2 }
  $p95 = $s[[math]::Min($n - 1, [int][math]::Round(0.95 * ($n - 1)))]
  [ordered]@{ min = [math]::Round($s[0], 2); median = [math]::Round($med, 2); p95 = [math]::Round($p95, 2); max = [math]::Round($s[$n - 1], 2); n = $n }
}

"{0,-18} {1,10} {2,10} {3,10} {4,10} {5,5}" -f "metric", "min", "median", "p95", "max", "n"
$metrics = [ordered]@{}
foreach ($k in ($series.Keys | Sort-Object)) {
  $st = Stats $series[$k]
  $metrics[$k] = $st
  "{0,-18} {1,10} {2,10} {3,10} {4,10} {5,5}" -f $k, $st.min, $st.median, $st.p95, $st.max, $st.n
}
if ($Json) {
  [ordered]@{
    tool = "scripts/perf/run.ps1"; date = (Get-Date).ToUniversalTime().ToString("yyyy-MM-ddTHH:mm:ssZ")
    os = "Windows"; arch = $env:PROCESSOR_ARCHITECTURE; label = $Label
    cmd = ($Command -join " "); runs = $N; metrics = $metrics
  } | ConvertTo-Json -Depth 5 | Set-Content -Encoding UTF8 $Json
  Write-Host "wrote $Json"
}
