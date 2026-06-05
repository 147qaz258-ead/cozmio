# Verifies the MP4/OCR ready boundary contract.
#
# The product bug this guards: MP4 frames were inserted into the DB and queued
# for OCR while the only file on disk was still <segment>.mp4.tmp, so the OCR
# worker frequently marked frames failed with "MP4 file not found". OCR should
# either use an enqueue-time image override or wait for a ready media file; it
# must not depend on half-written .tmp segments as the primary path.

$ErrorActionPreference = "Stop"

$outputDir = Join-Path $PSScriptRoot "world_runtime"
New-Item -ItemType Directory -Force -Path $outputDir | Out-Null

$repoRoot = Resolve-Path (Join-Path $PSScriptRoot "..\..")
$ocrPath = Join-Path $repoRoot "cozmio\src-tauri\src\screen_memory\capture\ocr_runner.rs"

$result = @{
    test = "verify_ocr_mp4_ready_boundary"
    timestamp = (Get-Date).ToString("o")
    pass = $true
    checks = @()
}

function Add-Check($name, $passed, $detail) {
    $result.checks += @{
        name = $name
        passed = [bool]$passed
        detail = $detail
    }
    if (-not $passed) {
        $result.pass = $false
    }
}

if (-not (Test-Path $ocrPath)) {
    Add-Check "ocr_runner_exists" $false "File not found: $ocrPath"
} else {
    $content = Get-Content -Path $ocrPath -Raw

    Add-Check "ocr_job_has_image_override" `
        ($content -match 'struct\s+OcrJob' -and $content -match 'image_path_override:\s*Option<PathBuf>') `
        "Ocr queue must carry an OCR image override without overwriting FrameFact video_path."

    Add-Check "mp4_enqueue_captures_override" `
        ($content -match 'frame\.storage_kind\s*==\s*"mp4"' -and $content -match 'capture_live_screenshot_to_temp\(&frame\)') `
        "MP4 frames should get an enqueue-time OCR image so worker does not depend on .mp4.tmp readiness."

    Add-Check "worker_uses_override_before_recorded_media" `
        ($content -match 'image_path_override\s*[\r\n\s.]*clone\(\)' -and $content -match 'unwrap_or_else\(\|\|\s*core\.resolve_image_path\(&frame\)\)') `
        "Worker must prefer the enqueue-time OCR image and only fall back to recorded media."

    Add-Check "run_ocr_does_not_resolve_media_again" `
        (-not ($content -match 'fn\s+run_ocr_on_frame') -and $content -match 'fn\s+run_ocr_on_image') `
        "OCR call should use the already resolved image path, not resolve media twice."
}

$result | ConvertTo-Json -Depth 6 | Set-Content -Path (Join-Path $outputDir "verify_ocr_mp4_ready_boundary.json") -Encoding UTF8

if ($result.pass) {
    exit 0
}
exit 1
