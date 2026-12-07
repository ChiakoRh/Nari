# SPDX-License-Identifier: GPL-3.0-or-later

param(
    [string]$Directory = "C:\Users\CHR\Desktop\CHR Miozici\jpop"
)

$ErrorActionPreference = "Stop"
$Repo = Split-Path -Parent $PSScriptRoot
$Extensions = @("flac", "m4a", "mp3", "ogg", "opus", "wav")

foreach ($extension in $Extensions) {
    $file = Get-ChildItem $Directory -Recurse -File -Filter "*.$extension" |
        Sort-Object Length -Descending | Select-Object -First 1

    if (-not $file) {
        Write-Host "SKIP  $extension (no sample)"
        continue
    }

    Write-Host "TEST  $extension  $($file.FullName)"
    Push-Location $Repo
    try {
        $output = cargo run -q -p spikes --bin spike_mpv -- $file.FullName 2>&1 | Out-String
    }
    finally {
        Pop-Location
    }

    $verdict = ([regex]::Match($output, "VERDICT\s+(\w+)")).Groups[1].Value
    $position = ([regex]::Match($output, "max time-pos\s+([\d.]+)")).Groups[1].Value
    Write-Host "  $verdict  position=$position s"
}
