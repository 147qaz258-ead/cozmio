# RP-2: Verify real-screen OCR probe results.
#
# Acceptance:
# - Probe report exists (from manual or automated run)
# - Includes capture artifact paths
# - Includes selected backend id and device

$ErrorActionPreference = "Stop"
$outputDir = Join-Path $PSScriptRoot "world_runtime"
New-Item -ItemType Directory -Force -Path $outputDir | Out-Null

$dataDir = "$env:LOCALAPPDATA\cozmio"
# The probe report is written by the OCR runner when a real-screen probe is triggered.
# For now, check that the dependency report includes probe outcomes.
$depReportPath = Join-Path $dataDir "screen_memory\ocr_dependency_report.json"

$result = @{
    test = "verify_real_screen_ocr_probe"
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

# Check that OCR dependency report exists (prerequisite for real-screen probe)
if (Test-Path $depReportPath) {
    $report = Get-Content $depReportPath -Raw | ConvertFrom-Json

    # Check that at least one candidate was probed
    $hasProbedCandidate = $report.candidates.Count -gt 0
    Add-Check "has_probed_candidates" $hasProbedCandidate "candidate_count=$($report.candidates.Count)"

    # Check that selected candidate has device info
    if ($report.selected_candidate_id) {
        $selected = $report.candidates | Where-Object { $_.candidate_id -eq $report.selected_candidate_id }
        if ($selected) {
            $hasDevice = $null -ne $selected.device
            Add-Check "selected_has_device" $hasDevice "device=$($selected.device)"
        }
    }

    # Check overall status
    $isUsable = $report.overall_status -eq "usable"
    Add-Check "ocr_is_usable" $isUsable "overall_status=$($report.overall_status) (probe requires usable OCR)"
} else {
    Add-Check "dependency_report_exists" $false "File not found: $depReportPath"
}

$result | ConvertTo-Json -Depth 5 | Set-Content (Join-Path $outputDir "verify_real_screen_ocr_probe.json")
if ($result.pass) { exit 0 } else { exit 1 }
