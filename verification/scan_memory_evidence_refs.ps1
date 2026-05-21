# RP-13 CI scan: enforce evidence_ref hard rule (spec §0, §4.2).
# Every md file under <data_local_dir>/cozmio/memory/ must contain at least
# one [frame_id:<ULID>] or [segment_id:<ULID>] token. Fails (exit 1) on
# any violation.
#
# Usage:
#   pwsh -ExecutionPolicy Bypass -File verification/scan_memory_evidence_refs.ps1
#   pwsh ... -MemoryRoot "C:\path\to\memory"   # optional override

param(
    [string]$MemoryRoot = $null
)

$ErrorActionPreference = "Stop"

function Get-DefaultMemoryRoot {
    $local = $env:LOCALAPPDATA
    if (-not $local) {
        Write-Host "[scan_memory_evidence_refs] LOCALAPPDATA not set; falling back to TEMP."
        $local = $env:TEMP
    }
    return Join-Path (Join-Path $local "cozmio") "memory"
}

if (-not $MemoryRoot) {
    $MemoryRoot = Get-DefaultMemoryRoot
}

Write-Host "[scan_memory_evidence_refs] root: $MemoryRoot"

if (-not (Test-Path -LiteralPath $MemoryRoot)) {
    Write-Host "[scan_memory_evidence_refs] memory root does not exist; skipping (no curator runs yet)"
    exit 0
}

$mdFiles = Get-ChildItem -LiteralPath $MemoryRoot -Recurse -Filter "*.md" -File -ErrorAction SilentlyContinue
if (-not $mdFiles -or $mdFiles.Count -eq 0) {
    Write-Host "[scan_memory_evidence_refs] no md files found; OK"
    exit 0
}

$pattern = '\[(?:frame_id|segment_id):[A-Z0-9]{8,}\]'
$violations = @()

foreach ($f in $mdFiles) {
    $text = Get-Content -LiteralPath $f.FullName -Raw -ErrorAction SilentlyContinue
    if (-not $text) { $text = "" }
    if ($text -notmatch $pattern) {
        $violations += $f.FullName
    }
}

Write-Host "[scan_memory_evidence_refs] scanned $($mdFiles.Count) file(s)"

if ($violations.Count -gt 0) {
    Write-Host "[scan_memory_evidence_refs] FAIL: $($violations.Count) file(s) missing evidence_ref:"
    foreach ($v in $violations) {
        Write-Host "  - $v"
    }
    exit 1
}

Write-Host "[scan_memory_evidence_refs] PASS: all $($mdFiles.Count) md files contain at least one evidence_ref"
exit 0
