# SPDX-License-Identifier: GPL-3.0-or-later
# Starts the Tauri shell with the WebView's DevTools port open, so
# tools/cdp.mjs can read the renderer console. Run from the repo root.

$ErrorActionPreference = "Stop"
$root = Split-Path $PSScriptRoot -Parent
$exe = Join-Path $root "tauri-app\src-tauri\target\debug\nari-tauri.exe"
if (-not (Test-Path $exe)) { throw "build first: cargo build --manifest-path tauri-app\src-tauri\Cargo.toml" }

$env:WEBVIEW2_ADDITIONAL_BROWSER_ARGUMENTS = "--remote-debugging-port=9222"
Push-Location $root
try {
    & $exe @args
} finally {
    Pop-Location
}
