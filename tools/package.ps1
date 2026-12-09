# SPDX-License-Identifier: GPL-3.0-or-later
#
# Stages a release build into `dist/` and, when NSIS is installed, builds the
# Windows installer. Everything the runtime looks for beside the executable
# (the mpv library, the fonts, the tray icon) has to be listed here or a
# shipped build silently falls back to system defaults.

param(
    [switch]$SkipBuild,
    [switch]$PortableOnly
)

$ErrorActionPreference = 'Stop'
$root = Split-Path -Parent $PSScriptRoot
Set-Location $root

$version = (Select-String -Path 'Cargo.toml' -Pattern '^version = "(.+)"' |
        Select-Object -First 1).Matches[0].Groups[1].Value
if (-not $version) { throw 'version not found in Cargo.toml' }

$name = "Nari-$version-win64"
$stage = Join-Path $root "dist\$name"
$exe = Join-Path $root 'target\release\nari.exe'

if (-not $SkipBuild) {
    Write-Host "building nari $version (release)"
    $env:CARGO_BUILD_JOBS = '1'
    cargo build --release -p nari-app
    if ($LASTEXITCODE -ne 0) { throw 'cargo build failed' }
}
if (-not (Test-Path $exe)) { throw "$exe is missing; run without -SkipBuild" }

if (Test-Path $stage) { Remove-Item $stage -Recurse -Force }
New-Item -ItemType Directory -Force -Path $stage | Out-Null

Copy-Item $exe $stage
# 125 MB of ffmpeg; the app reports a clear error when it is absent, so a
# missing DLL must not abort packaging, only warn.
if (Test-Path (Join-Path $root 'libmpv-2.dll')) {
    Copy-Item 'libmpv-2.dll' $stage
} else {
    Write-Warning 'libmpv-2.dll missing: run tools/setup-libmpv.ps1 before shipping'
}

New-Item -ItemType Directory -Force -Path (Join-Path $stage 'resources') | Out-Null
Copy-Item 'resources\nari.ico', 'resources\nari.svg' (Join-Path $stage 'resources')
Copy-Item 'resources\fonts' (Join-Path $stage 'resources') -Recurse
# The bundled libmpv is LGPL and the notice has to travel with the DLL.
Copy-Item 'resources\libmpv\LICENSE.txt' (Join-Path $stage 'resources')
Copy-Item 'LICENSE', 'README.md' $stage

$zip = Join-Path $root "dist\$name.zip"
if (Test-Path $zip) { Remove-Item $zip -Force }
Compress-Archive -Path "$stage\*" -DestinationPath $zip -CompressionLevel Optimal
Write-Host ("portable: dist\{0}.zip ({1:N1} MB)" -f $name, ((Get-Item $zip).Length / 1MB))

if ($PortableOnly) { return }

$makensis = Get-Command makensis -ErrorAction SilentlyContinue
if (-not $makensis) {
    $fallback = @("${env:ProgramFiles(x86)}\NSIS\makensis.exe", "$env:ProgramFiles\NSIS\makensis.exe") |
        Where-Object { Test-Path $_ } | Select-Object -First 1
    if ($fallback) { $makensis = @{ Source = $fallback } }
}
if (-not $makensis) {
    Write-Warning 'makensis not found: portable zip only. Install NSIS (winget install NSIS.NSIS).'
    return
}

$setup = Join-Path $root "dist\Nari-$version-setup.exe"
if (Test-Path $setup) { Remove-Item $setup -Force }
& $makensis.Source `
    "/DVERSION=$version" `
    "/DSOURCE=$stage" `
    "/DOUTFILE=$setup" `
    (Join-Path $root 'tools\nari.nsi')
if ($LASTEXITCODE -ne 0) { throw 'makensis failed' }
Write-Host ("installer: dist\Nari-{0}-setup.exe ({1:N1} MB)" -f $version, ((Get-Item $setup).Length / 1MB))
