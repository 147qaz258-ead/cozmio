<#
Real-runtime chat E2E tests (RP-Y, 2026-05-25).

Prerequisites:
- ollama serve is running
- qwen3-vl:4b has been pulled

Run:
    powershell -ExecutionPolicy Bypass -File verification/real_runtime_chat_e2e/run.ps1

Outputs:
- verification/real_runtime_chat_e2e/last_run.json (summary)
- verification/real_runtime_chat_e2e/last_run.log (cargo test stdout+stderr)

Exit codes:
- 0 = all integration tests PASS
- non-zero = at least one FAIL or precondition missing

PowerShell compatibility: works on 5.1 (Windows default) and 7+.
We deliberately do NOT use $ErrorActionPreference = 'Stop' because cargo
writes warnings to stderr and PowerShell would treat them as fatal,
killing the script before $LASTEXITCODE is checked.
#>

$ErrorActionPreference = 'Continue'
$root = Resolve-Path "$PSScriptRoot\..\.."
$logFile = Join-Path $PSScriptRoot 'last_run.log'
$resultFile = Join-Path $PSScriptRoot 'last_run.json'
$startTime = Get-Date

function Write-ResultJson($obj) {
    $obj | ConvertTo-Json -Depth 4 | Out-File $resultFile -Encoding UTF8
}

# 1. Check ollama is reachable.
$ollamaUp = $false
$ollamaModels = ''
try {
    $resp = Invoke-WebRequest http://127.0.0.1:11434/api/tags -TimeoutSec 5 -UseBasicParsing
    $tags = $resp.Content | ConvertFrom-Json
    $ollamaModels = ($tags.models.name) -join ', '
    $ollamaUp = $true
    Write-Host "[INFO] ollama UP, models: $ollamaModels"
} catch {
    $msg = $_.Exception.Message
    Write-Host "[FAIL] ollama is not running: $msg"
    Write-ResultJson @{
        status = 'fail'
        reason = 'ollama not running'
        message = $msg
        timestamp = $startTime.ToString('o')
    }
    exit 1
}

# 2. Run cargo test with the env gate.
# Wrap with cmd /c so stderr is merged into stdout BEFORE PowerShell sees
# it; otherwise PowerShell tags every cargo warning as an "error record"
# and a Tee-Object pipeline would lose the real exit code.
$env:COZMIO_TEST_REAL_OLLAMA = '1'
$env:RUST_LOG = 'cozmio=debug'

Push-Location (Join-Path $root 'cozmio\src-tauri')
$testPattern = 'integration_(health_check|chat_returns|chat_with_tools|react_loop)'
$cargoCmd = "cargo test -p cozmio --lib `"$testPattern`" -- --nocapture --test-threads=1 2>&1"
Write-Host "[INFO] running: $cargoCmd"
# cmd /c handles the stderr merge; redirect ALL output to file via cmd's > operator.
& cmd /c "$cargoCmd > `"$logFile`" 2>&1"
$exitCode = $LASTEXITCODE
Pop-Location

# 3. Parse cargo output for PASS/FAIL summary lines.
$logContent = if (Test-Path $logFile) { Get-Content $logFile -Raw -ErrorAction SilentlyContinue } else { '' }
if ($null -eq $logContent) { $logContent = '' }
$passed = ([regex]::Matches($logContent, '\btest result: ok\.')).Count
$failed = ([regex]::Matches($logContent, '\btest result: FAILED\.')).Count
$dllError = $logContent -match 'STATUS_ENTRYPOINT_NOT_FOUND'

# 4. Write the result.
$elapsed = (Get-Date) - $startTime
$nextAction = if ($exitCode -eq 0) {
    'chat e2e OK -- the chat link is currently working'
} elseif ($dllError) {
    'cargo test failed with STATUS_ENTRYPOINT_NOT_FOUND (Windows DLL loader pre-existing). Tests did not run; not actionable here.'
} else {
    'chat e2e failed -- inspect last_run.log to find which integration test regressed'
}

Write-ResultJson @{
    status = if ($exitCode -eq 0) { 'pass' } else { 'fail' }
    exit_code = $exitCode
    elapsed_seconds = [math]::Round($elapsed.TotalSeconds, 1)
    cargo_passed_summaries = $passed
    cargo_failed_summaries = $failed
    dll_loader_error = [bool]$dllError
    test_pattern = $testPattern
    timestamp = $startTime.ToString('o')
    log_file = $logFile
    next_action = $nextAction
}

Write-Host '---'
Write-Host "[INFO] result written to $resultFile"
Write-Host "[INFO] log     written to $logFile"
Write-Host "[INFO] cargo exit code: $exitCode"
exit $exitCode
