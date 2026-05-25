<#
Desktop-launched health check (RP-Z, 2026-05-25).

Prerequisites:
- cozmio.exe is running ('npm run tauri dev' or packaged build)
- ollama serve is running

Run:
    powershell -ExecutionPolicy Bypass -File verification/health_check.ps1

Exit codes:
- 0 = chat OK (cozmio.log contains [health_check_chat] ok line)
- 1 = chat unavailable (cozmio.log has 'starting' but no 'ok')
- 2 = health_check_chat has not been invoked yet (neutral)

How to trigger health_check_chat:
- Future: settings panel "test connection" button (separate plan)
- Dev console: invoke('health_check_chat')
- cozmio:// deep link or Tauri sidecar (separate plan)

This script does not actively trigger health_check_chat. It just reads
the most recent 100 lines of cozmio.log to find evidence of a previous run.
#>

$ErrorActionPreference = 'Continue'

$logFile = "$env:LOCALAPPDATA\cozmio\cozmio.log"
if (-not (Test-Path $logFile)) {
    Write-Host "[FAIL] cozmio.log does not exist -- cozmio.exe has never run"
    exit 1
}

$lookbackLines = 100
# PS 5.1 limitation: cannot combine -Raw and -Tail in the same Get-Content
# call. Read tail lines as an array, then join — equivalent to -Raw + -Tail.
$tailLines = Get-Content $logFile -Tail $lookbackLines
$logTail = ($tailLines -join "`n")
$okPattern = '\[health_check_chat\] ok in ([\d.]+)s'
$startPattern = '\[health_check_chat\] starting'
$okMatch = [regex]::Match($logTail, $okPattern)
$startMatch = [regex]::Match($logTail, $startPattern)

if ($okMatch.Success) {
    $elapsed = [double]$okMatch.Groups[1].Value
    Write-Host "[OK] chat health check passed ($($elapsed.ToString('F2'))s)"
    exit 0
} elseif ($startMatch.Success) {
    Write-Host "[FAIL] health_check_chat started but did not complete -- see cozmio.log for full error"
    exit 1
} else {
    Write-Host "[INFO] health_check_chat has not been invoked yet"
    Write-Host "       trigger via settings panel (future) or dev console: invoke('health_check_chat')"
    exit 2
}
