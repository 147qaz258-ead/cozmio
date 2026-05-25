#requires -Version 7
<#
桌面端启动后跑一次，验证 chat 链路是否可用。RP-Z (2026-05-25)。

前置：
- cozmio.exe 跑着（`npm run tauri dev` 或 packaged build）
- ollama serve 跑着

跑：
    powershell -ExecutionPolicy Bypass -File verification/health_check.ps1

退出码：
- 0 = chat OK（cozmio.log 有 [health_check_chat] ok 行）
- 1 = chat 不可用（cozmio.log 有 starting 但没 ok）
- 2 = 还没跑过 health_check_chat（中性状态）

触发方式：
- 桌面端 Settings 面板未来会有 "test connection" 按钮（另一计划）
- dev console: invoke('health_check_chat')
- Tauri sidecar / cozmio:// deep link 也行（同样另一计划）

本脚本不主动触发 — 只读最近 100 行 cozmio.log 找证据。
#>

$ErrorActionPreference = 'Stop'

$logFile = "$env:LOCALAPPDATA\cozmio\cozmio.log"
if (-not (Test-Path $logFile)) {
    Write-Error "cozmio.log 不存在 — cozmio.exe 还没跑过"
    exit 1
}

$lookbackLines = 100
$logTail = Get-Content $logFile -Tail $lookbackLines -Raw
$okPattern = '\[health_check_chat\] ok in ([\d.]+)s'
$startPattern = '\[health_check_chat\] starting'
$okMatch = [regex]::Match($logTail, $okPattern)
$startMatch = [regex]::Match($logTail, $startPattern)

if ($okMatch.Success) {
    $elapsed = [double]$okMatch.Groups[1].Value
    Write-Host "[OK] chat health check passed ($($elapsed.ToString('F2'))s)"
    exit 0
} elseif ($startMatch.Success) {
    Write-Error "health_check_chat started but did not complete — check cozmio.log for full error"
    exit 1
} else {
    Write-Host "[INFO] health_check_chat has not been invoked yet"
    Write-Host "       trigger via Settings panel button (future) or dev console: invoke('health_check_chat')"
    exit 2
}
