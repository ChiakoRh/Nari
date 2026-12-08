Add-Type -AssemblyName System.Drawing

function New-NariIcon([string]$Directory) {
    New-Item -ItemType Directory -Force -Path $Directory | Out-Null
    $size = 256
    $bitmap = New-Object System.Drawing.Bitmap($size, $size)
    $graphics = [System.Drawing.Graphics]::FromImage($bitmap)
    $graphics.SmoothingMode = 'AntiAlias'
    $graphics.TextRenderingHint = 'AntiAliasGridFit'

    $background = New-Object System.Drawing.SolidBrush([System.Drawing.Color]::FromArgb(255, 22, 22, 24))
    $graphics.FillRectangle($background, 0, 0, $size, $size)

    $accent = New-Object System.Drawing.SolidBrush([System.Drawing.Color]::FromArgb(255, 236, 96, 118))
    $font = New-Object System.Drawing.Font('Yu Gothic UI', 110, [System.Drawing.FontStyle]::Bold, [System.Drawing.GraphicsUnit]::Pixel)
    $format = New-Object System.Drawing.StringFormat
    $format.Alignment = 'Center'
    $format.LineAlignment = 'Center'
    $graphics.DrawString('ナリ', $font, $accent, (New-Object System.Drawing.RectangleF(0, 8, $size, $size)), $format)

    $pngPath = Join-Path $Directory 'icon.png'
    $icoPath = Join-Path $Directory 'icon.ico'
    $bitmap.Save($pngPath, [System.Drawing.Imaging.ImageFormat]::Png)

    $handle = $bitmap.GetHicon()
    $icon = [System.Drawing.Icon]::FromHandle($handle)
    $stream = [System.IO.File]::Create($icoPath)
    $icon.Save($stream)
    $stream.Close()

    # Tauri's bundle step also looks for the standard size set.
    foreach ($dimension in 32, 128, 256) {
        $scaled = New-Object System.Drawing.Bitmap($dimension, $dimension)
        $scaledGraphics = [System.Drawing.Graphics]::FromImage($scaled)
        $scaledGraphics.InterpolationMode = 'HighQualityBicubic'
        $scaledGraphics.DrawImage($bitmap, 0, 0, $dimension, $dimension)
        $name = if ($dimension -eq 256) { '128x128@2x.png' } else { "${dimension}x${dimension}.png" }
        $scaled.Save((Join-Path $Directory $name), [System.Drawing.Imaging.ImageFormat]::Png)
        $scaledGraphics.Dispose()
        $scaled.Dispose()
    }

    $graphics.Dispose()
    $bitmap.Dispose()
    Write-Output "icons written to $Directory"
}

New-NariIcon 'C:\Users\CHR\Desktop\Git\Nari\tauri-app\src-tauri\icons'
New-NariIcon 'C:\Users\CHR\Desktop\Git\Nari\tauri-spike\src-tauri\icons'
