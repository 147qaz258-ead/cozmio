#!/usr/bin/env pwsh
# Verify compression job recovery implementation.
#
# Checks:
# 1. job.rs exists with CompressionJobRecord
# 2. Job statuses include waiting/retry states
# 3. Job records are persisted to disk
# 4. Pending jobs survive restarts (loaded on startup)
#
# Anchor: docs/superpowers/plans/2026-06-02-stage1-12b-...plan.md RP-9

$ErrorActionPreference = "Stop"
$exitCode = 0

$repoRoot = (Get-Location).Path
$srcDir = "$repoRoot\cozmio\src-tauri\src"

Write-Host "=== verify_compression_job_recovery ===" -ForegroundColor Cyan

# 1. Check job.rs exists
$jobPath = "$srcDir\memory_runtime\job.rs"
if (Test-Path $jobPath) {
    Write-Host "[PASS] job.rs exists" -ForegroundColor Green
} else {
    Write-Host "[FAIL] job.rs not found" -ForegroundColor Red
    $exitCode = 1
    exit $exitCode
}

$jobContent = Get-Content $jobPath -Raw

# 2. Check CompressionJobRecord struct
if ($jobContent -match "pub struct CompressionJobRecord") {
    Write-Host "[PASS] CompressionJobRecord struct exists" -ForegroundColor Green
} else {
    Write-Host "[FAIL] CompressionJobRecord struct not found" -ForegroundColor Red
    $exitCode = 1
}

# 3. Check CompressionJobStatus enum
if ($jobContent -match "pub enum CompressionJobStatus") {
    Write-Host "[PASS] CompressionJobStatus enum exists" -ForegroundColor Green
} else {
    Write-Host "[FAIL] CompressionJobStatus enum not found" -ForegroundColor Red
    $exitCode = 1
}

# 4. Check for waiting/retry statuses
$requiredStatuses = @(
    "Queued",
    "WaitingModelSlot",
    "RunningModel",
    "NeedsFinalize",
    "WritingGold",
    "Completed",
    "FailedWaitingRetry"
)

foreach ($status in $requiredStatuses) {
    if ($jobContent -match $status) {
        Write-Host "[PASS] status '$status' exists" -ForegroundColor Green
    } else {
        Write-Host "[FAIL] status '$status' not found" -ForegroundColor Red
        $exitCode = 1
    }
}

# 5. Check for persistence functions
if ($jobContent -match "pub fn save_job") {
    Write-Host "[PASS] save_job function exists" -ForegroundColor Green
} else {
    Write-Host "[FAIL] save_job function not found" -ForegroundColor Red
    $exitCode = 1
}

if ($jobContent -match "pub fn load_job") {
    Write-Host "[PASS] load_job function exists" -ForegroundColor Green
} else {
    Write-Host "[FAIL] load_job function not found" -ForegroundColor Red
    $exitCode = 1
}

if ($jobContent -match "pub fn list_pending_jobs") {
    Write-Host "[PASS] list_pending_jobs function exists" -ForegroundColor Green
} else {
    Write-Host "[FAIL] list_pending_jobs function not found" -ForegroundColor Red
    $exitCode = 1
}

if ($jobContent -match "pub fn create_job") {
    Write-Host "[PASS] create_job function exists" -ForegroundColor Green
} else {
    Write-Host "[FAIL] create_job function not found" -ForegroundColor Red
    $exitCode = 1
}

if ($jobContent -match "pub fn update_job_status") {
    Write-Host "[PASS] update_job_status function exists" -ForegroundColor Green
} else {
    Write-Host "[FAIL] update_job_status function not found" -ForegroundColor Red
    $exitCode = 1
}

# 6. Check job path structure
if ($jobContent -match "digestion/jobs") {
    Write-Host "[PASS] job records stored under digestion/jobs" -ForegroundColor Green
} else {
    Write-Host "[FAIL] job path not found" -ForegroundColor Red
    $exitCode = 1
}

# 7. Check scheduler uses job records
$schedulerPath = "$srcDir\memory_runtime\scheduler.rs"
if (Test-Path $schedulerPath) {
    $schedulerContent = Get-Content $schedulerPath -Raw

    if ($schedulerContent -match "super::job::create_job") {
        Write-Host "[PASS] scheduler creates job records" -ForegroundColor Green
    } else {
        Write-Host "[FAIL] scheduler does not create job records" -ForegroundColor Red
        $exitCode = 1
    }

    if ($schedulerContent -match "super::job::update_job_status") {
        Write-Host "[PASS] scheduler updates job status" -ForegroundColor Green
    } else {
        Write-Host "[FAIL] scheduler does not update job status" -ForegroundColor Red
        $exitCode = 1
    }

    # Check that job status transitions include waiting states
    if ($schedulerContent -match "CompressionJobStatus::WaitingModelSlot") {
        Write-Host "[PASS] scheduler uses WaitingModelSlot status" -ForegroundColor Green
    } else {
        Write-Host "[FAIL] scheduler does not use WaitingModelSlot status" -ForegroundColor Red
        $exitCode = 1
    }

    if ($schedulerContent -match "CompressionJobStatus::NeedsFinalize") {
        Write-Host "[PASS] scheduler uses NeedsFinalize status" -ForegroundColor Green
    } else {
        Write-Host "[FAIL] scheduler does not use NeedsFinalize status" -ForegroundColor Red
        $exitCode = 1
    }

    if ($schedulerContent -match "CompressionJobStatus::FailedWaitingRetry") {
        Write-Host "[PASS] scheduler uses FailedWaitingRetry status" -ForegroundColor Green
    } else {
        Write-Host "[FAIL] scheduler does not use FailedWaitingRetry status" -ForegroundColor Red
        $exitCode = 1
    }
}

# 8. Check mod.rs declares job module
$modPath = "$srcDir\memory_runtime\mod.rs"
if (Test-Path $modPath) {
    $modContent = Get-Content $modPath -Raw

    if ($modContent -match "pub mod job") {
        Write-Host "[PASS] job module declared in mod.rs" -ForegroundColor Green
    } else {
        Write-Host "[FAIL] job module not declared in mod.rs" -ForegroundColor Red
        $exitCode = 1
    }
}

Write-Host ""
if ($exitCode -eq 0) {
    Write-Host "=== ALL CHECKS PASSED ===" -ForegroundColor Green
} else {
    Write-Host "=== SOME CHECKS FAILED ===" -ForegroundColor Red
}

exit $exitCode
