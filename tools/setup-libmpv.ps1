# SPDX-License-Identifier: GPL-3.0-or-later

param(
    [string]$ZipPath = "$env:USERPROFILE\Downloads\Compressed\libmpv-v0.42.0-x86_64-w64-mingw32-lgpl.zip"
)

$ErrorActionPreference = "Stop"

$Url = "https://github.com/mpv-player/mpv/releases/download/v0.42.0/libmpv-v0.42.0-x86_64-w64-mingw32-lgpl.zip"
$Expected = "8e5f77430efc53ef175804ba6618527e3af0448a0dcabf04d3cc72659d1a6fce"
$Repo = Split-Path -Parent $PSScriptRoot
$Staging = Join-Path $env:TEMP "nari-libmpv"

if (-not (Test-Path $ZipPath)) {
    Write-Host "Downloading from the official mpv-player/mpv release..."
    Invoke-WebRequest -Uri $Url -OutFile $ZipPath -UseBasicParsing
}

$Actual = (Get-FileHash $ZipPath -Algorithm SHA256).Hash.ToLower()
if ($Actual -ne $Expected) {
    throw "SHA-256 mismatch. Got $Actual, expected $Expected. Refusing to use the file."
}
Write-Host "SHA-256 verified against the digest published by GitHub."

if (Test-Path $Staging) {
    Remove-Item $Staging -Recurse -Force
}
Add-Type -AssemblyName System.IO.Compression.FileSystem
[System.IO.Compression.ZipFile]::ExtractToDirectory($ZipPath, $Staging)

$LibDir = Join-Path $Repo "resources\libmpv"
New-Item -ItemType Directory -Force -Path $LibDir | Out-Null

Copy-Item (Join-Path $Staging "libmpv-2.dll") (Join-Path $Repo "libmpv-2.dll") -Force
Copy-Item (Join-Path $Staging "libmpv.dll.a") (Join-Path $LibDir "mpv.lib") -Force

foreach ($profile in @("debug", "release")) {
    $Target = Join-Path $Repo "target\$profile"
    if (Test-Path $Target) {
        Copy-Item (Join-Path $Staging "libmpv-2.dll") (Join-Path $Target "libmpv-2.dll") -Force
    }
}

Write-Host "libmpv-2.dll and mpv.lib are in place."
Write-Host "Build with: cargo build --workspace"
