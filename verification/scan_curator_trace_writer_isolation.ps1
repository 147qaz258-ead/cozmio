# RP-13 CI scan: enforce trace isolation rule (spec §0, §11.3).
# memory_curator/* production code MUST NOT import or use crate::recall_agent::
# trace::TraceWriter. Test blocks (#[cfg(test)] mod ... { ... }) are exempt.
#
# Trace is Recall's append-only fact stream; Curator may only READ it (via
# TraceEventOwned + read_trace_file). Writing trace from Curator would
# corrupt the audit trail.
#
# Usage:
#   pwsh -ExecutionPolicy Bypass -File verification/scan_curator_trace_writer_isolation.ps1

param(
    [string]$RepoRoot = (Join-Path $PSScriptRoot "..")
)

$ErrorActionPreference = "Stop"

$curatorDir = Join-Path $RepoRoot "cozmio\src-tauri\src\memory_curator"

if (-not (Test-Path -LiteralPath $curatorDir)) {
    Write-Host "[scan_curator_trace_writer_isolation] memory_curator dir not found: $curatorDir"
    exit 1
}

Write-Host "[scan_curator_trace_writer_isolation] scanning: $curatorDir"

# Strip all #[cfg(test)]\s*mod\s+\w+\s*\{...\} blocks from a source string,
# matching nested braces. Returns the source with test blocks removed.
function Remove-TestBlocks {
    param([string]$Source)

    if (-not $Source) { return "" }

    $result = New-Object System.Text.StringBuilder
    $len = $Source.Length
    $i = 0
    $cfgPattern = '#\[cfg\(test\)\]\s*mod\s+\w+\s*\{'
    $cfgRegex = New-Object System.Text.RegularExpressions.Regex($cfgPattern)

    while ($i -lt $len) {
        $m = $cfgRegex.Match($Source, $i)
        if (-not $m.Success) {
            [void]$result.Append($Source.Substring($i))
            break
        }
        # Append everything before the match
        [void]$result.Append($Source.Substring($i, $m.Index - $i))
        # Walk braces to find matching close
        $depth = 1
        $j = $m.Index + $m.Length
        while ($j -lt $len -and $depth -gt 0) {
            $ch = $Source[$j]
            if ($ch -eq '{') { $depth++ }
            elseif ($ch -eq '}') { $depth-- }
            $j++
        }
        # Resume after the closing brace
        $i = $j
    }
    return $result.ToString()
}

$rsFiles = Get-ChildItem -LiteralPath $curatorDir -Recurse -Filter "*.rs" -File

$violations = @()
foreach ($f in $rsFiles) {
    $text = Get-Content -LiteralPath $f.FullName -Raw -ErrorAction SilentlyContinue
    if (-not $text) { continue }
    $stripped = Remove-TestBlocks -Source $text
    if ($stripped -match 'TraceWriter') {
        $rel = $f.FullName.Substring($curatorDir.Length).TrimStart('\','/')
        $violations += $rel
    }
}

Write-Host "[scan_curator_trace_writer_isolation] scanned $($rsFiles.Count) curator rs file(s)"

if ($violations.Count -gt 0) {
    Write-Host "[scan_curator_trace_writer_isolation] FAIL: TraceWriter reference found in production code of:"
    foreach ($v in $violations) {
        Write-Host "  - $v"
    }
    Write-Host ""
    Write-Host "Curator must only READ traces (TraceEventOwned + read_trace_file)."
    Write-Host "Writing trace from Curator violates spec §0 (trace is append-only)."
    exit 1
}

Write-Host "[scan_curator_trace_writer_isolation] PASS: no TraceWriter import/use in curator production code"
exit 0
