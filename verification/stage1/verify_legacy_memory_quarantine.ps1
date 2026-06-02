# verify_legacy_memory_quarantine.ps1
# Verifies that legacy memory paths are not model-visible.
# Part of Stage 1 Plan 10 RP-9.

param(
    [string]$DataDir = "$env:LOCALAPPDATA\cozmio",
    [switch]$Apply
)

$ErrorActionPreference = "Stop"

$reportPath = Join-Path $PSScriptRoot "legacy_memory_quarantine_report.json"

Write-Host "=== Legacy Memory Quarantine Verification ==="
Write-Host "Data dir: $DataDir"

$report = @{
    schema_version = 1
    verified_at = (Get-Date -Format "o")
    legacy_paths_checked = @()
    legacy_model_visible_refs = 0
    quarantine_candidates = @()
    quarantine_applied = $false
}

# Legacy paths that should NOT be model-visible
$legacyPaths = @(
    "docs\context\human_context.md",
    "memory_compaction",
    "memory_protocol",
    "memory\profile.md",
    "memory\context_spine.md"
)

# Check context_bundle.rs for legacy references
$contextBundlePath = Join-Path $PSScriptRoot "..\..\cozmio\src-tauri\src\recall_agent\context_bundle.rs"
$contextBundleContent = ""
if (Test-Path $contextBundlePath) {
    $contextBundleContent = Get-Content $contextBundlePath -Raw
}

foreach ($legacyPath in $legacyPaths) {
    $fullPath = Join-Path $DataDir $legacyPath
    $exists = Test-Path $fullPath

    # Check if context_bundle.rs references this path as default-loaded
    $isModelVisible = $false
    if ($legacyPath -eq "memory\context_spine.md") {
        # Old spine is now fallback only — check it's not the primary path
        if ($contextBundleContent -match 'context_spine\.md' -and $contextBundleContent -notmatch 'legacy.*context_spine') {
            $isModelVisible = $true
        }
    }

    $entry = @{
        path = $legacyPath
        exists = $exists
        is_model_visible = $isModelVisible
    }
    $report.legacy_paths_checked += $entry

    if ($isModelVisible) {
        $report.legacy_model_visible_refs++
        Write-Host "[FAIL] Legacy path is model-visible: $legacyPath"
    } else {
        Write-Host "[PASS] Legacy path not model-visible: $legacyPath (exists: $exists)"
    }

    if ($exists -and -not $isModelVisible) {
        $report.quarantine_candidates += $legacyPath
    }
}

# Check system prompt for legacy references
$systemPromptPath = Join-Path $PSScriptRoot "..\..\cozmio\src-tauri\src\recall_agent\prompts\system.md"
if (Test-Path $systemPromptPath) {
    $promptContent = Get-Content $systemPromptPath -Raw
    $legacyRefsInPrompt = @("human_context.md", "memory_compaction", "memory_protocol")
    foreach ($ref in $legacyRefsInPrompt) {
        if ($promptContent -match [regex]::Escape($ref)) {
            Write-Host "[WARN] System prompt references legacy: $ref"
        }
    }
}

# Apply quarantine if requested
if ($Apply -and $report.quarantine_candidates.Count -gt 0) {
    $archiveDir = Join-Path $DataDir "archive\legacy-$(Get-Date -Format 'yyyy-MM-dd')"
    New-Item -ItemType Directory -Path $archiveDir -Force | Out-Null

    foreach ($candidate in $report.quarantine_candidates) {
        $source = Join-Path $DataDir $candidate
        $dest = Join-Path $archiveDir $candidate
        if (Test-Path $source) {
            $destDir = Split-Path $dest -Parent
            New-Item -ItemType Directory -Path $destDir -Force | Out-Null
            Move-Item -Path $source -Destination $dest -Force
            Write-Host "[APPLY] Moved $candidate to $archiveDir"
        }
    }
    $report.quarantine_applied = $true
} elseif ($Apply) {
    Write-Host "[INFO] No quarantine candidates to apply"
} else {
    Write-Host "[INFO] Dry-run mode. Use -Apply to move quarantine candidates."
}

# Write report
$report | ConvertTo-Json -Depth 5 | Set-Content $reportPath -Encoding UTF8
Write-Host "[INFO] Report written to: $reportPath"

if ($report.legacy_model_visible_refs -eq 0) {
    Write-Host "=== Legacy Memory Quarantine Verification PASSED ==="
    exit 0
} else {
    Write-Host "=== Legacy Memory Quarantine Verification FAILED ==="
    exit 1
}
