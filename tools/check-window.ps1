# SPDX-License-Identifier: GPL-3.0-or-later
# Checks the batch 2 window work against a real process: one instance only,
# the first window raised, and the rectangle remembered across launches.
$ErrorActionPreference = "Stop"
$repo = Split-Path -Parent $PSScriptRoot
$exe = Join-Path $repo "target\\debug\\nari.exe"

Add-Type @'
using System;
using System.Runtime.InteropServices;
public static class NariWin {
  [DllImport("user32.dll", CharSet = CharSet.Unicode, EntryPoint = "FindWindowW")]
  public static extern IntPtr FindWindow(IntPtr cls, string title);
  [StructLayout(LayoutKind.Sequential)]
  public struct RECT { public int Left, Top, Right, Bottom; }
  [DllImport("user32.dll")]
  public static extern bool GetWindowRect(IntPtr hwnd, out RECT rect);
}
'@

function Get-Rect {
    $hwnd = [NariWin]::FindWindow([IntPtr]::Zero, "Nari")
    if ($hwnd -eq [IntPtr]::Zero) { return "no window" }
    $rect = New-Object NariWin+RECT
    [void][NariWin]::GetWindowRect($hwnd, [ref]$rect)
    return "$($rect.Left),$($rect.Top),$($rect.Right - $rect.Left),$($rect.Bottom - $rect.Top)"
}

Get-Process nari -ErrorAction SilentlyContinue | Stop-Process -Force
Start-Sleep -Seconds 1

$first = Start-Process $exe -PassThru
Start-Sleep -Seconds 4
"first rect: $(Get-Rect)"

$second = Start-Process $exe -PassThru
if ($second.WaitForExit(10000)) {
    "second instance exit code: $($second.ExitCode)"
} else {
    "FAIL second instance is still running"
    $second.Kill()
}
"nari processes: $((Get-Process nari -ErrorAction SilentlyContinue | Measure-Object).Count)"

$db = Join-Path $env:APPDATA "Nari\\nari.db"
$sqlite = (Get-Command sqlite3 -ErrorAction SilentlyContinue).Source
if ($sqlite -and (Test-Path $sqlite) -and (Test-Path $db)) {
    $data = (& $sqlite $db "SELECT data FROM user_settings WHERE id = 1;" | ConvertFrom-Json)
    "saved bounds: $($data.window_bounds.main)"
}

Stop-Process -Id $first.Id -Force
Start-Sleep -Seconds 1

$third = Start-Process $exe -PassThru
Start-Sleep -Seconds 4
"rect after relaunch: $(Get-Rect)"
Stop-Process -Id $third.Id -Force
