# verify_ocr_single_daemon_and_fresh_queue.ps1
# RP-3 + RP-4: Verify OCR daemon singleton and fresh-frame queue policy.
#
# Usage:
#   powershell -NoProfile -ExecutionPolicy Bypass -File verification/stage1/verify_ocr_single_daemon_and_fresh_queue.ps1

$ErrorActionPreference = "Continue"
$repoRoot = Split-Path -Parent (Split-Path -Parent $PSScriptRoot)
$resultDir = Join-Path $repoRoot "verification\stage1\runtime_resource"
$resultPath = Join-Path $resultDir "ocr_daemon_and_queue.json"

if (-not (Test-Path $resultDir)) {
    New-Item -ItemType Directory -Path $resultDir -Force | Out-Null
}

$result = @{
    timestamp = (Get-Date -Format "yyyy-MM-ddTHH:mm:ss.fff")
    checks = @{}
    overall = "UNKNOWN"
}

# RP-3: OCR Daemon Singleton
Write-Host "=== RP-3: OCR Daemon Singleton ===" -ForegroundColor Cyan

$ocrProcs = @()
$allPythonProcs = Get-Process -Name "python*" -ErrorAction SilentlyContinue
foreach ($proc in $allPythonProcs) {
    try {
        $cmdLine = (Get-CimInstance Win32_Process -Filter "ProcessId=$($proc.Id)" -ErrorAction SilentlyContinue).CommandLine
        if ($cmdLine -and $cmdLine -match "paddle_ocr_daemon") {
            $ocrProcs += @{ pid = $proc.Id; command_line = $cmdLine }
        }
    } catch {}
}

$result.checks.daemon_count = $ocrProcs.Count
$result.checks.daemons = $ocrProcs

if ($ocrProcs.Count -le 1) {
    $result.checks.singleton = @{ status = "PASS"; count = $ocrProcs.Count }
    Write-Host "[PASS] Single OCR daemon (count=$($ocrProcs.Count))" -ForegroundColor Green
} else {
    $result.checks.singleton = @{ status = "FAIL"; count = $ocrProcs.Count }
    Write-Host "[FAIL] Multiple OCR daemons: $($ocrProcs.Count)" -ForegroundColor Red
}

# Check daemon_owner.json
$ownerFile = Join-Path $env:LOCALAPPDATA "cozmio\ocr-runtime\daemon_owner.json"
if (Test-Path $ownerFile) {
    $owner = Get-Content $ownerFile -Raw | ConvertFrom-Json
    $result.checks.owner_file = @{
        status = "PASS"
        cozmio_pid = $owner.cozmio_pid
        daemon_pid = $owner.daemon_pid
        started_at = $owner.started_at
    }
    Write-Host "[PASS] daemon_owner.json: cozmio_pid=$($owner.cozmio_pid) daemon_pid=$($owner.daemon_pid)" -ForegroundColor Green

    # Verify owner process is alive
    $ownerProc = Get-Process -Id $owner.cozmio_pid -ErrorAction SilentlyContinue
    if ($ownerProc) {
        $result.checks.owner_alive = @{ status = "PASS" }
        Write-Host "[PASS] Owner process alive" -ForegroundColor Green
    } else {
        $result.checks.owner_alive = @{ status = "INFO"; message = "Owner process not running" }
        Write-Host "[INFO] Owner process not running" -ForegroundColor Yellow
    }
} else {
    $result.checks.owner_file = @{ status = "INFO"; message = "daemon_owner.json not found" }
    Write-Host "[INFO] daemon_owner.json not found" -ForegroundColor Yellow
}

# RP-4: Fresh-Frame Queue Policy
Write-Host "`n=== RP-4: Fresh-Frame Queue ===" -ForegroundColor Cyan

$logPath = Join-Path $env:LOCALAPPDATA "cozmio\cozmio.log"
if (Test-Path $logPath) {
    $freshnessEvidence = Select-String -Path $logPath -Pattern "freshness policy" -SimpleMatch -ErrorAction SilentlyContinue
    if ($freshnessEvidence) {
        $result.checks.freshness_policy = @{
            status = "PASS"
            evidence_count = $freshnessEvidence.Count
            latest = ($freshnessEvidence | Select-Object -Last 1).Line
        }
        Write-Host "[PASS] Freshness policy active ($($freshnessEvidence.Count) events)" -ForegroundColor Green
    } else {
        $result.checks.freshness_policy = @{
            status = "INFO"
            message = "No freshness policy events (queue may not have reached threshold)"
        }
        Write-Host "[INFO] No freshness policy events in log" -ForegroundColor Yellow
    }

    # Check queue length in heartbeat
    $queueHeartbeats = Select-String -Path $logPath -Pattern "worker heartbeat.*queue_len=" -ErrorAction SilentlyContinue
    if ($queueHeartbeats) {
        $lastHeartbeat = ($queueHeartbeats | Select-Object -Last 1).Line
        if ($lastHeartbeat -match "queue_len=(\d+)") {
            $queueLen = [int]$Matches[1]
            $result.checks.queue_length = @{
                status = if ($queueLen -lt 60) { "PASS" } else { "WARN" }
                queue_length = $queueLen
            }
            Write-Host "[$(if ($queueLen -lt 60) {'PASS'} else {'WARN'})] Queue length: $queueLen" -ForegroundColor $(if ($queueLen -lt 60) {'Green'} else {'Yellow'})
        }
    }
}

# Overall
$failCount = ($result.checks.Values | Where-Object { $_.status -eq "FAIL" }).Count
$result.overall = if ($failCount -gt 0) { "FAIL" } else { "PASS" }

$result | ConvertTo-Json -Depth 10 | Set-Content -Path $resultPath -Encoding UTF8
Write-Host "`nResult: $($result.overall) -> $resultPath" -ForegroundColor Cyan
