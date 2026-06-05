# verify_single_machine_resource_arbitration.ps1
# RP-1: Orchestrator script for Stage 16 resource arbitration verification.
#
# Runs all sub-verifications and writes a combined result to
# verification/stage1/runtime_resource/verification_result.json.
#
# Usage:
#   powershell -NoProfile -ExecutionPolicy Bypass -File verification/stage1/verify_single_machine_resource_arbitration.ps1

$ErrorActionPreference = "Continue"
$scriptDir = Split-Path -Parent $MyInvocation.MyCommand.Path
$repoRoot = Split-Path -Parent (Split-Path -Parent $scriptDir)
$resultDir = Join-Path $repoRoot "verification\stage1\runtime_resource"
$resultPath = Join-Path $resultDir "verification_result.json"

# Ensure output directory exists
if (-not (Test-Path $resultDir)) {
    New-Item -ItemType Directory -Path $resultDir -Force | Out-Null
}

$results = @{
    timestamp = (Get-Date -Format "yyyy-MM-ddTHH:mm:ss.fff")
    cozmio_pid = $null
    checks = @{}
    overall = "UNKNOWN"
}

# 1. Check if cozmio is running
$cozmioProcs = Get-Process -Name "cozmio" -ErrorAction SilentlyContinue
if ($cozmioProcs) {
    $results.cozmio_pid = $cozmioProcs[0].Id
    Write-Host "[OK] cozmio.exe running (PID=$($cozmioProcs[0].Id))" -ForegroundColor Green
} else {
    Write-Host "[WARN] cozmio.exe not running - some checks will be skipped" -ForegroundColor Yellow
}

# 2. Run resource-status binary (RP-1)
Write-Host "`n=== RP-1: Resource Status Probe ===" -ForegroundColor Cyan
$resourceStatusPath = Join-Path $resultDir "latest.json"
try {
    $buildResult = & cargo build --bin resource-status --release 2>&1
    if ($LASTEXITCODE -eq 0) {
        $statusResult = & cargo run --bin resource-status --release 2>&1
        if (Test-Path $resourceStatusPath) {
            $statusJson = Get-Content $resourceStatusPath -Raw | ConvertFrom-Json
            $results.checks.resource_status = @{
                status = "PASS"
                ocr_daemon_count = $statusJson.ocr_daemon_processes.Count
                ocr_backend = $statusJson.ocr_selected_backend
                ocr_device = $statusJson.ocr_selected_device
                nvidia_smi = if ($statusJson.nvidia_smi_raw -match "n/a") { "not_available" } else { "available" }
            }
            Write-Host "[PASS] Resource status collected" -ForegroundColor Green
        } else {
            $results.checks.resource_status = @{ status = "FAIL"; error = "latest.json not created" }
            Write-Host "[FAIL] Resource status file not created" -ForegroundColor Red
        }
    } else {
        $results.checks.resource_status = @{ status = "FAIL"; error = "build failed" }
        Write-Host "[FAIL] resource-status build failed" -ForegroundColor Red
    }
} catch {
    $results.checks.resource_status = @{ status = "ERROR"; error = $_.Exception.Message }
    Write-Host "[ERROR] $($_.Exception.Message)" -ForegroundColor Red
}

# 3. OCR Daemon Singleton Check (RP-3)
Write-Host "`n=== RP-3: OCR Daemon Singleton ===" -ForegroundColor Cyan
$ocrProcs = @()
$allPythonProcs = Get-Process -Name "python*" -ErrorAction SilentlyContinue
foreach ($proc in $allPythonProcs) {
    try {
        $cmdLine = (Get-CimInstance Win32_Process -Filter "ProcessId=$($proc.Id)" -ErrorAction SilentlyContinue).CommandLine
        if ($cmdLine -and $cmdLine -match "paddle_ocr_daemon") {
            $ocrProcs += @{
                pid = $proc.Id
                command_line = $cmdLine
            }
        }
    } catch {}
}

$ocrCount = $ocrProcs.Count
if ($ocrCount -le 1) {
    $results.checks.ocr_daemon_singleton = @{
        status = "PASS"
        daemon_count = $ocrCount
        daemons = $ocrProcs
    }
    Write-Host "[PASS] OCR daemon count: $ocrCount (expected <= 1)" -ForegroundColor Green
} else {
    $results.checks.ocr_daemon_singleton = @{
        status = "FAIL"
        daemon_count = $ocrCount
        daemons = $ocrProcs
    }
    Write-Host "[FAIL] Multiple OCR daemons detected: $ocrCount" -ForegroundColor Red
}

# 4. OCR Backend Selection (RP-2)
Write-Host "`n=== RP-2: OCR Backend Selection ===" -ForegroundColor Cyan
$ownerFile = Join-Path $env:LOCALAPPDATA "cozmio\ocr-runtime\daemon_owner.json"
if (Test-Path $ownerFile) {
    $owner = Get-Content $ownerFile -Raw | ConvertFrom-Json
    $results.checks.ocr_backend_selection = @{
        status = "PASS"
        backend_id = $owner.backend_id
        device = $owner.device
        source = "daemon_owner.json"
    }
    Write-Host "[PASS] OCR backend: $($owner.backend_id) device=$($owner.device)" -ForegroundColor Green
} else {
    $results.checks.ocr_backend_selection = @{
        status = "INFO"
        message = "daemon_owner.json not found (OCR may not have started)"
    }
    Write-Host "[INFO] daemon_owner.json not found" -ForegroundColor Yellow
}

# 5. Model Slot Check (RP-5) - log evidence
Write-Host "`n=== RP-5: Model Slot Backoff Release ===" -ForegroundColor Cyan
$logPath = Join-Path $env:LOCALAPPDATA "cozmio\cozmio.log"
if (Test-Path $logPath) {
    $releaseEvidence = Select-String -Path $logPath -Pattern "released model slot before backoff" -SimpleMatch -ErrorAction SilentlyContinue
    if ($releaseEvidence) {
        $results.checks.model_slot_release = @{
            status = "PASS"
            evidence_count = $releaseEvidence.Count
            latest_line = ($releaseEvidence | Select-Object -Last 1).Line
        }
        Write-Host "[PASS] Model slot release before backoff: $($releaseEvidence.Count) occurrences" -ForegroundColor Green
    } else {
        $results.checks.model_slot_release = @{
            status = "INFO"
            message = "No backoff events in log (may not have triggered yet)"
        }
        Write-Host "[INFO] No backoff release events found in log" -ForegroundColor Yellow
    }
} else {
    $results.checks.model_slot_release = @{ status = "SKIP"; error = "cozmio.log not found" }
    Write-Host "[SKIP] cozmio.log not found" -ForegroundColor Yellow
}

# 6. Warmup Profile Check (RP-6)
Write-Host "`n=== RP-6: Warmup Profile ===" -ForegroundColor Cyan
if (Test-Path $logPath) {
    $warmupEvidence = Select-String -Path $logPath -Pattern "num_predict=16" -SimpleMatch -ErrorAction SilentlyContinue
    if ($warmupEvidence) {
        $results.checks.warmup_profile = @{
            status = "PASS"
            evidence = "num_predict=16 found in log"
        }
        Write-Host "[PASS] Warmup uses reduced num_predict=16" -ForegroundColor Green
    } else {
        $results.checks.warmup_profile = @{
            status = "INFO"
            message = "Warmup evidence not found in log"
        }
        Write-Host "[INFO] Warmup profile evidence not found" -ForegroundColor Yellow
    }
} else {
    $results.checks.warmup_profile = @{ status = "SKIP" }
}

# 7. Overall verdict
$failCount = ($results.checks.Values | Where-Object { $_.status -eq "FAIL" }).Count
$errorCount = ($results.checks.Values | Where-Object { $_.status -eq "ERROR" }).Count

if ($failCount -gt 0 -or $errorCount -gt 0) {
    $results.overall = "FAIL"
    Write-Host "`n=== OVERALL: FAIL ===" -ForegroundColor Red
} else {
    $results.overall = "PASS"
    Write-Host "`n=== OVERALL: PASS ===" -ForegroundColor Green
}

# Write result
$results | ConvertTo-Json -Depth 10 | Set-Content -Path $resultPath -Encoding UTF8
Write-Host "`nResult written to: $resultPath" -ForegroundColor Cyan
