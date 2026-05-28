$ErrorActionPreference = 'Stop'
Add-Type -AssemblyName System.Drawing

$root = Resolve-Path "$PSScriptRoot\.."
$outDir = Join-Path $root 'out'
New-Item -ItemType Directory -Force -Path $outDir | Out-Null
$out = Join-Path $outDir 'contact-sheet.png'

$files = Get-ChildItem -Path $root.Path -File | Where-Object { $_.Extension -eq '.png' -and $_.Name -like '*png' -and $_.Name -notlike 'contact-sheet*' -and $_.Name -ne 'logo.png' } | Sort-Object Name
if ($files.Count -eq 0) { Write-Error 'no png in project root'; exit 1 }

$cols = 4
$rows = [Math]::Ceiling($files.Count / $cols)

$thumbW = 460
$thumbH = 260
$labelH = 56
$pad = 18

$totalW = $cols * $thumbW + ($cols + 1) * $pad
$totalH = $rows * ($thumbH + $labelH) + ($rows + 1) * $pad + 80

$bmp = New-Object System.Drawing.Bitmap($totalW, $totalH)
$g = [System.Drawing.Graphics]::FromImage($bmp)
$g.SmoothingMode = [System.Drawing.Drawing2D.SmoothingMode]::AntiAlias
$g.InterpolationMode = [System.Drawing.Drawing2D.InterpolationMode]::HighQualityBicubic
$g.TextRenderingHint = [System.Drawing.Text.TextRenderingHint]::AntiAlias
$g.Clear([System.Drawing.Color]::FromArgb(250, 250, 248))

$titleFont = New-Object System.Drawing.Font('Microsoft YaHei', 22, [System.Drawing.FontStyle]::Bold)
$titleBrush = New-Object System.Drawing.SolidBrush([System.Drawing.Color]::FromArgb(14, 14, 16))
$g.DrawString("Cozmio assets index - $($files.Count) images", $titleFont, $titleBrush, 24, 22)
$titleFont.Dispose()
$titleBrush.Dispose()

$idxFont   = New-Object System.Drawing.Font('Consolas', 20, [System.Drawing.FontStyle]::Bold)
$nameFont  = New-Object System.Drawing.Font('Consolas', 12, [System.Drawing.FontStyle]::Regular)
$idxBg     = New-Object System.Drawing.SolidBrush([System.Drawing.Color]::FromArgb(27, 111, 255))
$idxBrush  = [System.Drawing.Brushes]::White
$nameBrush = New-Object System.Drawing.SolidBrush([System.Drawing.Color]::FromArgb(60, 60, 60))
$borderPen = New-Object System.Drawing.Pen([System.Drawing.Color]::FromArgb(229, 228, 223), 1)

for ($i = 0; $i -lt $files.Count; $i++) {
  $col = $i % $cols
  $row = [int][Math]::Floor($i / $cols)
  $x = $pad + $col * ($thumbW + $pad)
  $y = 80 + $pad + $row * ($thumbH + $labelH + $pad)

  $img = [System.Drawing.Image]::FromFile($files[$i].FullName)
  $scale = [Math]::Min($thumbW / $img.Width, $thumbH / $img.Height)
  $w = [int]($img.Width * $scale)
  $h = [int]($img.Height * $scale)
  $cx = $x + [int](($thumbW - $w) / 2)
  $cy = $y + [int](($thumbH - $h) / 2)

  $g.FillRectangle([System.Drawing.Brushes]::White, [System.Drawing.Rectangle]::new($x, $y, $thumbW, $thumbH))
  $g.DrawImage($img, $cx, $cy, $w, $h)
  $g.DrawRectangle($borderPen, [System.Drawing.Rectangle]::new($x, $y, $thumbW - 1, $thumbH - 1))
  $img.Dispose()

  $idxText = '[{0:D2}]' -f ($i + 1)
  $idxSize = $g.MeasureString($idxText, $idxFont)
  $bw = [int]($idxSize.Width + 18)
  $bh = [int]($idxSize.Height + 8)
  $g.FillRectangle($idxBg, [System.Drawing.Rectangle]::new($x + 8, $y + 8, $bw, $bh))
  $g.DrawString($idxText, $idxFont, $idxBrush, $x + 17, $y + 12)

  $shortName = $files[$i].Name
  $g.DrawString($shortName, $nameFont, $nameBrush, [single]($x + 4), [single]($y + $thumbH + 8))
}

$idxFont.Dispose()
$nameFont.Dispose()
$idxBg.Dispose()
$nameBrush.Dispose()
$borderPen.Dispose()
$g.Dispose()

$bmp.Save($out, [System.Drawing.Imaging.ImageFormat]::Png)
$bmp.Dispose()

$kb = [int]((Get-Item $out).Length / 1024)
Write-Host "wrote $out ($kb KB)"