# ocr_standalone_test.ps1
# Standalone Windows OCR test - calls Windows.Media.Ocr (WinRT) directly
# Usage: powershell -ExecutionPolicy Bypass -File ocr_standalone_test.ps1 -ImagePath "C:\path\to\image.jpg"

param(
    [Parameter(Mandatory=$true)]
    [string]$ImagePath
)

$ErrorActionPreference = 'Stop'
$OutputEncoding = [System.Text.Encoding]::UTF8
[Console]::OutputEncoding = [System.Text.Encoding]::UTF8

$ImagePath = (Resolve-Path $ImagePath).Path
Write-Host "========================================"
Write-Host " Windows OCR Standalone Test"
Write-Host "========================================"
Write-Host "Image: $ImagePath"
Write-Host ("File size: {0:N0} KB" -f ((Get-Item $ImagePath).Length / 1KB))
Write-Host ""

# Load WinRT types
Add-Type -AssemblyName System.Runtime.WindowsRuntime

$null = [Windows.Media.Ocr.OcrEngine, Windows.Foundation, ContentType=WindowsRuntime]
$null = [Windows.Graphics.Imaging.BitmapDecoder, Windows.Foundation, ContentType=WindowsRuntime]
$null = [Windows.Graphics.Imaging.SoftwareBitmap, Windows.Foundation, ContentType=WindowsRuntime]
$null = [Windows.Storage.StorageFile, Windows.Foundation, ContentType=WindowsRuntime]
$null = [Windows.Storage.Streams.RandomAccessStream, Windows.Foundation, ContentType=WindowsRuntime]

# Async helper: convert WinRT IAsyncOperation<T> to .NET Task<T> and wait
function Invoke-WinRTAsync {
    param($AsyncOp, [Type]$ResultType)
    $allMethods = [System.WindowsRuntimeSystemExtensions].GetMethods()
    if ($ResultType) {
        $generic = $allMethods | Where-Object {
            $_.Name -eq 'AsTask' -and $_.IsGenericMethod -and $_.GetParameters().Count -eq 1
        } | Select-Object -First 1
        $typed = $generic.MakeGenericMethod($ResultType)
        $task = $typed.Invoke($null, @($AsyncOp))
    } else {
        $nonGeneric = $allMethods | Where-Object {
            $_.Name -eq 'AsTask' -and (-not $_.IsGenericMethod) -and $_.GetParameters().Count -eq 1
        } | Select-Object -First 1
        $task = $nonGeneric.Invoke($null, @($AsyncOp))
    }
    $task.Wait(-1) | Out-Null
    if ($ResultType) { return $task.Result }
}

# List available OCR languages
Write-Host "---- Available OCR Languages ----"
$availLangs = [Windows.Media.Ocr.OcrEngine]::AvailableRecognizerLanguages
if ($availLangs.Count -eq 0) {
    Write-Host "  No OCR language packs found!"
    exit 1
}
foreach ($lang in $availLangs) {
    Write-Host ("  {0}  ({1})" -f $lang.LanguageTag, $lang.DisplayName)
}
Write-Host ""

# Load image via WinRT
Write-Host "---- Loading Image ----"
$fileOp = [Windows.Storage.StorageFile]::GetFileFromPathAsync($ImagePath)
$file = Invoke-WinRTAsync $fileOp ([Windows.Storage.StorageFile])

$streamOp = $file.OpenAsync([Windows.Storage.FileAccessMode]::Read)
$stream = Invoke-WinRTAsync $streamOp ([Windows.Storage.Streams.IRandomAccessStream])

$decoderOp = [Windows.Graphics.Imaging.BitmapDecoder]::CreateAsync($stream)
$decoder = Invoke-WinRTAsync $decoderOp ([Windows.Graphics.Imaging.BitmapDecoder])

$bitmapOp = $decoder.GetSoftwareBitmapAsync(
    [Windows.Graphics.Imaging.BitmapPixelFormat]::Bgra8,
    [Windows.Graphics.Imaging.BitmapAlphaMode]::Premultiplied
)
$bitmap = Invoke-WinRTAsync $bitmapOp ([Windows.Graphics.Imaging.SoftwareBitmap])

Write-Host ("  Size: {0} x {1}" -f $bitmap.PixelWidth, $bitmap.PixelHeight)
Write-Host ""

# Run OCR with each available engine
foreach ($lang in $availLangs) {
    Write-Host "=========================================="
    Write-Host (" Engine: {0} ({1})" -f $lang.LanguageTag, $lang.DisplayName)
    Write-Host "=========================================="

    $engine = [Windows.Media.Ocr.OcrEngine]::TryCreateFromLanguage($lang)
    if (-not $engine) {
        Write-Host "  Failed to create engine!"
        continue
    }

    $sw = [System.Diagnostics.Stopwatch]::StartNew()
    $resultOp = $engine.RecognizeAsync($bitmap)
    $result = Invoke-WinRTAsync $resultOp ([Windows.Media.Ocr.OcrResult])
    $sw.Stop()

    Write-Host ("  Recognition time: {0} ms" -f $sw.ElapsedMilliseconds)
    Write-Host ("  TextAngle: {0}" -f $result.TextAngle)
    Write-Host ""

    # Full text output
    Write-Host "  ---- Full Text ----"
    $fullText = $result.Text
    if ([string]::IsNullOrWhiteSpace($fullText)) {
        Write-Host "  (empty)"
    } else {
        Write-Host $fullText
    }
    Write-Host ""

    # Line-by-line with word details
    Write-Host "  ---- Lines and Words ----"
    $lineIdx = 0
    foreach ($line in $result.Lines) {
        $lineIdx++
        Write-Host ("  Line {0}: {1}" -f $lineIdx, $line.Text)

        $wordIdx = 0
        foreach ($word in $line.Words) {
            $wordIdx++
            $r = $word.BoundingRect
            Write-Host ("    Word {0}: '{1}'  bbox=({2},{3},{4},{5})" -f $wordIdx, $word.Text, [int]$r.X, [int]$r.Y, [int]$r.Width, [int]$r.Height)
        }
    }
    Write-Host ("  Total lines: {0}" -f $lineIdx)
    Write-Host ""
}

Write-Host "========================================"
Write-Host " Done"
Write-Host "========================================"
