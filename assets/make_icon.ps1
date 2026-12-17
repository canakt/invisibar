# Renders assets/logo.svg's two shapes to logo.png and invisibar.ico (no external tools needed).
$ErrorActionPreference = 'Stop'
Add-Type -AssemblyName System.Drawing

function New-Logo([int]$size) {
    $k = $size / 256.0
    # Small sizes are snapped to whole pixels so the gap stays crisp.
    $snap = { param($v) if ($size -le 48) { [math]::Round($v * $k) } else { $v * $k } }
    $x = & $snap 20; $w = $size - 2 * $x
    $top = & $snap 24; $barBottom = $size - $top
    $barHeight = [math]::Max(3, (& $snap 48)); $gap = [math]::Max(1, (& $snap 18))
    $barTop = $barBottom - $barHeight; $h = $barTop - $gap - $top

    $bmp = New-Object System.Drawing.Bitmap -ArgumentList $size, $size, ([System.Drawing.Imaging.PixelFormat]::Format32bppArgb)
    $g = [System.Drawing.Graphics]::FromImage($bmp)
    $g.SmoothingMode = 'AntiAlias'; $g.PixelOffsetMode = 'HighQuality'
    $p1 = New-Object System.Drawing.PointF -ArgumentList 0, 0; $p2 = New-Object System.Drawing.PointF -ArgumentList $size, $size
    $solid = New-Object System.Drawing.Drawing2D.LinearGradientBrush -ArgumentList $p1, $p2, ([System.Drawing.Color]::FromArgb(255, 0x4F, 0x8D, 0xFF)), ([System.Drawing.Color]::FromArgb(255, 0x7B, 0x5C, 0xFF))
    $ghost = New-Object System.Drawing.Drawing2D.LinearGradientBrush -ArgumentList $p1, $p2, ([System.Drawing.Color]::FromArgb(97, 0x4F, 0x8D, 0xFF)), ([System.Drawing.Color]::FromArgb(97, 0x7B, 0x5C, 0xFF))

    $r1 = 88 * $k; $r2 = [math]::Max(2, 40 * $k)
    $path = New-Object System.Drawing.Drawing2D.GraphicsPath
    $path.AddArc($x, $top, $r1, $r1, 180, 90); $path.AddArc($x + $w - $r1, $top, $r1, $r1, 270, 90)
    $path.AddArc($x + $w - $r2, $top + $h - $r2, $r2, $r2, 0, 90); $path.AddArc($x, $top + $h - $r2, $r2, $r2, 90, 90)
    $path.CloseFigure(); $g.FillPath($solid, $path)

    $bar = New-Object System.Drawing.Drawing2D.GraphicsPath
    $bar.AddArc($x, $barTop, $barHeight, $barHeight, 90, 180); $bar.AddArc($x + $w - $barHeight, $barTop, $barHeight, $barHeight, 270, 180)
    $bar.CloseFigure(); $g.FillPath($ghost, $bar)
    $g.Dispose(); $bmp
}

function ConvertTo-Png($bmp) {
    $s = New-Object System.IO.MemoryStream; $bmp.Save($s, [System.Drawing.Imaging.ImageFormat]::Png); , $s.ToArray()
}

# Classic 32-bit bitmap frame: header, bottom-up BGRA pixels, empty mask.
function ConvertTo-Dib($bmp) {
    $n = $bmp.Width; $s = New-Object System.IO.MemoryStream; $w = New-Object System.IO.BinaryWriter -ArgumentList $s
    $w.Write([int]40); $w.Write([int]$n); $w.Write([int](2 * $n)); $w.Write([int16]1); $w.Write([int16]32)
    1..6 | ForEach-Object { $w.Write([int]0) }
    for ($y = $n - 1; $y -ge 0; $y--) { for ($x = 0; $x -lt $n; $x++) { $w.Write([int]$bmp.GetPixel($x, $y).ToArgb()) } }
    $w.Write((New-Object byte[] ([int]([math]::Ceiling($n / 32.0) * 4) * $n))); , $s.ToArray()
}

$frames = foreach ($size in 16, 20, 24, 32, 40, 48, 64, 256) {
    $bmp = New-Logo $size
    [pscustomobject]@{ Size = $size; Data = $(if ($size -eq 256) { ConvertTo-Png $bmp } else { ConvertTo-Dib $bmp }) }
}
$s = New-Object System.IO.MemoryStream; $w = New-Object System.IO.BinaryWriter -ArgumentList $s
$w.Write([int16]0); $w.Write([int16]1); $w.Write([int16]$frames.Count)
$offset = 6 + 16 * $frames.Count
foreach ($f in $frames) {
    $w.Write([byte]($f.Size % 256)); $w.Write([byte]($f.Size % 256)); $w.Write([int16]0); $w.Write([int16]1); $w.Write([int16]32)
    $w.Write([int]$f.Data.Length); $w.Write([int]$offset); $offset += $f.Data.Length
}
foreach ($f in $frames) { $w.Write([byte[]]$f.Data) }
[System.IO.File]::WriteAllBytes((Join-Path $PSScriptRoot 'invisibar.ico'), $s.ToArray())
(New-Logo 256).Save((Join-Path $PSScriptRoot 'logo.png'))
"invisibar.ico: $($s.Length) bytes, $($frames.Count) sizes"
