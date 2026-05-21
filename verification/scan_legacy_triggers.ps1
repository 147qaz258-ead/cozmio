# RP-13 CI scan: detect legacy memory-trigger symbols that should be removed
# by RP-12 (spec §9.2, §15.3).
#
# Banned symbols (must NOT appear in non-test source after RP-12):
#   - schedule_consolidation_after_event
#   - schedule_idle_consolidation_if_due
#   - schedule_runtime_compaction_if_due
#   - execute_pending_memory_compaction
#   - auto_remember_model_output
#
# Banned macros on memory_consolidation public fns:
#   - #[tauri::command] inside memory_consolidation/mod.rs
#
# Until RP-12 lands, this script reports violations and exits 1. After RP-12,
# the script should pass cleanly.
#
# Usage:
#   pwsh -ExecutionPolicy Bypass -File verification/scan_legacy_triggers.ps1

param(
    [string]$RepoRoot = (Join-Path $PSScriptRoot "..")
)

$ErrorActionPreference = "Stop"
$srcRoot = Join-Path $RepoRoot "cozmio\src-tauri\src"

if (-not (Test-Path -LiteralPath $srcRoot)) {
    Write-Host "[scan_legacy_triggers] src root not found: $srcRoot"
    exit 1
}

# Canonicalize so Substring math against $f.FullName is reliable
$srcRoot = (Resolve-Path -LiteralPath $srcRoot).ProviderPath

Write-Host "[scan_legacy_triggers] src root: $srcRoot"

$banned = @(
    "schedule_consolidation_after_event",
    "schedule_idle_consolidation_if_due",
    "schedule_runtime_compaction_if_due",
    "execute_pending_memory_compaction",
    "auto_remember_model_output"
)

$rsFiles = Get-ChildItem -LiteralPath $srcRoot -Recurse -Filter "*.rs" -File

$violations = @()
foreach ($f in $rsFiles) {
    # Skip the soon-to-be-archived memory_consolidation/* function bodies
    # themselves — they may still define these fns (RP-12 doesn't delete
    # the bodies, only the call sites + the Tauri command annotations).
    # But we DO want to flag any call sites OUTSIDE memory_consolidation.
    $rel = $f.FullName.Substring($srcRoot.Length).TrimStart('\','/')
    $isLegacyModule = $rel -like "memory_consolidation*" -or $rel -eq "memory_compaction.rs"

    $text = Get-Content -LiteralPath $f.FullName -Raw -ErrorAction SilentlyContinue
    if (-not $text) { continue }

    foreach ($sym in $banned) {
        if ($text -match [regex]::Escape($sym)) {
            if ($isLegacyModule) {
                # Only ban fn calls in the legacy module if they reference
                # OTHER legacy modules (cross-leak) — definitions are allowed.
                # Simplification: skip legacy module for now; let the call-site
                # rule do the work.
                continue
            }
            $violations += [PSCustomObject]@{
                File   = $rel
                Symbol = $sym
            }
        }
    }
}

# Separately: scan memory_consolidation/mod.rs for #[tauri::command]
$modRs = Join-Path $srcRoot "memory_consolidation\mod.rs"
$tauriCmdMatches = @()
if (Test-Path -LiteralPath $modRs) {
    $modText = Get-Content -LiteralPath $modRs -Raw
    if ($modText) {
        $tauriCmdMatches = [regex]::Matches($modText, '#\[tauri::command\]')
    }
}

Write-Host "[scan_legacy_triggers] scanned $($rsFiles.Count) rs file(s)"
Write-Host "[scan_legacy_triggers] memory_consolidation/mod.rs has $($tauriCmdMatches.Count) #[tauri::command] annotation(s)"

$fail = $false
if ($violations.Count -gt 0) {
    $fail = $true
    Write-Host "[scan_legacy_triggers] FAIL: $($violations.Count) legacy-symbol call site(s) found outside legacy modules:"
    $violations | Format-Table -AutoSize | Out-String | Write-Host
}
if ($tauriCmdMatches.Count -gt 0) {
    $fail = $true
    Write-Host "[scan_legacy_triggers] FAIL: memory_consolidation/mod.rs still has $($tauriCmdMatches.Count) #[tauri::command] annotation(s) (expected: 0 after RP-12)"
}

if ($fail) {
    Write-Host ""
    Write-Host "Fix by running RP-12 (legacy retirement): see"
    Write-Host "  docs/superpowers/plans/2026-05-22-memory-curator-implementation-plan.md (RP-12 section)"
    exit 1
}

Write-Host "[scan_legacy_triggers] PASS: no legacy trigger calls and no leftover Tauri commands"
exit 0
