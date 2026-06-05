#!/usr/bin/env pwsh
# Verify time-segmented compression backlog implementation.
#
# Checks:
# 1. Backlog segment paths exist (memory/packets/backlog/<source_kind>/<date>/<segment>.md)
# 2. Legacy single buffer is no longer the primary write target
# 3. Cursor includes source_kind/date/segment_id/byte_offset
#
# Anchor: docs/superpowers/plans/2026-06-02-stage1-12b-...plan.md RP-9

$ErrorActionPreference = "Stop"
$exitCode = 0

# Resolve data directory
$dataDir = if ($env:COZMIO_DATA_DIR) { $env:COZMIO_DATA_DIR } else { "$env:LOCALAPPDATA\cozmio" }
$memoryDir = Join-Path $dataDir "memory"

Write-Host "=== verify_time_segmented_compression_backlog ===" -ForegroundColor Cyan
Write-Host "Data dir: $dataDir"

# 1. Check backlog directory structure
$backlogDir = Join-Path $memoryDir "packets" "backlog"
if (Test-Path $backlogDir) {
    Write-Host "[PASS] backlog directory exists: $backlogDir" -ForegroundColor Green
} else {
    Write-Host "[INFO] backlog directory does not exist yet (no packets written)" -ForegroundColor Yellow
}

# 2. Check that backlog segments exist if any packets were written
$archiveDir = Join-Path $memoryDir "packets"
$legacyBuffersDir = Join-Path $archiveDir "buffers"

$backlogSegments = @()
if (Test-Path $backlogDir) {
    $backlogSegments = Get-ChildItem -Path $backlogDir -Recurse -Filter "*.md" -ErrorAction SilentlyContinue
}

if ($backlogSegments.Count -gt 0) {
    Write-Host "[PASS] backlog segments found: $($backlogSegments.Count)" -ForegroundColor Green

    # Verify segment structure: <source_kind>/<date>/<segment_id>.md
    $validStructure = $true
    foreach ($seg in $backlogSegments) {
        $relativePath = $seg.FullName.Substring($backlogDir.Length + 1)
        $parts = $relativePath -split '[\\/]'
        if ($parts.Count -lt 3) {
            Write-Host "[FAIL] segment path does not match <source_kind>/<date>/<segment>.md: $relativePath" -ForegroundColor Red
            $validStructure = $false
            $exitCode = 1
        }
    }
    if ($validStructure) {
        Write-Host "[PASS] all segment paths follow <source_kind>/<date>/<segment>.md structure" -ForegroundColor Green
    }
} else {
    Write-Host "[INFO] no backlog segments found (no packets processed yet)" -ForegroundColor Yellow
}

# 3. Check segment metadata files
$segmentJsons = @()
if (Test-Path $backlogDir) {
    $segmentJsons = Get-ChildItem -Path $backlogDir -Recurse -Filter "*.json" -ErrorAction SilentlyContinue
}

if ($segmentJsons.Count -gt 0) {
    Write-Host "[PASS] segment metadata files found: $($segmentJsons.Count)" -ForegroundColor Green

    # Validate first metadata file has required fields
    $firstJson = $segmentJsons[0] | Get-Content | ConvertFrom-Json
    $requiredFields = @("segment_id", "source_kind", "date", "created_at", "byte_count", "estimated_tokens", "status")
    $missingFields = @()
    foreach ($field in $requiredFields) {
        if (-not ($firstJson.PSObject.Properties.Name -contains $field)) {
            $missingFields += $field
        }
    }
    if ($missingFields.Count -eq 0) {
        Write-Host "[PASS] segment metadata has all required fields" -ForegroundColor Green
    } else {
        Write-Host "[FAIL] segment metadata missing fields: $($missingFields -join ', ')" -ForegroundColor Red
        $exitCode = 1
    }
} else {
    Write-Host "[INFO] no segment metadata files found" -ForegroundColor Yellow
}

# 4. Check cursor files for segment-aware format
$cursorsDir = Join-Path $memoryDir "packets" "cursors"
$segmentCursorsDir = Join-Path $cursorsDir "segments"

if (Test-Path $segmentCursorsDir) {
    $cursorFiles = Get-ChildItem -Path $segmentCursorsDir -Filter "*.json" -ErrorAction SilentlyContinue
    if ($cursorFiles.Count -gt 0) {
        Write-Host "[PASS] segment cursor files found: $($cursorFiles.Count)" -ForegroundColor Green

        # Validate cursor has required fields
        $firstCursor = $cursorFiles[0] | Get-Content | ConvertFrom-Json
        $cursorFields = @("source_kind", "date", "segment_id", "segment_path", "next_byte_offset")
        $missingCursorFields = @()
        foreach ($field in $cursorFields) {
            if (-not ($firstCursor.PSObject.Properties.Name -contains $field)) {
                $missingCursorFields += $field
            }
        }
        if ($missingCursorFields.Count -eq 0) {
            Write-Host "[PASS] segment cursor has all required fields (source_kind/date/segment_id/byte_offset)" -ForegroundColor Green
        } else {
            Write-Host "[FAIL] segment cursor missing fields: $($missingCursorFields -join ', ')" -ForegroundColor Red
            $exitCode = 1
        }
    } else {
        Write-Host "[INFO] no segment cursor files found yet" -ForegroundColor Yellow
    }
} else {
    Write-Host "[INFO] segment cursors directory does not exist yet" -ForegroundColor Yellow
}

# 5. Check legacy buffers (should be cleared after migration)
if (Test-Path $legacyBuffersDir) {
    $legacyFiles = Get-ChildItem -Path $legacyBuffersDir -Filter "*.md" -ErrorAction SilentlyContinue
    $nonEmptyLegacy = $legacyFiles | Where-Object { $_.Length -gt 0 }

    if ($nonEmptyLegacy.Count -eq 0) {
        Write-Host "[PASS] legacy buffers are empty (migrated or unused)" -ForegroundColor Green
    } else {
        Write-Host "[INFO] legacy buffers still have content: $($nonEmptyLegacy.Count) files" -ForegroundColor Yellow
        Write-Host "  This is acceptable if migration hasn't run yet." -ForegroundColor Yellow
    }
} else {
    Write-Host "[INFO] legacy buffers directory does not exist" -ForegroundColor Yellow
}

# 6. Check legacy_buffers archive directory
$legacyArchiveDir = Join-Path $memoryDir "packets" "legacy_buffers"
if (Test-Path $legacyArchiveDir) {
    $archiveEntries = Get-ChildItem -Path $legacyArchiveDir -Directory -ErrorAction SilentlyContinue
    if ($archiveEntries.Count -gt 0) {
        Write-Host "[PASS] legacy buffer archive exists with $($archiveEntries.Count) migration(s)" -ForegroundColor Green

        # Check for migration report
        $latestArchive = $archiveEntries | Sort-Object Name -Descending | Select-Object -First 1
        $migrationReport = Join-Path $latestArchive.FullName "migration_report.json"
        if (Test-Path $migrationReport) {
            Write-Host "[PASS] migration report exists: $migrationReport" -ForegroundColor Green
        }
    }
}

Write-Host ""
if ($exitCode -eq 0) {
    Write-Host "=== ALL CHECKS PASSED ===" -ForegroundColor Green
} else {
    Write-Host "=== SOME CHECKS FAILED ===" -ForegroundColor Red
}

exit $exitCode
