# Menggambar icon.ico, serta icon.png dan wizard.png untuk installernya. Hanya perlu dijalankan lagi
# bila gambarnya diubah, dari apps/windows/package:
#   powershell -ExecutionPolicy Bypass -File helper/icon.ps1
# Dengan -Preview, setiap ukuran juga disimpan sebagai PNG di folder itu.
param([string]$Preview)

$ErrorActionPreference = 'Stop'
Add-Type -AssemblyName System.Drawing

# Ukuran yang dipakai tray, taskbar, dan Explorer di berbagai skala layar.
$sizes = 16, 20, 24, 32, 40, 48, 64, 256
# Gambarnya disusun di kotak 16 x 16, supaya semua tepinya tajam di ukuran terkecil.
$grid = 16
$amber = [Drawing.ColorTranslator]::FromHtml('#F7A928')
$dark = [Drawing.ColorTranslator]::FromHtml('#1B1B1F')
$white = [Drawing.Color]::White

function New-Shape([single]$x, [single]$y, [single]$width, [single]$height, [single]$radius) {
    $path = New-Object Drawing.Drawing2D.GraphicsPath
    $side = 2 * [Math]::Min($radius, [Math]::Min($width, $height) / 2)
    $path.AddArc($x, $y, $side, $side, 180, 90)
    $path.AddArc($x + $width - $side, $y, $side, $side, 270, 90)
    $path.AddArc($x + $width - $side, $y + $height - $side, $side, $side, 0, 90)
    $path.AddArc($x, $y + $height - $side, $side, $side, 90, 90)
    $path.CloseFigure()
    $path
}

function New-Icon([int]$pixels) {
    $bitmap = New-Object Drawing.Bitmap $pixels, $pixels, ([Drawing.Imaging.PixelFormat]::Format32bppArgb)
    $canvas = [Drawing.Graphics]::FromImage($bitmap)
    $canvas.SmoothingMode = 'AntiAlias'
    $canvas.PixelOffsetMode = 'Half'
    $scale = $pixels / $grid
    # Tepi setiap bentuk dibulatkan ke piksel terdekat, supaya tidak kabur di skala layar 125%.
    $fill = {
        param($color, [double]$left, [double]$top, [double]$right, [double]$bottom, [double]$radius)
        $edges = $left, $top, $right, $bottom | ForEach-Object {
            [Math]::Round($_ * $scale, [MidpointRounding]::AwayFromZero)
        }
        $shape = New-Shape $edges[0] $edges[1] ($edges[2] - $edges[0]) ($edges[3] - $edges[1]) ($radius * $scale)
        $brush = New-Object Drawing.SolidBrush $color
        $canvas.FillPath($brush, $shape)
        $brush.Dispose()
        $shape.Dispose()
    }

    & $fill $amber 0 0 16 16 3
    # Notch menempel di tepi atas, jadi sudut atasnya berada di luar gambar.
    & $fill $dark 3 -4 13 9 2
    # Visualizer.
    & $fill $white 4 4 6 7 1
    & $fill $white 7 2 9 7 1
    & $fill $white 10 3 12 7 1
    # Baris lirik di bawah notch.
    & $fill $dark 4 11 12 13 1
    $canvas.Dispose()
    $stream = New-Object IO.MemoryStream
    $bitmap.Save($stream, [Drawing.Imaging.ImageFormat]::Png)
    , $stream.ToArray()
}

$images = foreach ($size in $sizes) { , (New-Icon $size) }
if ($Preview) {
    for ($index = 0; $index -lt $sizes.Count; $index++) {
        [IO.File]::WriteAllBytes((Join-Path $Preview "$($sizes[$index]).png"), $images[$index])
    }
}

# Daftar isi berkas ICO, lalu semua gambarnya sebagai PNG.
$stream = New-Object IO.MemoryStream
$writer = New-Object IO.BinaryWriter $stream
foreach ($value in 0, 1, $sizes.Count) { $writer.Write([uint16]$value) }
$offset = 6 + 16 * $sizes.Count
for ($index = 0; $index -lt $sizes.Count; $index++) {
    # Nol berarti 256.
    $side = [byte]($sizes[$index] % 256)
    foreach ($value in $side, $side, 0, 0) { $writer.Write([byte]$value) }
    foreach ($value in 1, 32) { $writer.Write([uint16]$value) }
    foreach ($value in $images[$index].Length, $offset) { $writer.Write([uint32]$value) }
    $offset += $images[$index].Length
}
foreach ($image in $images) { $writer.Write([byte[]]$image) }
$package = Split-Path $PSScriptRoot
[IO.File]::WriteAllBytes((Join-Path $package 'icon.ico'), $stream.ToArray())
[IO.File]::WriteAllBytes((Join-Path $package 'icon.png'), $images[-1])

# Sisi kiri halaman terakhir installer, yang selalu 164 x 314 dikali skala layar.
$wizard = New-Object Drawing.Bitmap 492, 942
$canvas = [Drawing.Graphics]::FromImage($wizard)
$canvas.Clear($dark)
$icon = [Drawing.Image]::FromStream((New-Object IO.MemoryStream (, $images[-1])))
$canvas.DrawImage($icon, 118, 343, 256, 256)
$canvas.Dispose()
$wizard.Save((Join-Path $package 'wizard.png'), [Drawing.Imaging.ImageFormat]::Png)
