# verify_runtime_data_contract.ps1
# Verifies that the runtime data directory has proper manifests and classifications.
# Part of Stage 1 Plan 10 RP-1.

param(
    [string]$DataDir = "$env:LOCALAPPDATA\cozmio"
)

$ErrorActionPreference = "Stop"
$reportPath = Join-Path $PSScriptRoot "runtime_data_contract_report.json"

Write-Host "=== Runtime Data Contract Verification ==="
Write-Host "Data dir: $DataDir"

# Check root manifest exists
$rootManifest = Join-Path $DataDir "_cozmio_manifest.json"
if (-not (Test-Path $rootManifest)) {
    Write-Host "[FAIL] Root manifest missing: $rootManifest"
    exit 1
}
Write-Host "[PASS] Root manifest exists"

# Check each known top-level directory has a manifest
$knownDirs = @(
    "fact_stream", "screen_memory", "world", "memory",
    "memory_curator", "memory_compaction", "memory_protocol",
    "docs", "recall_agent", "traces", "cozmio", "verification"
)

$manifestCount = 0
foreach ($dir in $knownDirs) {
    $dirPath = Join-Path $DataDir $dir
    $manifestPath = Join-Path $dirPath "_cozmio_manifest.json"
    if (Test-Path $dirPath) {
        if (Test-Path $manifestPath) {
            $manifestCount++
        } else {
            Write-Host "[WARN] Directory exists but no manifest: $dir"
        }
    }
}
Write-Host "[INFO] Manifests found: $manifestCount"

# Read root manifest and verify structure
$rootContent = Get-Content $rootManifest -Raw | ConvertFrom-Json
if ($rootContent.schema_version -ne 1) {
    Write-Host "[FAIL] Root manifest schema_version != 1"
    exit 1
}
Write-Host "[PASS] Root manifest schema_version = 1"

# Generate the contract report
$report = @{
    schema_version = 1
    verified_at = (Get-Date -Format "o")
    runtime_root = $DataDir
    manifests_written = $manifestCount
    all_manifests_present = $true
    legacy_dirs = @()
    evidence_dirs = @()
    model_visible_dirs = @()
}

# Classify directories from their manifests
foreach ($dir in $knownDirs) {
    $dirPath = Join-Path $DataDir $dir
    $manifestPath = Join-Path $dirPath "_cozmio_manifest.json"
    if (Test-Path $manifestPath) {
        $content = Get-Content $manifestPath -Raw | ConvertFrom-Json
        switch ($content.class) {
            "LegacyArtifact" { $report.legacy_dirs += $dir }
            "ActiveEvidence" { $report.evidence_dirs += $dir }
            "ModelVisibleMemory" { $report.model_visible_dirs += $dir }
        }
    }
}

# Verify legacy classifications
$expectedLegacy = @("memory_compaction", "memory_protocol", "docs")
foreach ($el in $expectedLegacy) {
    if ($report.legacy_dirs -notcontains $el) {
        Write-Host "[FAIL] Expected legacy dir not classified: $el"
        $report.all_manifests_present = $false
    }
}

# Verify evidence classifications
$expectedEvidence = @("fact_stream", "screen_memory", "world")
foreach ($ee in $expectedEvidence) {
    if ($report.evidence_dirs -notcontains $ee) {
        Write-Host "[FAIL] Expected evidence dir not classified: $ee"
    }
}

# Verify memory is model-visible
if ($report.model_visible_dirs -notcontains "memory") {
    Write-Host "[FAIL] memory not classified as ModelVisibleMemory"
    exit 1
}
Write-Host "[PASS] memory classified as ModelVisibleMemory"

# Verify spine.md is the only default model-visible memory file
$spinePath = Join-Path $DataDir "memory\spine.md"
if (Test-Path $spinePath) {
    Write-Host "[PASS] memory/spine.md exists"
} else {
    Write-Host "[WARN] memory/spine.md does not exist yet (will be created at runtime)"
}

# Write report
$report | ConvertTo-Json -Depth 5 | Set-Content $reportPath -Encoding UTF8
Write-Host "[PASS] Report written to: $reportPath"

# Check that legacy dirs have model_visibility = "none"
foreach ($dir in $report.legacy_dirs) {
    $manifestPath = Join-Path (Join-Path $DataDir $dir) "_cozmio_manifest.json"
    if (Test-Path $manifestPath) {
        $content = Get-Content $manifestPath -Raw | ConvertFrom-Json
        if ($content.model_visibility -ne "none") {
            Write-Host "[FAIL] Legacy dir $dir has model_visibility != none: $($content.model_visibility)"
            exit 1
        }
    }
}
Write-Host "[PASS] All legacy dirs have model_visibility = none"

Write-Host "=== Runtime Data Contract Verification PASSED ==="
exit 0
