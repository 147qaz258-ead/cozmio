#!/usr/bin/env pwsh
# Runtime verification for model_run_trace.
# Checks: model run trace file exists, has expected events, paths resolve.
# Exit 0 = PASS, Exit 1 = FAIL.
#
# Requires: user has restarted cozmio.exe and chatted at least once.

$ErrorActionPreference = "Stop"
$fail = 0
function Fail($msg) { Write-Host "[FAIL] $msg" -ForegroundColor Red; $script:fail++ }
function Pass($msg) { Write-Host "[PASS] $msg" -ForegroundColor Green }
function Skip($msg) { Write-Host "[SKIP] $msg" -ForegroundColor Yellow }

# Determine data dir.
$dataDir = Join-Path $env:LOCALAPPDATA "cozmio"
$today = (Get-Date).ToString("yyyy-MM-dd")
$mrtPath = Join-Path $dataDir "traces\model_runs\$today.jsonl"

# 1. Model run trace file exists
if (Test-Path $mrtPath) {
    Pass "model run trace file exists: $mrtPath"
} else {
    Fail "model run trace file not found: $mrtPath"
    Write-Host ""
    Write-Host "$fail CHECK(S) FAILED" -ForegroundColor Red
    exit 1
}

# 2. File has at least one line
$lines = Get-Content $mrtPath
if ($lines.Count -gt 0) {
    Pass "model run trace has $($lines.Count) events"
} else {
    Fail "model run trace is empty"
}

# 3. Has at least one area=recall_agent
$hasRecall = $lines | Where-Object { $_ -match '"area":"recall_agent"' }
if ($hasRecall) {
    Pass "has area=recall_agent events"
} else {
    Fail "no area=recall_agent events found"
}

# 4. Has at least one event=model_step_end
$hasStepEnd = $lines | Where-Object { $_ -match '"event":"model_step_end"' }
if ($hasStepEnd) {
    Pass "has event=model_step_end events"
} else {
    Fail "no event=model_step_end events found"
}

# 5. Every line with detail_trace_path has a valid path
$detailLines = $lines | Where-Object { $_ -match '"detail_trace_path":"' }
$detailOk = $true
foreach ($line in $detailLines) {
    $parsed = $line | ConvertFrom-Json
    if ($parsed.detail_trace_path -and -not (Test-Path $parsed.detail_trace_path)) {
        Fail "detail_trace_path does not exist: $($parsed.detail_trace_path)"
        $detailOk = $false
    }
}
if ($detailOk -and $detailLines.Count -gt 0) {
    Pass "all detail_trace_path values resolve ($($detailLines.Count) checked)"
} elseif ($detailLines.Count -eq 0) {
    Skip "no detail_trace_path fields to verify"
}

# 6. Check stage1 report for model_run_trace_path
$reportPath = Join-Path $dataDir "verification\stage1\report.json"
if (Test-Path $reportPath) {
    $report = Get-Content $reportPath -Raw | ConvertFrom-Json
    if ($report.model_run_trace_path) {
        if (Test-Path $report.model_run_trace_path) {
            Pass "stage1 report model_run_trace_path exists: $($report.model_run_trace_path)"
        } else {
            Fail "stage1 report model_run_trace_path does not exist: $($report.model_run_trace_path)"
        }
    } else {
        Skip "stage1 report has no model_run_trace_path field"
    }
} else {
    Skip "stage1 report.json not found"
}

# Summary
Write-Host ""
if ($fail -eq 0) {
    Write-Host "ALL CHECKS PASSED" -ForegroundColor Green
    exit 0
} else {
    Write-Host "$fail CHECK(S) FAILED" -ForegroundColor Red
    exit 1
}
