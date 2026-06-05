#!/usr/bin/env pwsh
# Verify world compression uses model_call_coordinator.
#
# Checks:
# 1. scheduler.rs does not contain direct Ollama bypass comments/paths
# 2. coordinator has world_compression source registered
# 3. warmup goes through coordinator
#
# Anchor: docs/superpowers/plans/2026-06-02-stage1-12b-...plan.md RP-9

$ErrorActionPreference = "Stop"
$exitCode = 0

$repoRoot = (Get-Location).Path
$srcDir = "$repoRoot\cozmio\src-tauri\src"

Write-Host "=== verify_world_compression_model_queue ===" -ForegroundColor Cyan

# 1. Check scheduler.rs does NOT bypass coordinator
$schedulerPath = "$srcDir\memory_runtime\scheduler.rs"
if (Test-Path $schedulerPath) {
    $schedulerContent = Get-Content $schedulerPath -Raw

    # Check for old bypass pattern
    if ($schedulerContent -match "We bypass model_call_coordinator") {
        Write-Host "[FAIL] scheduler.rs still contains bypass comment for coordinator" -ForegroundColor Red
        $exitCode = 1
    } else {
        Write-Host "[PASS] scheduler.rs does not bypass coordinator" -ForegroundColor Green
    }

    # Check for direct Ollama API calls without coordinator
    if ($schedulerContent -match 'reqwest::Client.*\.post\(' -and $schedulerContent -notmatch "coordinator\.acquire") {
        Write-Host "[FAIL] scheduler.rs may have direct HTTP calls without coordinator" -ForegroundColor Red
        $exitCode = 1
    } else {
        Write-Host "[PASS] scheduler.rs uses coordinator for model calls" -ForegroundColor Green
    }

    # Check for coordinator acquire pattern
    if ($schedulerContent -match "coordinator\.acquire|classify_request_source") {
        Write-Host "[PASS] scheduler.rs references coordinator acquire" -ForegroundColor Green
    } else {
        Write-Host "[WARN] scheduler.rs may not be using coordinator acquire" -ForegroundColor Yellow
    }
} else {
    Write-Host "[FAIL] scheduler.rs not found" -ForegroundColor Red
    $exitCode = 1
}

# 2. Check model_call_coordinator.rs has world_compression source
$coordinatorPath = "$srcDir\model_call_coordinator.rs"
if (Test-Path $coordinatorPath) {
    $coordinatorContent = Get-Content $coordinatorPath -Raw

    if ($coordinatorContent -match '"world_compression"') {
        Write-Host "[PASS] coordinator has world_compression source" -ForegroundColor Green
    } else {
        Write-Host "[FAIL] coordinator missing world_compression source" -ForegroundColor Red
        $exitCode = 1
    }

    if ($coordinatorContent -match '"world_compression_finalize"') {
        Write-Host "[PASS] coordinator has world_compression_finalize source" -ForegroundColor Green
    } else {
        Write-Host "[FAIL] coordinator missing world_compression_finalize source" -ForegroundColor Red
        $exitCode = 1
    }

    if ($coordinatorContent -match '"warmup"') {
        Write-Host "[PASS] coordinator has warmup source" -ForegroundColor Green
    } else {
        Write-Host "[FAIL] coordinator missing warmup source" -ForegroundColor Red
        $exitCode = 1
    }

    # Check that these sources have allow_wait = true
    # The pattern spans multiple lines, so check for the block
    if ($coordinatorContent -match '"world_compression"[\s\S]*?allow_wait:\s*true') {
        Write-Host "[PASS] world_compression has allow_wait=true" -ForegroundColor Green
    } else {
        Write-Host "[FAIL] world_compression should have allow_wait=true" -ForegroundColor Red
        $exitCode = 1
    }
} else {
    Write-Host "[FAIL] model_call_coordinator.rs not found" -ForegroundColor Red
    $exitCode = 1
}

# 3. Check warmup goes through coordinator
$sessionPath = "$srcDir\recall_agent\session.rs"
if (Test-Path $sessionPath) {
    $sessionContent = Get-Content $sessionPath -Raw

    if ($sessionContent -match "coordinator\.acquire" -and $sessionContent -match "warmup") {
        Write-Host "[PASS] warmup goes through coordinator" -ForegroundColor Green
    } else {
        Write-Host "[FAIL] warmup may bypass coordinator" -ForegroundColor Red
        $exitCode = 1
    }
} else {
    Write-Host "[FAIL] recall_agent/session.rs not found" -ForegroundColor Red
    $exitCode = 1
}

# 4. Check runtime audit includes backlog health
$auditPath = "$srcDir\memory_runtime\audit.rs"
if (Test-Path $auditPath) {
    $auditContent = Get-Content $auditPath -Raw

    if ($auditContent -match "BacklogHealthReport") {
        Write-Host "[PASS] audit includes BacklogHealthReport" -ForegroundColor Green
    } else {
        Write-Host "[FAIL] audit missing BacklogHealthReport" -ForegroundColor Red
        $exitCode = 1
    }
} else {
    Write-Host "[FAIL] audit.rs not found" -ForegroundColor Red
    $exitCode = 1
}

Write-Host ""
if ($exitCode -eq 0) {
    Write-Host "=== ALL CHECKS PASSED ===" -ForegroundColor Green
} else {
    Write-Host "=== SOME CHECKS FAILED ===" -ForegroundColor Red
}

exit $exitCode
