# SPDX-License-Identifier: GPL-3.0-or-later
# Measures the Tauri spike: frame pacing from the webview, memory and idle CPU
# from the process tree. Writes numbers to $env:TEMP\tauri-spike-report.txt.

$ErrorActionPreference = "Stop"
$exe = Join-Path $PSScriptRoot "..\tauri-spike\src-tauri\target\debug\tauri-spike.exe"
if (-not (Test-Path $exe)) { throw "build the spike first: npx tauri build --debug --no-bundle" }

$cores = [Environment]::ProcessorCount
$report = Join-Path $env:TEMP "tauri-spike-report.txt"
Set-Content $report "Nari Tauri spike, $((Get-Date).ToString('u')), $cores logical cores"

function Get-Tree([int]$root) {
    $all = Get-CimInstance Win32_Process | Select-Object ProcessId, ParentProcessId, Name
    $ids = New-Object System.Collections.Generic.HashSet[int]
    [void]$ids.Add($root)
    $grown = $true
    while ($grown) {
        $grown = $false
        foreach ($process in $all) {
            if ($ids.Contains([int]$process.ParentProcessId) -and -not $ids.Contains([int]$process.ProcessId)) {
                [void]$ids.Add([int]$process.ProcessId)
                $grown = $true
            }
        }
    }
    $ids
}

function Sample([int]$root) {
    $ids = Get-Tree $root
    $processes = Get-Process -Id @($ids) -ErrorAction SilentlyContinue
    $memory = ($processes | Measure-Object WorkingSet64 -Sum).Sum
    $cpu = ($processes | Measure-Object -Property CPU -Sum).Sum
    [pscustomobject]@{ MemoryMB = [math]::Round($memory / 1MB, 1); CpuSeconds = $cpu; Count = $processes.Count }
}

# 1. Idle: 10 s with no work queued, no animation.
$env:SPIKE_IDLE_MS = "10000"
Remove-Item Env:SPIKE_MODE -ErrorAction SilentlyContinue
$idle = Start-Process -FilePath $exe -PassThru
Start-Sleep -Seconds 4
$before = Sample $idle.Id
Start-Sleep -Seconds 6
$after = Sample $idle.Id
$idle.WaitForExit(20000) | Out-Null
$idleCpu = [math]::Round((($after.CpuSeconds - $before.CpuSeconds) / (6 * $cores)) * 100, 2)
Add-Content $report "idle: $($after.MemoryMB) MB total, $($after.Count) processes, $idleCpu percent of $cores cores"

# 2. Scroll: the page drives itself, reports frame times, then exits.
$env:SPIKE_MODE = "scroll"
Remove-Item "$env:TEMP\tauri-spike.json" -ErrorAction SilentlyContinue
$scroll = Start-Process -FilePath $exe -PassThru
$peak = 0
for ($i = 0; $i -lt 60; $i++) {
    Start-Sleep -Milliseconds 500
    if ($scroll.HasExited) { break }
    $now = Sample $scroll.Id
    if ($now.MemoryMB -gt $peak) { $peak = $now.MemoryMB }
}
$scroll.WaitForExit(20000) | Out-Null
$frameFile = Join-Path $env:TEMP "tauri-spike.json"
if (Test-Path $frameFile) {
    $data = Get-Content $frameFile -Raw | ConvertFrom-Json
    Add-Content $report "scroll: peak $peak MB, viewport $($data.size[0])x$($data.size[1]) at dpr $($data.dpr)"
    foreach ($run in $data.runs) {
        Add-Content $report ("  {0} px/frame: {1} fps, p95 {2} ms, worst {3} ms, {4} frames over 33 ms of {5}" -f $run.pxPerFrame, $run.fps, $run.p95FrameMs, $run.worstFrameMs, $run.over33ms, $run.frames)
    }
} else {
    Add-Content $report "scroll: no frame report (window closed early?)"
}

Get-Content $report
