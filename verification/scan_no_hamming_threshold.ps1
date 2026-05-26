# Scan for re-introduction of the OCR hamming-distance threshold.
#
# Spec: docs/superpowers/specs/2026-05-26-mainline-wiring-fixes-design.md §3.3 (WIRE-03)
# Plan: docs/superpowers/plans/2026-05-26-mainline-wiring-fixes-plan.md RP-2
#
# Rule (Bronze §2 / mainline-wiring-fixes-design §3.3): code is not allowed
# to filter facts. dHash strict equality is OK; any threshold ε > 0 is a
# semantic call and must live at the model layer, not the OCR runner.
#
# This scan fails if any non-comment Rust source under cozmio/src-tauri/
# contains the deleted constant or a hamming-distance threshold pattern.

$ErrorActionPreference = 'Stop'

$root = Join-Path $PSScriptRoot ".." | Resolve-Path
$searchRoot = Join-Path $root "cozmio/src-tauri/src"
if (-not (Test-Path $searchRoot)) {
    Write-Error "FAIL: searchRoot not found: $searchRoot"
    exit 2
}

# Forbidden literal patterns. We do NOT match comments / spec docs.
$patterns = @(
    'CHANGE_DETECT_MAX_HAMMING',
    'hamming.*<=\s*\d',
    'hamming.*threshold'
)

$violations = @()
foreach ($p in $patterns) {
    $hits = Select-String -Path "$searchRoot/**/*.rs" -Pattern $p -AllMatches |
            Where-Object {
                # Skip pure-comment lines so doc-comments referencing WIRE-03 are OK.
                $_.Line -notmatch '^\s*//' -and $_.Line -notmatch '^\s*///'
            }
    foreach ($h in $hits) {
        $violations += "$($h.Path):$($h.LineNumber): $($h.Line.Trim())"
    }
}

if ($violations.Count -gt 0) {
    Write-Output "FAIL: hamming-distance threshold re-introduced:"
    $violations | ForEach-Object { Write-Output "  $_" }
    exit 1
}

Write-Output "PASS: no hamming-distance threshold detected under $searchRoot"
exit 0
