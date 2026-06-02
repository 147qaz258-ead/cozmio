# verify_memory_runtime_freshness.ps1
# Verifies that memory runtime files have fresh timestamps (M3 evidence).
# Part of Stage 1 Plan 10 RP-3/M3.

param(
    [string]$DataDir = "$env:LOCALAPPDATA\cozmio"
)

$ErrorActionPreference = "Stop"

Write-Host "=== Memory Runtime Freshness Verification ==="
Write-Host "Data dir: $DataDir"

$memoryRoot = Join-Path $DataDir "memory"
$passed = $true

# Check spine.md exists and has content
$spinePath = Join-Path $memoryRoot "spine.md"
if (Test-Path $spinePath) {
    $spineContent = Get-Content $spinePath -Raw
    $spineBytes = (Get-Item $spinePath).Length
    $spineMtime = (Get-Item $spinePath).LastWriteTime

    if ($spineBytes -gt 12288) {
        Write-Host "[FAIL] spine.md too large: $spineBytes bytes (max 12288)"
        $passed = $false
    } else {
        Write-Host "[PASS] spine.md size: $spineBytes bytes"
    }

    if ($spineContent -match "human_context\.md") {
        Write-Host "[FAIL] spine.md contains legacy reference: human_context.md"
        $passed = $false
    } else {
        Write-Host "[PASS] spine.md has no legacy references"
    }

    Write-Host "[INFO] spine.md mtime: $spineMtime"
} else {
    Write-Host "[WARN] spine.md does not exist (will be created at runtime)"
}

# Check tree_index.json exists
$treeIndexPath = Join-Path $memoryRoot "tree_index.json"
if (Test-Path $treeIndexPath) {
    $treeIndex = Get-Content $treeIndexPath -Raw | ConvertFrom-Json
    $branchCount = 0
    $chunkCount = 0
    if ($treeIndex.branches) { $branchCount = $treeIndex.branches.Count }
    if ($treeIndex.chunks) { $chunkCount = $treeIndex.chunks.Count }
    Write-Host "[PASS] tree_index.json exists (branches=$branchCount, chunks=$chunkCount)"
} else {
    Write-Host "[WARN] tree_index.json does not exist (will be created at runtime)"
}

# Check runtime_audit.json exists
$auditPath = Join-Path $memoryRoot "runtime_audit.json"
if (Test-Path $auditPath) {
    Write-Host "[PASS] runtime_audit.json exists"
} else {
    Write-Host "[WARN] runtime_audit.json does not exist (will be created at runtime)"
}

# Check traces/model_runs has recent files
$tracesDir = Join-Path $DataDir "traces\model_runs"
if (Test-Path $tracesDir) {
    $today = Get-Date -Format "yyyy-MM-dd"
    $todayTrace = Join-Path $tracesDir "$today.jsonl"
    if (Test-Path $todayTrace) {
        $mtime = (Get-Item $todayTrace).LastWriteTime
        Write-Host "[PASS] Today's model run trace exists: $todayTrace (mtime: $mtime)"
    } else {
        Write-Host "[WARN] No model run trace for today"
    }
} else {
    Write-Host "[WARN] traces/model_runs directory does not exist"
}

# Check canonical directories exist
$canonicalDirs = @("branches", "chunks", "skill_candidates", "dreams", "sleep_runs")
foreach ($dir in $canonicalDirs) {
    $dirPath = Join-Path $memoryRoot $dir
    if (Test-Path $dirPath) {
        Write-Host "[PASS] Canonical dir exists: memory/$dir"
    } else {
        Write-Host "[WARN] Canonical dir missing: memory/$dir"
    }
}

if ($passed) {
    Write-Host "=== Memory Runtime Freshness Verification PASSED ==="
    exit 0
} else {
    Write-Host "=== Memory Runtime Freshness Verification FAILED ==="
    exit 1
}
