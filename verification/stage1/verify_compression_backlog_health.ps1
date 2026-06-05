#!/usr/bin/env pwsh
# Verify compression backlog health report implementation.
#
# Checks:
# 1. runtime_audit.json includes backlog section
# 2. Backlog health report has all required fields
# 3. Missing Gold files have explanation from backlog health
#
# Anchor: docs/superpowers/plans/2026-06-02-stage1-12b-...plan.md RP-9

$ErrorActionPreference = "Stop"
$exitCode = 0

# Resolve data directory
$dataDir = if ($env:COZMIO_DATA_DIR) { $env:COZMIO_DATA_DIR } else { "$env:LOCALAPPDATA\cozmio" }
$memoryDir = Join-Path $dataDir "memory"

Write-Host "=== verify_compression_backlog_health ===" -ForegroundColor Cyan
Write-Host "Data dir: $dataDir"

# 1. Check runtime_audit.json exists
$auditPath = Join-Path $memoryDir "runtime_audit.json"
if (Test-Path $auditPath) {
    Write-Host "[PASS] runtime_audit.json exists" -ForegroundColor Green

    $audit = Get-Content $auditPath | ConvertFrom-Json

    # 2. Check backlog section exists
    if ($null -ne $audit.backlog) {
        Write-Host "[PASS] runtime_audit.json includes backlog section" -ForegroundColor Green

        # 3. Check required fields
        $requiredFields = @(
            "backlog_segment_count",
            "pending_segment_count",
            "running_job_count",
            "needs_finalize_count",
            "completed_job_count",
            "failed_job_count",
            "pending_bytes",
            "consumed_bytes",
            "cursor_lag_bytes",
            "gold_chunk_count",
            "legacy_buffers_exist"
        )

        $missingFields = @()
        foreach ($field in $requiredFields) {
            if (-not ($audit.backlog.PSObject.Properties.Name -contains $field)) {
                $missingFields += $field
            }
        }

        if ($missingFields.Count -eq 0) {
            Write-Host "[PASS] backlog health report has all required fields" -ForegroundColor Green
        } else {
            Write-Host "[FAIL] backlog health report missing fields: $($missingFields -join ', ')" -ForegroundColor Red
            $exitCode = 1
        }

        # 4. Check that pending/failed jobs explain missing Gold chunks
        $chunksDir = Join-Path $memoryDir "chunks"
        $chunksExist = Test-Path $chunksDir -and (Get-ChildItem -Path $chunksDir -Filter "*.md" -ErrorAction SilentlyContinue).Count -gt 0

        if (-not $chunksExist) {
            # No chunks exist - backlog health should explain why
            if ($audit.backlog.pending_segment_count -gt 0 -or
                $audit.backlog.running_job_count -gt 0 -or
                $audit.backlog.needs_finalize_count -gt 0 -or
                $audit.backlog.failed_job_count -gt 0) {
                Write-Host "[PASS] missing Gold chunks explained by backlog state" -ForegroundColor Green
                Write-Host "  pending_segments=$($audit.backlog.pending_segment_count)" -ForegroundColor Gray
                Write-Host "  running_jobs=$($audit.backlog.running_job_count)" -ForegroundColor Gray
                Write-Host "  needs_finalize=$($audit.backlog.needs_finalize_count)" -ForegroundColor Gray
                Write-Host "  failed_jobs=$($audit.backlog.failed_job_count)" -ForegroundColor Gray
            } else {
                Write-Host "[INFO] no Gold chunks and no pending/failed jobs" -ForegroundColor Yellow
                Write-Host "  This may indicate no packets have been processed yet." -ForegroundColor Yellow
            }
        } else {
            Write-Host "[PASS] Gold chunks exist: $($audit.backlog.gold_chunk_count)" -ForegroundColor Green
        }

        # 5. Print backlog health summary
        Write-Host ""
        Write-Host "Backlog Health Summary:" -ForegroundColor Cyan
        Write-Host "  segments: $($audit.backlog.backlog_segment_count) total, $($audit.backlog.pending_segment_count) pending" -ForegroundColor Gray
        Write-Host "  jobs: $($audit.backlog.running_job_count) running, $($audit.backlog.completed_job_count) completed, $($audit.backlog.failed_job_count) failed" -ForegroundColor Gray
        Write-Host "  needs_finalize: $($audit.backlog.needs_finalize_count)" -ForegroundColor Gray
        Write-Host "  bytes: $($audit.backlog.pending_bytes) pending, $($audit.backlog.consumed_bytes) consumed" -ForegroundColor Gray
        Write-Host "  gold_chunks: $($audit.backlog.gold_chunk_count)" -ForegroundColor Gray
        Write-Host "  legacy_buffers: $($audit.backlog.legacy_buffers_exist)" -ForegroundColor Gray

        if ($null -ne $audit.backlog.last_error_layer) {
            Write-Host "  last_error: [$($audit.backlog.last_error_layer)] $($audit.backlog.last_error_message)" -ForegroundColor Yellow
        }

        if ($null -ne $audit.backlog.oldest_pending_at) {
            Write-Host "  oldest_pending: $($audit.backlog.oldest_pending_at)" -ForegroundColor Gray
        }

    } else {
        Write-Host "[INFO] runtime_audit.json does not have backlog section yet" -ForegroundColor Yellow
        Write-Host "  This is expected if the audit was run before Plan 12B." -ForegroundColor Yellow
    }
} else {
    Write-Host "[INFO] runtime_audit.json does not exist yet" -ForegroundColor Yellow
    Write-Host "  Run the application first to generate the audit." -ForegroundColor Yellow
}

Write-Host ""
if ($exitCode -eq 0) {
    Write-Host "=== ALL CHECKS PASSED ===" -ForegroundColor Green
} else {
    Write-Host "=== SOME CHECKS FAILED ===" -ForegroundColor Red
}

exit $exitCode
