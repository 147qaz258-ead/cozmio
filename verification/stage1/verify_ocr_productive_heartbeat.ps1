# RP-3: Verify OCR productive heartbeat exists and is fresh.
#
# Acceptance:
# - screen_memory/ocr_health.json exists
# - written_at is within last 120 seconds
# - No OCR text payload in the file

$ErrorActionPreference = "Stop"
$outputDir = Join-Path $PSScriptRoot "world_runtime"
New-Item -ItemType Directory -Force -Path $outputDir | Out-Null

$dataDir = "$env:LOCALAPPDATA\cozmio"
$healthPath = Join-Path $dataDir "screen_memory\ocr_health.json"

$result = @{
    test = "verify_ocr_productive_heartbeat"
    timestamp = (Get-Date).ToString("o")
    pass = $true
    checks = @()
}

function Add-Check($name, $passed, $detail) {
    $result.checks += @{
        name = $name
        passed = $passed
        detail = $detail
    }
    if (-not $passed) { $result.pass = $false }
}

if (Test-Path $healthPath) {
    $content = Get-Content $healthPath -Raw
    $json = $content | ConvertFrom-Json

    # Check freshness
    if ($json.written_at) {
        $written = [DateTime]::Parse($json.written_at)
        $age = (Get-Date) - $written
        $fresh = $age.TotalSeconds -lt 120
        Add-Check "ocr_health_is_fresh" $fresh "age_seconds=$([int]$age.TotalSeconds)"
    } else {
        Add-Check "ocr_health_has_written_at" $false "written_at missing"
    }

    # Check no OCR text payload
    $hasOcrText = $content -match '"text"\s*:\s*"[^"]{10,}"'
    Add-Check "ocr_health_no_text_payload" (-not $hasOcrText) "text payload found: $hasOcrText"

    # Check required fields are not merely present, but useful for diagnosis.
    $hasBackend = $null -ne $json.selected_backend -and "$($json.selected_backend)".Trim().Length -gt 0
    Add-Check "ocr_health_has_selected_backend" $hasBackend "selected_backend=$($json.selected_backend)"

    $hasDevice = $null -ne $json.selected_device -and "$($json.selected_device)".Trim().Length -gt 0
    Add-Check "ocr_health_has_selected_device" $hasDevice "selected_device=$($json.selected_device)"

    $hasQueueLen = $null -ne $json.queue_len
    Add-Check "ocr_health_has_queue_len" $hasQueueLen "queue_len present: $hasQueueLen"

    $hasDuplicateSkipCounter = $null -ne $json.frames_skipped_duplicate
    Add-Check "ocr_health_has_duplicate_skip_counter" $hasDuplicateSkipCounter "frames_skipped_duplicate present: $hasDuplicateSkipCounter"
} else {
    Add-Check "ocr_health_exists" $false "File not found: $healthPath"
}

$result | ConvertTo-Json -Depth 5 | Set-Content (Join-Path $outputDir "verify_ocr_productive_heartbeat.json")
if ($result.pass) { exit 0 } else { exit 1 }
