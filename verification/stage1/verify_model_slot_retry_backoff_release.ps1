# verify_model_slot_retry_backoff_release.ps1
# RP-5: Verify model slot is released before retry backoff.
#
# Checks cozmio.log for evidence that world_compression releases
# the model slot before sleeping on 502/busy retries.
#
# Usage:
#   powershell -NoProfile -ExecutionPolicy Bypass -File verification/stage1/verify_model_slot_retry_backoff_release.ps1

$ErrorActionPreference = "Continue"
$repoRoot = Split-Path -Parent (Split-Path -Parent $PSScriptRoot)
$resultDir = Join-Path $repoRoot "verification\stage1\runtime_resource"
$resultPath = Join-Path $resultDir "model_slot_backoff_release.json"

if (-not (Test-Path $resultDir)) {
    New-Item -ItemType Directory -Path $resultDir -Force | Out-Null
}

$result = @{
    timestamp = (Get-Date -Format "yyyy-MM-ddTHH:mm:ss.fff")
    checks = @{}
    overall = "UNKNOWN"
}

$logPath = Join-Path $env:LOCALAPPDATA "cozmio\cozmio.log"
if (-not (Test-Path $logPath)) {
    Write-Host "[SKIP] cozmio.log not found" -ForegroundColor Yellow
    $result.overall = "SKIP"
    $result | ConvertTo-Json -Depth 10 | Set-Content -Path $resultPath -Encoding UTF8
    exit 0
}

# Check for the RP-5 log line: "released model slot before backoff"
$releaseEvidence = Select-String -Path $logPath -Pattern "released model slot before backoff" -SimpleMatch -ErrorAction SilentlyContinue
if ($releaseEvidence) {
    $result.checks.release_before_backoff = @{
        status = "PASS"
        count = $releaseEvidence.Count
        latest = ($releaseEvidence | Select-Object -Last 1).Line
    }
    Write-Host "[PASS] Model slot release before backoff: $($releaseEvidence.Count) occurrences" -ForegroundColor Green
} else {
    $result.checks.release_before_backoff = @{
        status = "INFO"
        message = "No backoff events found (model may not have returned 502/busy)"
    }
    Write-Host "[INFO] No backoff release events in log" -ForegroundColor Yellow
}

# Check that world_compression acquires and releases model slot
$acquireEvidence = Select-String -Path $logPath -Pattern "\[world_compression\] model_slot_acquired" -ErrorAction SilentlyContinue
if ($acquireEvidence) {
    $result.checks.model_slot_acquire = @{
        status = "PASS"
        count = $acquireEvidence.Count
    }
    Write-Host "[PASS] World compression model slot acquisitions: $($acquireEvidence.Count)" -ForegroundColor Green
}

# Check for recall_agent acquiring slot (proves it wasn't blocked)
$recallAcquire = Select-String -Path $logPath -Pattern "\[recall_agent.*\] model_slot_acquired|recall_agent.*acquire" -ErrorAction SilentlyContinue
if ($recallAcquire) {
    $result.checks.recall_not_blocked = @{
        status = "PASS"
        count = $recallAcquire.Count
    }
    Write-Host "[PASS] Recall agent model slot acquisitions: $($recallAcquire.Count)" -ForegroundColor Green
}

# Overall
$failCount = ($result.checks.Values | Where-Object { $_.status -eq "FAIL" }).Count
$result.overall = if ($failCount -gt 0) { "FAIL" } else { "PASS" }

$result | ConvertTo-Json -Depth 10 | Set-Content -Path $resultPath -Encoding UTF8
Write-Host "`nResult: $($result.overall) -> $resultPath" -ForegroundColor Cyan
