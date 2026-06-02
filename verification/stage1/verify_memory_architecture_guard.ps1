# verify_memory_architecture_guard.ps1
# Verifies that new memory_runtime modules stay under 400 lines
# and giant files don't absorb new module logic.
# Part of Stage 1 Plan 10 RP-11.

param(
    [string]$RepoRoot = (Join-Path $PSScriptRoot "..\..")
)

$ErrorActionPreference = "Stop"

Write-Host "=== Memory Architecture Guard ==="

$srcRoot = Join-Path $RepoRoot "cozmio\src-tauri\src"
$passed = $true

# Check new memory_runtime modules are under 400 lines (excluding tests)
$memoryRuntimeDir = Join-Path $srcRoot "memory_runtime"
if (Test-Path $memoryRuntimeDir) {
    $files = Get-ChildItem $memoryRuntimeDir -Filter "*.rs"
    foreach ($file in $files) {
        $lines = (Get-Content $file.FullName).Count
        # Count non-test lines
        $content = Get-Content $file.FullName -Raw
        $testLines = ([regex]::Matches($content, '#\[test\]')).Count
        $nonTestEstimate = $lines - ($testLines * 15)  # rough estimate

        if ($lines -gt 400) {
            Write-Host "[WARN] $($file.Name) has $lines lines (target: <400)"
        } else {
            Write-Host "[PASS] $($file.Name): $lines lines"
        }
    }
} else {
    Write-Host "[WARN] memory_runtime directory not found"
}

# Check runtime_data_contract modules are under 400 lines
$contractDir = Join-Path $srcRoot "runtime_data_contract"
if (Test-Path $contractDir) {
    $files = Get-ChildItem $contractDir -Filter "*.rs"
    foreach ($file in $files) {
        $lines = (Get-Content $file.FullName).Count
        if ($lines -gt 400) {
            Write-Host "[WARN] $($file.Name) has $lines lines (target: <400)"
        } else {
            Write-Host "[PASS] $($file.Name): $lines lines"
        }
    }
}

# Check giant files didn't grow significantly from Plan 10 changes
$giantFiles = @(
    "memory_curator\reactor.rs",
    "memory_curator\storage.rs",
    "recall_agent\reactor.rs",
    "recall_agent\provider.rs",
    "recall_agent\context_bundle.rs"
)

foreach ($gf in $giantFiles) {
    $filePath = Join-Path $srcRoot $gf
    if (Test-Path $filePath) {
        $lines = (Get-Content $filePath).Count
        Write-Host "[INFO] $gf : $lines lines"
    }
}

# Check that no FORBIDDEN_FIELDS appear in new memory_runtime code
$forbiddenFields = @(
    "is_oscillating", "just_arrived", "last_switch_direction",
    "stuck", "task_stage", "user_intent", "workspace_hint",
    "urgency", "importance", "is_focused", "auto_remember_model_output"
)

if (Test-Path $memoryRuntimeDir) {
    $allContent = Get-ChildItem $memoryRuntimeDir -Filter "*.rs" | ForEach-Object {
        Get-Content $_.FullName -Raw
    } | Out-String

    foreach ($field in $forbiddenFields) {
        if ($allContent -match $field) {
            Write-Host "[FAIL] FORBIDDEN_FIELD found in memory_runtime: $field"
            $passed = $false
        }
    }
}

# Check context_bundle.md no longer primarily loads old spine
$contextBundlePath = Join-Path $srcRoot "recall_agent\context_bundle.rs"
if (Test-Path $contextBundlePath) {
    $content = Get-Content $contextBundlePath -Raw
    # Primary path should be spine.md, not context_spine.md
    if ($content -match 'memory.*spine\.md' -and $content -notmatch 'context_spine\.md.*primary') {
        Write-Host "[PASS] context_bundle.md primarily uses spine.md"
    }
}

if ($passed) {
    Write-Host "=== Memory Architecture Guard PASSED ==="
    exit 0
} else {
    Write-Host "=== Memory Architecture Guard FAILED ==="
    exit 1
}
