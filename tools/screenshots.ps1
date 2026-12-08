# Renders one screenshot per page so a layout change can be reviewed quickly.
$pages = @("Home", "Songs", "Albums", "Artists", "Genres", "Playlists", "Folders", "Search", "Settings", "Queue", "Lyrics", "Fullscreen")
$out = Join-Path $env:TEMP "nari-shots"
New-Item -ItemType Directory -Force -Path $out | Out-Null
$env:CUI_SCREENSHOT_FRAMES = "60"
$env:CUI_RENDERER = "software"
foreach ($page in $pages) {
    $env:NARI_PAGE = $page
    $env:CUI_SCREENSHOT = Join-Path $out "$($page.ToLower()).png"
    & .\target\debug\nari.exe 2>&1 | Select-Object -Last 1
}
Remove-Item Env:NARI_PAGE -ErrorAction SilentlyContinue
Write-Output $out
