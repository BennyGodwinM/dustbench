# Draws the Dustbench logo (an airfoil shedding vortex particles) from one set of
# coordinates and writes it as SVG, PNG and a Windows .ico, plus the pictures of
# the setup wizard (installer\wizard-*.png).
#
#   powershell -NoProfile -ExecutionPolicy Bypass -File tools\make-logo.ps1

$ErrorActionPreference = 'Stop'
Add-Type -AssemblyName System.Drawing

# ---------------------------------------------------------------- design
# 256 x 256 unit square, y down.
$Tile = @{ Size = 256; Radius = 56; Top = '#0d1524'; Bottom = '#000000'
           Stroke = '#1f2a3a'; StrokeWidth = 2; Inset = 1 }

$Foil = @{
    Start    = @(24, 160)
    # each row: control 1, control 2, end point
    Curves   = @(
        @(24, 138,   68,  128,  104, 136),
        @(134, 143,  158, 153,  172, 162),
        @(148, 165,  116, 171,  86,  173),
        @(54, 175,   24,  176,  24,  160))
    Angle    = 12          # degrees, clockwise on screen
    Pivot    = @(98, 160)
    From     = @(24, 128)  # gradient, in the unrotated frame
    To       = @(172, 176)
    Color1   = '#8cc2ff'
    Color2   = '#2f7ef0'
}

$DotColor = '#4c9aff'
# x, y, radius, opacity: spiralling from the trailing edge back over the airfoil
$Dots = @(
    @(193, 169,  9,   1.0),
    @(217, 151,  7.6, 0.9),
    @(226, 122,  6.3, 0.8),
    @(214, 96,   5.1, 0.68),
    @(190, 82.5, 4,   0.56),
    @(166, 85,   3,   0.45))

# Small variant (16 and 24 px): no inner stroke, larger airfoil, two bigger dots.
$SmallMax = 24
$SmallScale = 1.1
$SmallDots = @(
    @($Dots[0][0], $Dots[0][1], 11, 1.0),
    @($Dots[1][0], $Dots[1][1], 9,  0.9))

$IcoSizes = 16, 24, 32, 48, 64, 128, 256

# Setup wizard pictures: the image areas Inno Setup uses from 100% to 250% scaling.
$WizardLarge = @(@(202, 386), @(269, 515), @(336, 643), @(403, 772), @(430, 824), @(498, 953), @(534, 1022))
$WizardSmall = 58, 77, 97, 116, 124, 143, 159
$PageColor = '#000000'   # WizardBackColor in installer\dustbench.iss

# ---------------------------------------------------------------- SVG
function ConvertTo-LogoSvg {
    $n = $Tile.Size
    $i = $Tile.Inset
    $d = "M $($Foil.Start -join ' ')"
    foreach ($c in $Foil.Curves) {
        $d += "  C $($c[0]) $($c[1]), $($c[2]) $($c[3]), $($c[4]) $($c[5])"
    }
    $d += '  Z'

    $lines = @(
        "<svg xmlns=`"http://www.w3.org/2000/svg`" width=`"$n`" height=`"$n`" viewBox=`"0 0 $n $n`">"
        '  <title>Dustbench</title>'
        '  <defs>'
        "    <linearGradient id=`"tile`" gradientUnits=`"userSpaceOnUse`" x1=`"0`" y1=`"0`" x2=`"0`" y2=`"$n`">"
        "      <stop offset=`"0`" stop-color=`"$($Tile.Top)`"/>"
        "      <stop offset=`"1`" stop-color=`"$($Tile.Bottom)`"/>"
        '    </linearGradient>'
        "    <linearGradient id=`"foil`" gradientUnits=`"userSpaceOnUse`" x1=`"$($Foil.From[0])`" y1=`"$($Foil.From[1])`" x2=`"$($Foil.To[0])`" y2=`"$($Foil.To[1])`">"
        "      <stop offset=`"0`" stop-color=`"$($Foil.Color1)`"/>"
        "      <stop offset=`"1`" stop-color=`"$($Foil.Color2)`"/>"
        '    </linearGradient>'
        '  </defs>'
        "  <rect x=`"0`" y=`"0`" width=`"$n`" height=`"$n`" rx=`"$($Tile.Radius)`" fill=`"url(#tile)`"/>"
        "  <rect x=`"$i`" y=`"$i`" width=`"$($n - 2 * $i)`" height=`"$($n - 2 * $i)`" rx=`"$($Tile.Radius - $i)`" fill=`"none`" stroke=`"$($Tile.Stroke)`" stroke-width=`"$($Tile.StrokeWidth)`"/>"
        "  <path d=`"$d`" transform=`"rotate($($Foil.Angle) $($Foil.Pivot -join ' '))`" fill=`"url(#foil)`"/>"
    )
    foreach ($p in $Dots) {
        $lines += "  <circle cx=`"$($p[0])`" cy=`"$($p[1])`" r=`"$($p[2])`" fill=`"$DotColor`" fill-opacity=`"$($p[3])`"/>"
    }
    $lines += '</svg>'
    ($lines -join "`n") + "`n"
}

# ---------------------------------------------------------------- raster
function Get-Color([string]$Hex, [double]$Opacity = 1.0) {
    $c = [System.Drawing.ColorTranslator]::FromHtml($Hex)
    [System.Drawing.Color]::FromArgb([int][math]::Round(255 * $Opacity), $c)
}

function New-RoundedRect([single]$X, [single]$Y, [single]$W, [single]$H, [single]$R) {
    $path = New-Object System.Drawing.Drawing2D.GraphicsPath
    $d = 2 * $R
    $path.AddArc($X, $Y, $d, $d, 180, 90)
    $path.AddArc($X + $W - $d, $Y, $d, $d, 270, 90)
    $path.AddArc($X + $W - $d, $Y + $H - $d, $d, $d, 0, 90)
    $path.AddArc($X, $Y + $H - $d, $d, $d, 90, 90)
    $path.CloseFigure()
    , $path
}

function New-Gradient($From, $To, [string]$Color1, [string]$Color2) {
    $a = New-Object System.Drawing.PointF($From[0], $From[1])
    $b = New-Object System.Drawing.PointF($To[0], $To[1])
    $brush = New-Object System.Drawing.Drawing2D.LinearGradientBrush($a, $b, (Get-Color $Color1), (Get-Color $Color2))
    # GDI+ repeats a gradient past its ends; mirroring avoids a hard seam there.
    $brush.WrapMode = [System.Drawing.Drawing2D.WrapMode]::TileFlipXY
    $brush
}

function New-FoilPath {
    $path = New-Object System.Drawing.Drawing2D.GraphicsPath
    $x = $Foil.Start[0]; $y = $Foil.Start[1]
    foreach ($c in $Foil.Curves) {
        $path.AddBezier([single]$x, [single]$y, [single]$c[0], [single]$c[1],
                        [single]$c[2], [single]$c[3], [single]$c[4], [single]$c[5])
        $x = $c[4]; $y = $c[5]
    }
    $path.CloseFigure()
    , $path
}

# Airfoil and particles, in design units.
function Add-Mark($g, [bool]$small) {
    # airfoil (the transform also carries the gradient with the shape)
    $path = New-FoilPath
    $px = $Foil.Pivot[0]; $py = $Foil.Pivot[1]
    $m = New-Object System.Drawing.Drawing2D.Matrix
    $m.RotateAt($Foil.Angle, (New-Object System.Drawing.PointF($px, $py)))
    if ($small) {
        $m.Translate($px, $py)
        $m.Scale($SmallScale, $SmallScale)
        $m.Translate(-$px, -$py)
    }
    $state = $g.Save()
    $g.MultiplyTransform($m)
    $brush = New-Gradient $Foil.From $Foil.To $Foil.Color1 $Foil.Color2
    $g.FillPath($brush, $path)
    $g.Restore($state)
    $brush.Dispose(); $m.Dispose(); $path.Dispose()

    # particles (not rotated)
    if ($small) { $set = $SmallDots } else { $set = $Dots }
    foreach ($p in $set) {
        $brush = New-Object System.Drawing.SolidBrush((Get-Color $DotColor $p[3]))
        $g.FillEllipse($brush, [single]($p[0] - $p[2]), [single]($p[1] - $p[2]), [single](2 * $p[2]), [single](2 * $p[2]))
        $brush.Dispose()
    }
}

# Bounds of the mark in design units, plus 3 units.
function Get-MarkBounds {
    $path = New-FoilPath
    $m = New-Object System.Drawing.Drawing2D.Matrix
    $m.RotateAt($Foil.Angle, (New-Object System.Drawing.PointF($Foil.Pivot[0], $Foil.Pivot[1])))
    $path.Flatten($m, 0.01)
    $r = $path.GetBounds()
    foreach ($p in $Dots) {
        $dot = New-Object System.Drawing.RectangleF(($p[0] - $p[2]), ($p[1] - $p[2]), (2 * $p[2]), (2 * $p[2]))
        $r = [System.Drawing.RectangleF]::Union($r, $dot)
    }
    $r.Inflate(3, 3)
    $m.Dispose(); $path.Dispose()
    $r
}

# The mark alone (no tile), cropped to its bounds: for the ribbon.
function New-MarkBitmap([int]$Height) {
    $r = Get-MarkBounds
    $scale = $Height / $r.Height
    $width = [int][math]::Ceiling($r.Width * $scale)
    $bmp = New-Object System.Drawing.Bitmap($width, $Height, [System.Drawing.Imaging.PixelFormat]::Format32bppArgb)
    $g = [System.Drawing.Graphics]::FromImage($bmp)
    $g.SmoothingMode = [System.Drawing.Drawing2D.SmoothingMode]::AntiAlias
    $g.PixelOffsetMode = [System.Drawing.Drawing2D.PixelOffsetMode]::HighQuality
    $g.ScaleTransform($scale, $scale)
    $g.TranslateTransform(-$r.X, -$r.Y)
    Add-Mark $g $false
    $g.Dispose()
    $bmp
}
function New-LogoBitmap([int]$Pixels) {
    $small = $Pixels -le $SmallMax
    $n = $Tile.Size
    $bmp = New-Object System.Drawing.Bitmap($Pixels, $Pixels, [System.Drawing.Imaging.PixelFormat]::Format32bppArgb)
    $g = [System.Drawing.Graphics]::FromImage($bmp)
    $g.SmoothingMode = [System.Drawing.Drawing2D.SmoothingMode]::AntiAlias
    $g.PixelOffsetMode = [System.Drawing.Drawing2D.PixelOffsetMode]::HighQuality
    $g.ScaleTransform($Pixels / $n, $Pixels / $n)

    # tile
    $path = New-RoundedRect 0 0 $n $n $Tile.Radius
    $brush = New-Gradient @(0, 0) @(0, $n) $Tile.Top $Tile.Bottom
    $g.FillPath($brush, $path)
    $brush.Dispose(); $path.Dispose()

    if (-not $small) {
        $i = $Tile.Inset
        $path = New-RoundedRect $i $i ($n - 2 * $i) ($n - 2 * $i) ($Tile.Radius - $i)
        $pen = New-Object System.Drawing.Pen((Get-Color $Tile.Stroke), [single]$Tile.StrokeWidth)
        $g.DrawPath($pen, $path)
        $pen.Dispose(); $path.Dispose()
    }

    Add-Mark $g $small

    $g.Dispose()
    $bmp
}

# The mark scaled to a given width, centred on a point of a picture.
function Add-CenteredMark($g, [double]$CenterX, [double]$CenterY, [double]$Width) {
    $r = Get-MarkBounds
    $scale = $Width / $r.Width
    $state = $g.Save()
    $g.TranslateTransform([single]$CenterX, [single]$CenterY)
    $g.ScaleTransform([single]$scale, [single]$scale)
    $g.TranslateTransform([single](-$r.X - $r.Width / 2), [single](-$r.Y - $r.Height / 2))
    Add-Mark $g $false
    $g.Restore($state)
}

function New-Canvas([int]$Width, [int]$Height) {
    $bmp = New-Object System.Drawing.Bitmap($Width, $Height, [System.Drawing.Imaging.PixelFormat]::Format32bppArgb)
    $g = [System.Drawing.Graphics]::FromImage($bmp)
    $g.SmoothingMode = [System.Drawing.Drawing2D.SmoothingMode]::AntiAlias
    $g.PixelOffsetMode = [System.Drawing.Drawing2D.PixelOffsetMode]::HighQuality
    $g.TextRenderingHint = [System.Drawing.Text.TextRenderingHint]::AntiAliasGridFit
    $bmp, $g
}

# A line of text, centred, with its top at $Top. $Size is the font size in pixels.
function Add-CenteredText($g, [string]$Text, [string]$Family, [double]$Size, [string]$Color, [double]$CenterX, [double]$Top) {
    $font = New-Object System.Drawing.Font($Family, [single]$Size, [System.Drawing.FontStyle]::Regular, [System.Drawing.GraphicsUnit]::Pixel)
    if ($font.Name -ne $Family) { throw "font '$Family' is not installed" }
    $brush = New-Object System.Drawing.SolidBrush((Get-Color $Color))
    $format = New-Object System.Drawing.StringFormat([System.Drawing.StringFormat]::GenericTypographic)
    $format.Alignment = [System.Drawing.StringAlignment]::Center
    $g.DrawString($Text, $font, $brush, (New-Object System.Drawing.PointF($CenterX, $Top)), $format)
    $format.Dispose(); $brush.Dispose(); $font.Dispose()
}

# Side picture of the Welcome and Finished pages.
function New-WizardLargeBitmap([int]$Width, [int]$Height) {
    $bmp, $g = New-Canvas $Width $Height
    $brush = New-Gradient @(0, 0) @(0, $Height) $Tile.Top $Tile.Bottom
    $g.FillRectangle($brush, 0, 0, $Width, $Height)
    $brush.Dispose()
    Add-CenteredMark $g ($Width / 2) ($Height * 0.22) ($Width * 0.70)
    Add-CenteredText $g 'Dustbench' 'Segoe UI Semibold' ($Width * 0.160) '#ffffff' ($Width / 2) ($Height * 0.360)
    Add-CenteredText $g 'Workbench for the DUST solver' 'Segoe UI' ($Width * 0.064) '#8b96a8' ($Width / 2) ($Height * 0.360 + $Width * 0.250)
    $g.Dispose()
    $bmp
}

# Top right picture of the other pages.
function New-WizardSmallBitmap([int]$Pixels) {
    $bmp, $g = New-Canvas $Pixels $Pixels
    $g.Clear((Get-Color $PageColor))
    Add-CenteredMark $g ($Pixels / 2) ($Pixels / 2) ($Pixels * 0.86)
    $g.Dispose()
    $bmp
}

function Get-PngBytes($Bitmap) {
    $ms = New-Object System.IO.MemoryStream
    $Bitmap.Save($ms, [System.Drawing.Imaging.ImageFormat]::Png)
    , $ms.ToArray()
    $ms.Dispose()
}

# 32-bit DIB as stored inside an .ico: header, BGRA rows bottom-up, 1-bit AND mask.
function Get-DibBytes($Bitmap) {
    $size = $Bitmap.Width
    $rect = New-Object System.Drawing.Rectangle(0, 0, $size, $size)
    $data = $Bitmap.LockBits($rect, [System.Drawing.Imaging.ImageLockMode]::ReadOnly,
                             [System.Drawing.Imaging.PixelFormat]::Format32bppArgb)
    $row = 4 * $size
    $pixels = New-Object byte[] ($row * $size)
    for ($y = 0; $y -lt $size; $y++) {
        $src = [IntPtr]($data.Scan0.ToInt64() + $y * $data.Stride)
        [System.Runtime.InteropServices.Marshal]::Copy($src, $pixels, ($size - 1 - $y) * $row, $row)
    }
    $Bitmap.UnlockBits($data)

    $mask = New-Object byte[] ([int][math]::Floor(($size + 31) / 32) * 4 * $size)

    $ms = New-Object System.IO.MemoryStream
    $w = New-Object System.IO.BinaryWriter($ms)
    $w.Write([uint32]40)             # biSize
    $w.Write([int32]$size)           # biWidth
    $w.Write([int32](2 * $size))     # biHeight: colour + mask
    $w.Write([uint16]1)              # biPlanes
    $w.Write([uint16]32)             # biBitCount
    $w.Write([uint32]0)              # biCompression
    $w.Write([uint32]($pixels.Length + $mask.Length))
    $w.Write([int32]0); $w.Write([int32]0); $w.Write([uint32]0); $w.Write([uint32]0)
    $w.Write($pixels)
    $w.Write($mask)
    $w.Flush()
    , $ms.ToArray()
    $w.Dispose()
}

# ---------------------------------------------------------------- output
$root = Split-Path -Parent $PSScriptRoot
$imgDir = Join-Path $root 'docs\img'
$assetDir = Join-Path $root 'assets'
foreach ($dir in $imgDir, $assetDir) { [void][System.IO.Directory]::CreateDirectory($dir) }

[System.IO.File]::WriteAllText((Join-Path $imgDir 'logo.svg'), (ConvertTo-LogoSvg),
                               (New-Object System.Text.UTF8Encoding($false)))

$images = @()
foreach ($size in $IcoSizes) {
    $bmp = New-LogoBitmap $size
    if ($size -eq 256) { $bytes = Get-PngBytes $bmp } else { $bytes = Get-DibBytes $bmp }
    $images += , @{ Size = $size; Bytes = $bytes }
    if ($size -eq 256) {
        [System.IO.File]::WriteAllBytes((Join-Path $imgDir 'logo-256.png'), $bytes)
        [System.IO.File]::WriteAllBytes((Join-Path $assetDir 'icon-256.png'), $bytes)
    }
    if ($size -eq 64) {
        [System.IO.File]::WriteAllBytes((Join-Path $assetDir 'icon-64.png'), (Get-PngBytes $bmp))
    }
    $bmp.Dispose()
}

$bmp = New-MarkBitmap 40
[System.IO.File]::WriteAllBytes((Join-Path $assetDir 'mark-40.png'), (Get-PngBytes $bmp))
$bmp.Dispose()

$ms = New-Object System.IO.MemoryStream
$w = New-Object System.IO.BinaryWriter($ms)
$w.Write([uint16]0); $w.Write([uint16]1); $w.Write([uint16]$images.Count)   # ICONDIR
$offset = 6 + 16 * $images.Count
foreach ($img in $images) {
    $dim = [byte]($img.Size % 256)            # 0 means 256
    $w.Write($dim); $w.Write($dim)
    $w.Write([byte]0); $w.Write([byte]0)      # palette size, reserved
    $w.Write([uint16]1); $w.Write([uint16]32) # planes, bits per pixel
    $w.Write([uint32]$img.Bytes.Length)
    $w.Write([uint32]$offset)
    $offset += $img.Bytes.Length
}
foreach ($img in $images) { $w.Write([byte[]]$img.Bytes) }
$w.Flush()
[System.IO.File]::WriteAllBytes((Join-Path $assetDir 'dustbench.ico'), $ms.ToArray())
$w.Dispose()

$setupDir = Join-Path $root 'installer'
foreach ($s in $WizardLarge) {
    $bmp = New-WizardLargeBitmap $s[0] $s[1]
    [System.IO.File]::WriteAllBytes((Join-Path $setupDir "wizard-large-$($s[0]).png"), (Get-PngBytes $bmp))
    $bmp.Dispose()
}
foreach ($size in $WizardSmall) {
    $bmp = New-WizardSmallBitmap $size
    [System.IO.File]::WriteAllBytes((Join-Path $setupDir "wizard-small-$size.png"), (Get-PngBytes $bmp))
    $bmp.Dispose()
}

Write-Host "Logo written to $imgDir, $assetDir and $setupDir"
