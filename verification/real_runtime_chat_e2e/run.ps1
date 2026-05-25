#requires -Version 7
<#
真打 ollama 的端到端 chat 测试。RP-Y (2026-05-25)。

前置条件：
- ollama serve 跑着
- qwen3-vl:4b 已 pulled

跑法：
    powershell -ExecutionPolicy Bypass -File verification/real_runtime_chat_e2e/run.ps1

输出：
- verification/real_runtime_chat_e2e/last_run.json (本次结果汇总)
- verification/real_runtime_chat_e2e/last_run.log (cargo test stdout/stderr)
- 退出码：0 = 全部 PASS；非 0 = 至少一项 FAIL

跑得过 = chat 链路当前可用。跑不过 = 立刻知道哪一层挂了，用户不需要再走反馈路径。
#>

$ErrorActionPreference = 'Stop'
$root = Resolve-Path "$PSScriptRoot/../.."
$logFile = "$PSScriptRoot/last_run.log"
$resultFile = "$PSScriptRoot/last_run.json"
$startTime = Get-Date

# 1. 检查 ollama 在跑
try {
    $tags = (Invoke-WebRequest http://127.0.0.1:11434/api/tags -TimeoutSec 5).Content | ConvertFrom-Json
    $models = $tags.models.name -join ', '
    Write-Host "ollama UP, models: $models"
} catch {
    @{
        status = "fail"
        reason = "ollama not running"
        message = $_.Exception.Message
        timestamp = $startTime.ToString('o')
    } | ConvertTo-Json | Out-File $resultFile -Encoding UTF8
    Write-Error "ollama 未启动 — 请先 'ollama serve' 再跑"
    exit 1
}

# 2. 跑 cargo test 含 env var
$env:COZMIO_TEST_REAL_OLLAMA = '1'
$env:RUST_LOG = 'cozmio=debug'

Push-Location "$root/cozmio/src-tauri"
$testPattern = 'integration_(health_check|chat_returns|chat_with_tools|react_loop)'
& cargo test -p cozmio --lib `
    "$testPattern" `
    -- --nocapture --test-threads=1 *>&1 | Tee-Object -FilePath $logFile
$exitCode = $LASTEXITCODE
Pop-Location

# 3. 解析 cargo test stdout 找 PASS/FAIL
$logContent = Get-Content $logFile -Raw
$passed = ([regex]::Matches($logContent, '\btest result: ok\.')).Count
$failed = ([regex]::Matches($logContent, '\btest result: FAILED\.')).Count

# 4. 写结果
$elapsed = (Get-Date) - $startTime
@{
    status = if ($exitCode -eq 0) { "pass" } else { "fail" }
    exit_code = $exitCode
    elapsed_seconds = [math]::Round($elapsed.TotalSeconds, 1)
    cargo_passed_summaries = $passed
    cargo_failed_summaries = $failed
    test_pattern = $testPattern
    timestamp = $startTime.ToString('o')
    log_file = $logFile
    next_action = if ($exitCode -eq 0) {
        "chat 端到端 OK — 桌面端聊天大概率可用"
    } else {
        "chat 端到端失败 — 看 last_run.log 找哪条 integration test 报错；不要让用户做 chat 反馈了"
    }
} | ConvertTo-Json | Out-File $resultFile -Encoding UTF8

Write-Host "---"
Write-Host "结果落到 $resultFile"
exit $exitCode
