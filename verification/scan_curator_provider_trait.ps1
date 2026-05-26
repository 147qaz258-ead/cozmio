# Curator must hold provider only as `Arc<dyn ChatProvider>`.
#
# Spec: docs/superpowers/specs/2026-05-26-mainline-wiring-fixes-design.md §3.2 (WIRE-02)
# Plan: docs/superpowers/plans/2026-05-26-mainline-wiring-fixes-plan.md RP-4
#
# Why: hard-coding `Arc<OllamaChatProvider>` in curator binds it to a single
# transport. When the user switches `provider_type` to "openai_compatible",
# curator silently keeps hitting localhost:11434 every 5 minutes and the
# ledger / consumption.jsonl never grows. mainline-wiring-anchor §3.1
# logged this as WIRE-02. The fix is for curator code (production, not
# test) to talk only through the `ChatProvider` trait.
#
# This scan fails if any non-test, non-comment Rust file under
# cozmio/src-tauri/src/memory_curator/ contains:
#   - `Arc<OllamaChatProvider>` field or argument type
#   - `OllamaChatProvider::new` or `::new_with_source` construction

$ErrorActionPreference = 'Stop'

$root = Join-Path $PSScriptRoot ".." | Resolve-Path
$searchRoot = Join-Path $root "cozmio/src-tauri/src/memory_curator"
if (-not (Test-Path $searchRoot)) {
    Write-Error "FAIL: searchRoot not found: $searchRoot"
    exit 2
}

$patterns = @(
    'Arc<OllamaChatProvider>',
    'OllamaChatProvider::new'
)

# Walk through .rs files. For each match, check the line is not in a
# `#[cfg(test)]` module nor a comment. The scan uses a simple in-file
# state machine: count `#[cfg(test)]` / `mod tests` blocks via brace depth.
$violations = @()

Get-ChildItem -Path $searchRoot -Filter "*.rs" -Recurse | ForEach-Object {
    $file = $_.FullName
    $lines = Get-Content -Path $file -Encoding UTF8
    $inTestMod = $false
    $testBraceDepth = 0
    $globalBraceDepth = 0

    for ($i = 0; $i -lt $lines.Count; $i++) {
        $line = $lines[$i]

        # Track entering #[cfg(test)] mod tests { ... }
        if (-not $inTestMod) {
            if ($line -match '#\[cfg\(test\)\]' -or $line -match '^\s*#\[cfg\(test\)\]\s*$') {
                # next non-empty `mod ... {` belongs to test
                $inTestMod = $true
                $testBraceDepth = 0
            }
        }
        if ($inTestMod) {
            $testBraceDepth += ([regex]::Matches($line, '\{')).Count
            $testBraceDepth -= ([regex]::Matches($line, '\}')).Count
            if ($testBraceDepth -le 0 -and ($line -match '\}')) {
                $inTestMod = $false
                $testBraceDepth = 0
            }
        }

        if ($inTestMod) { continue }
        if ($line -match '^\s*//') { continue }
        if ($line -match '^\s*///') { continue }

        foreach ($p in $patterns) {
            if ($line -match $p) {
                $violations += "$file`:$($i + 1): $($line.Trim())"
            }
        }
    }
}

if ($violations.Count -gt 0) {
    Write-Output "FAIL: curator must use Arc<dyn ChatProvider>; found:"
    $violations | ForEach-Object { Write-Output "  $_" }
    exit 1
}

Write-Output "PASS: memory_curator production code holds provider only as Arc<dyn ChatProvider>"
exit 0
