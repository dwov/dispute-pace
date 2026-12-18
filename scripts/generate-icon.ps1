Add-Type -AssemblyName System.Drawing
$assetDir = Join-Path $PSScriptRoot '../assets'
$sizes = @(16, 24, 32, 48, 64, 128, 256)
$images = @()
foreach ($size in $sizes) {
    $bitmap = New-Object System.Drawing.Bitmap($size, $size)
    $g = [System.Drawing.Graphics]::FromImage($bitmap)
    $g.SmoothingMode = 'AntiAlias'
    $g.ScaleTransform(($size / 256.0), ($size / 256.0))
    $tile = New-Object System.Drawing.Drawing2D.GraphicsPath
    $tile.AddArc(8, 8, 64, 64, 180, 90)
    $tile.AddArc(184, 8, 64, 64, 270, 90)
    $tile.AddArc(184, 184, 64, 64, 0, 90)
    $tile.AddArc(8, 184, 64, 64, 90, 90)
    $tile.CloseFigure()
    $background = New-Object System.Drawing.SolidBrush([System.Drawing.Color]::FromArgb(27, 34, 41))
    $accent = New-Object System.Drawing.Pen([System.Drawing.Color]::FromArgb(99, 218, 185), 17)
    $hand = New-Object System.Drawing.Pen([System.Drawing.Color]::FromArgb(239, 248, 245), 17)
    $hand.StartCap = 'Round'; $hand.EndCap = 'Round'
    $g.FillPath($background, $tile)
    $g.DrawEllipse($accent, 51, 51, 154, 154)
    $g.DrawLine($hand, 128, 128, 128, 83)
    $g.DrawLine($hand, 128, 128, 164, 149)
    $stream = New-Object System.IO.MemoryStream
    $bitmap.Save($stream, [System.Drawing.Imaging.ImageFormat]::Png)
    $images += ,($stream.ToArray())
    if ($size -eq 256) { $bitmap.Save((Join-Path $assetDir 'app-icon.png'), [System.Drawing.Imaging.ImageFormat]::Png) }
    if ($size -eq 64) {
        $rgba = New-Object byte[] (64 * 64 * 4)
        for ($y = 0; $y -lt 64; $y++) { for ($x = 0; $x -lt 64; $x++) {
            $c = $bitmap.GetPixel($x, $y); $i = ($y * 64 + $x) * 4
            $rgba[$i] = $c.R; $rgba[$i+1] = $c.G; $rgba[$i+2] = $c.B; $rgba[$i+3] = $c.A
        }}
        [IO.File]::WriteAllBytes((Join-Path $assetDir 'app-icon.rgba'), $rgba)
    }
    $stream.Dispose(); $g.Dispose(); $bitmap.Dispose(); $tile.Dispose(); $background.Dispose(); $accent.Dispose(); $hand.Dispose()
}
$file = [IO.File]::Create((Join-Path $assetDir 'app-icon.ico'))
$writer = New-Object IO.BinaryWriter($file)
$writer.Write([uint16]0); $writer.Write([uint16]1); $writer.Write([uint16]$sizes.Count)
$offset = 6 + 16 * $sizes.Count
for ($i = 0; $i -lt $sizes.Count; $i++) {
    $dimension = $sizes[$i] % 256
    $writer.Write([byte]$dimension); $writer.Write([byte]$dimension)
    $writer.Write([byte]0); $writer.Write([byte]0); $writer.Write([uint16]1); $writer.Write([uint16]32)
    $writer.Write([uint32]$images[$i].Length); $writer.Write([uint32]$offset)
    $offset += $images[$i].Length
}
foreach ($bytes in $images) { $writer.Write([byte[]]$bytes) }
$writer.Dispose()
