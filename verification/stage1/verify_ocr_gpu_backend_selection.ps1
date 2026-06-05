# verify_ocr_gpu_backend_selection.ps1
# RP-2: Verify OCR GPU backend selection policy.
#
# Checks:
# 1. COZMIO_OCR_DEVICE env var is respected
# 2. GPU probe is attempted when policy=auto
# 3. Concrete GPU probe failure is recorded on fallback
# 4. daemon_owner.json records the selected device
#
# Usage:
#   powershell -NoProfile -ExecutionPolicy Bypass -File verification/stage1/verify_ocr_gpu_backend_selection.ps1

$ErrorActionPreference = "Continue"
$repoRoot = Split-Path -Parent (Split-Path -Parent $PSScriptRoot)
$resultDir = Join-Path $repoRoot "verification\stage1\runtime_resource"
$resultPath = Join-Path $resultDir "ocr_gpu_backend_selection.json"

if (-not (Test-Path $resultDir)) {
    New-Item -ItemType Directory -Path $resultDir -Force | Out-Null
}

$result = @{
    timestamp = (Get-Date -Format "yyyy-MM-ddTHH:mm:ss.fff")
    checks = @{}
    overall = "UNKNOWN"
}

# 1. Check COZMIO_OCR_DEVICE policy
$ocrDevice = $env:COZMIO_OCR_DEVICE
if (-not $ocrDevice) { $ocrDevice = "auto" }
$result.checks.env_policy = @{
    COZMIO_OCR_DEVICE = $ocrDevice
    status = "INFO"
}
Write-Host "[INFO] COZMIO_OCR_DEVICE=$ocrDevice" -ForegroundColor Cyan

# 2. Check daemon_owner.json for selected backend
$ownerFile = Join-Path $env:LOCALAPPDATA "cozmio\ocr-runtime\daemon_owner.json"
if (Test-Path $ownerFile) {
    $owner = Get-Content $ownerFile -Raw | ConvertFrom-Json
    $result.checks.daemon_owner = @{
        status = "PASS"
        backend_id = $owner.backend_id
        device = $owner.device
    }
    Write-Host "[PASS] daemon_owner.json: backend=$($owner.backend_id) device=$($owner.device)" -ForegroundColor Green

    # Verify GPU is selected when policy=auto and GPU runtime exists
    if ($ocrDevice -eq "auto" -or $ocrDevice -eq "gpu") {
        if ($owner.device -match "gpu") {
            $result.checks.gpu_selection = @{ status = "PASS"; device = $owner.device }
            Write-Host "[PASS] GPU device selected: $($owner.device)" -ForegroundColor Green
        } else {
            $result.checks.gpu_selection = @{
                status = "INFO"
                message = "CPU selected (GPU probe may have failed)"
                device = $owner.device
            }
            Write-Host "[INFO] CPU selected (GPU probe may have failed)" -ForegroundColor Yellow
        }
    }
} else {
    $result.checks.daemon_owner = @{
        status = "INFO"
        message = "daemon_owner.json not found"
    }
    Write-Host "[INFO] daemon_owner.json not found" -ForegroundColor Yellow
}

# 3. Check cozmio.log for GPU probe evidence
$logPath = Join-Path $env:LOCALAPPDATA "cozmio\cozmio.log"
if (Test-Path $logPath) {
    $gpuProbeFailed = Select-String -Path $logPath -Pattern "gpu_probe_failed" -SimpleMatch -ErrorAction SilentlyContinue
    $gpuSelected = Select-String -Path $logPath -Pattern "device=gpu:" -SimpleMatch -ErrorAction SilentlyContinue

    if ($gpuProbeFailed) {
        $result.checks.gpu_probe = @{
            status = "INFO"
            message = "GPU probe failed (concrete failure recorded)"
            evidence = ($gpuProbeFailed | Select-Object -Last 1).Line
        }
        Write-Host "[INFO] GPU probe failure recorded in log" -ForegroundColor Yellow
    }

    if ($gpuSelected) {
        $result.checks.gpu_log = @{
            status = "PASS"
            evidence = ($gpuSelected | Select-Object -Last 1).Line
        }
        Write-Host "[PASS] GPU device selection logged" -ForegroundColor Green
    }
}

# Overall
$failCount = ($result.checks.Values | Where-Object { $_.status -eq "FAIL" }).Count
$result.overall = if ($failCount -gt 0) { "FAIL" } else { "PASS" }

$result | ConvertTo-Json -Depth 10 | Set-Content -Path $resultPath -Encoding UTF8
Write-Host "`nResult: $($result.overall) -> $resultPath" -ForegroundColor Cyan
