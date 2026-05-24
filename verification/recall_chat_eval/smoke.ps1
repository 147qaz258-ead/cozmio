# Recall Agent Smoke Eval
#
# 一键脚本：构建 → 跑 batch → 输出 result.json + trace 路径列表
#
# 用法：
#   pwsh -ExecutionPolicy Bypass -File verification/recall_chat_eval/smoke.ps1
#
# 退出码：
#   0 = 全部 case 收到模型答案（不代表答案对，只代表链路活）
#   1 = 至少一条 case 失败（模型超时/工具错/session init 错）

$ErrorActionPreference = "Stop"

$root = Resolve-Path "$PSScriptRoot\..\.."
$crateDir = Join-Path $root "cozmio\src-tauri"
$casesFile = Join-Path $PSScriptRoot "cases.smoke.json"
$resultFile = Join-Path $PSScriptRoot "result.smoke.json"

Write-Host ""
Write-Host "[1/4] Pre-checks"
Write-Host "----------------"

# Check ollama is up
try {
    $null = Invoke-WebRequest -Uri "http://127.0.0.1:11434/api/tags" -TimeoutSec 3 -UseBasicParsing -ErrorAction Stop
    Write-Host "  ollama: UP"
} catch {
    Write-Host "  ollama: DOWN — start it with `ollama.exe serve` then retry" -ForegroundColor Red
    exit 2
}

# Check cases file exists
if (-not (Test-Path $casesFile)) {
    Write-Host "  cases file missing: $casesFile" -ForegroundColor Red
    exit 2
}
Write-Host "  cases file: $casesFile"

# Make sure desktop cozmio is NOT running (would deadlock on api_endpoint port)
$desktop = Get-Process -Name "cozmio" -ErrorAction SilentlyContinue
if ($desktop) {
    Write-Host "  cozmio.exe is running (PID $($desktop.Id)) — eval needs the api port free." -ForegroundColor Yellow
    Write-Host "  Stop the desktop app first, or run eval with a different data dir." -ForegroundColor Yellow
    exit 2
}

Write-Host ""
Write-Host "[2/4] Build cozmio-eval (incremental)"
Write-Host "--------------------------------------"
Push-Location $crateDir
try {
    & cargo build --bin cozmio-eval 2>&1 | ForEach-Object {
        if ($_ -match "^(error|warning:)") { Write-Host "  $_" }
    }
    if ($LASTEXITCODE -ne 0) {
        Write-Host "  build FAILED" -ForegroundColor Red
        exit 1
    }
    Write-Host "  build OK"
} finally {
    Pop-Location
}

Write-Host ""
Write-Host "[3/4] Run batch eval"
Write-Host "--------------------"
Push-Location $crateDir
try {
    & cargo run --bin cozmio-eval --quiet -- batch $casesFile --out $resultFile
    $exitCode = $LASTEXITCODE
} finally {
    Pop-Location
}

Write-Host ""
Write-Host "[4/4] Summary"
Write-Host "-------------"
if (-not (Test-Path $resultFile)) {
    Write-Host "  No result file — batch did not finish." -ForegroundColor Red
    exit 1
}
$report = Get-Content $resultFile -Raw | ConvertFrom-Json
Write-Host "  total: $($report.total)"
Write-Host "  succeeded: $($report.succeeded)"
Write-Host "  failed: $($report.failed)"
Write-Host "  total_elapsed_ms: $($report.total_elapsed_ms)"
Write-Host ""
Write-Host "  Trace files for inspection:"
foreach ($c in $report.cases) {
    $marker = if ($c.error) { "✗" } else { "✓" }
    Write-Host "    $marker $($c.case_id) [$($c.elapsed_ms)ms] -> $($c.trace_path)"
    if ($c.error) {
        Write-Host "      error: $($c.error)" -ForegroundColor Red
    }
}

Write-Host ""
Write-Host "  Result file: $resultFile"
Write-Host "  Inspect any single trace with:"
Write-Host "    Get-Content <trace_path> | ConvertFrom-Json -Depth 100"

exit $exitCode
