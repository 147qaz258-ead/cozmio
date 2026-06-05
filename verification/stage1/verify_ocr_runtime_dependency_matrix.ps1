# RP-1: Verify OCR runtime dependency matrix report exists.
#
# Acceptance:
# - screen_memory/ocr_dependency_report.json exists
# - has candidates array
# - has overall_status field

$ErrorActionPreference = "Stop"
$outputDir = Join-Path $PSScriptRoot "world_runtime"
New-Item -ItemType Directory -Force -Path $outputDir | Out-Null

$dataDir = "$env:LOCALAPPDATA\cozmio"
$reportPath = Join-Path $dataDir "screen_memory\ocr_dependency_report.json"

$result = @{
    test = "verify_ocr_runtime_dependency_matrix"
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

if (Test-Path $reportPath) {
    $report = Get-Content $reportPath -Raw | ConvertFrom-Json

    $hasCandidates = $report.candidates.Count -gt 0
    Add-Check "report_has_candidates" $hasCandidates "candidate_count=$($report.candidates.Count)"

    $hasStatus = $null -ne $report.overall_status
    Add-Check "report_has_overall_status" $hasStatus "overall_status=$($report.overall_status)"

    $validStatus = $report.overall_status -in @("usable", "unavailable")
    Add-Check "report_status_is_valid" $validStatus "status=$($report.overall_status)"

    $hasPolicy = $null -ne $report.device_policy
    Add-Check "report_has_device_policy" $hasPolicy "device_policy=$($report.device_policy)"
} else {
    Add-Check "report_exists" $false "File not found: $reportPath"
}

$result | ConvertTo-Json -Depth 5 | Set-Content (Join-Path $outputDir "verify_ocr_runtime_dependency_matrix.json")
if ($result.pass) { exit 0 } else { exit 1 }
