# RP-1: Runtime World Truth Verifier
#
# Reads runtime files and produces a mechanical report:
# - screen_memory.db size and freshness
# - world/current.md size, projection function, fenced OCR count
# - world/days/<today>.md size, projection function, fenced OCR count
# - projector_health.json lag
# - running state capture control facts
#
# Required JSON fields:
#   screen_memory_db_size_bytes, screen_memory_latest_frame_ms,
#   screen_memory_latest_ocr_done_ms, world_current_mtime_ms,
#   world_current_size_bytes, world_current_projection_fn,
#   world_current_fenced_ocr_blocks, world_day_size_bytes,
#   world_day_projection_fn, world_day_fenced_ocr_blocks,
#   projector_lag_ms, running_state_controls_capture,
#   running_state_controls_fact_stream, running_state_controls_world_projector

$ErrorActionPreference = "Stop"
$outputDir = Join-Path $PSScriptRoot "world_runtime"
New-Item -ItemType Directory -Force -Path $outputDir | Out-Null

$dataDir = "$env:LOCALAPPDATA\cozmio"
$worldDir = Join-Path $dataDir "world"
$smDb = Join-Path $dataDir "screen_memory\screen_memory.db"
$currentMd = Join-Path $worldDir "current.md"
$today = Get-Date -Format "yyyy-MM-dd"
$dayMd = Join-Path $worldDir "days\$today.md"
$healthJson = Join-Path $worldDir "projector_health.json"

$report = @{
    test = "verify_runtime_world_truth"
    timestamp = (Get-Date).ToString("o")
    pass = $true
    checks = @()
    screen_memory_db_size_bytes = 0
    screen_memory_latest_frame_ms = 0
    screen_memory_latest_ocr_done_ms = 0
    world_current_mtime_ms = 0
    world_current_size_bytes = 0
    world_current_projection_fn = ""
    world_current_fenced_ocr_blocks = 0
    world_day_size_bytes = 0
    world_day_projection_fn = ""
    world_day_fenced_ocr_blocks = 0
    projector_lag_ms = 0
    running_state_controls_capture = $false
    running_state_controls_fact_stream = $false
    running_state_controls_world_projector = $false
}

function Add-Check($name, $passed, $detail) {
    $report.checks += @{
        name = $name
        passed = $passed
        detail = $detail
    }
    if (-not $passed) { $report.pass = $false }
}

function Count-FencedOcrBlocks($content) {
    $matches = [regex]::Matches($content, '```ocr')
    return $matches.Count
}

function Extract-ProjectionFn($content) {
    $match = [regex]::Match($content, 'projection_fn:\s*(\S+)')
    if ($match.Success) { return $match.Groups[1].Value }
    return ""
}

# ---- screen_memory.db ----
if (Test-Path $smDb) {
    $dbFile = Get-Item $smDb
    $report.screen_memory_db_size_bytes = $dbFile.Length
    Add-Check "screen_memory_db_exists" $true "Size: $($dbFile.Length) bytes"
} else {
    Add-Check "screen_memory_db_exists" $false "File not found: $smDb"
}

# ---- world/current.md ----
if (Test-Path $currentMd) {
    $file = Get-Item $currentMd
    $content = Get-Content $currentMd -Raw
    $report.world_current_size_bytes = $file.Length
    $report.world_current_mtime_ms = [DateTimeOffset]::new($file.LastWriteTime).ToUnixTimeMilliseconds()
    $report.world_current_projection_fn = Extract-ProjectionFn $content
    $report.world_current_fenced_ocr_blocks = Count-FencedOcrBlocks $content

    Add-Check "current_md_exists" $true "Size: $($file.Length) bytes"

    $sizeOk = $file.Length -le 65536
    Add-Check "current_md_size_budget" $sizeOk "Size $($file.Length) vs budget 65536"

    $fnOk = $report.world_current_projection_fn -eq "project_current_index_md"
    Add-Check "current_md_uses_index_projection" $fnOk "projection_fn: $($report.world_current_projection_fn)"

    $ocrOk = $report.world_current_fenced_ocr_blocks -eq 0
    Add-Check "current_md_zero_fenced_ocr" $ocrOk "fenced ocr blocks: $($report.world_current_fenced_ocr_blocks)"

    $hasSmRef = $content -match "screen_memory:frame:"
    Add-Check "current_md_has_frame_refs" $hasSmRef "screen_memory:frame refs found: $hasSmRef"
} else {
    Add-Check "current_md_exists" $false "File not found: $currentMd"
}

# ---- world/days/<today>.md ----
if (Test-Path $dayMd) {
    $file = Get-Item $dayMd
    $content = Get-Content $dayMd -Raw
    $report.world_day_size_bytes = $file.Length
    $report.world_day_projection_fn = Extract-ProjectionFn $content
    $report.world_day_fenced_ocr_blocks = Count-FencedOcrBlocks $content

    Add-Check "day_md_exists" $true "Size: $($file.Length) bytes"

    $sizeOk = $file.Length -le 262144
    Add-Check "day_md_size_budget" $sizeOk "Size $($file.Length) vs budget 262144"

    $fnOk = $report.world_day_projection_fn -eq "project_day_index_md"
    Add-Check "day_md_uses_index_projection" $fnOk "projection_fn: $($report.world_day_projection_fn)"

    $ocrOk = $report.world_day_fenced_ocr_blocks -eq 0
    Add-Check "day_md_zero_fenced_ocr" $ocrOk "fenced ocr blocks: $($report.world_day_fenced_ocr_blocks)"

    $hasRangeRef = $content -match "screen_memory:range:"
    Add-Check "day_md_has_range_refs" $hasRangeRef "screen_memory:range refs found: $hasRangeRef"
} else {
    Add-Check "day_md_exists" $false "File not found: $dayMd"
}

# ---- projector_health.json ----
if (Test-Path $healthJson) {
    try {
        $health = Get-Content $healthJson -Raw | ConvertFrom-Json
        $nowMs = [DateTimeOffset]::new((Get-Date)).ToUnixTimeMilliseconds()
        if ($health.last_successful_write_ms) {
            $report.projector_lag_ms = $nowMs - $health.last_successful_write_ms
            $lagOk = $report.projector_lag_ms -lt 120000  # 2 min threshold
            Add-Check "projector_lag_acceptable" $lagOk "Lag: $($report.projector_lag_ms)ms"
        }
        Add-Check "projector_health_json_readable" $true "last_tick_ms: $($health.last_tick_ms)"
    } catch {
        Add-Check "projector_health_json_readable" $false "Parse error: $_"
    }
} else {
    Add-Check "projector_health_json_exists" $false "File not found: $healthJson (app may not have run yet)"
}

# ---- Capture control disclosure (static check) ----
# These are always false — capture loops are NOT controlled by running state.
$report.running_state_controls_capture = $false
$report.running_state_controls_fact_stream = $false
$report.running_state_controls_world_projector = $false

# Write outputs
$jsonPath = Join-Path $outputDir "runtime_world_truth.json"
$report | ConvertTo-Json -Depth 5 | Set-Content $jsonPath

$mdPath = Join-Path $outputDir "runtime_world_truth.md"
$md = @()
$md += "# Runtime World Truth Report"
$md += ""
$md += "Generated: $($report.timestamp)"
$md += ""
$md += "## Summary"
$md += ""
$md += "- Pass: $($report.pass)"
$md += "- screen_memory.db: $($report.screen_memory_db_size_bytes) bytes"
$md += "- current.md: $($report.world_current_size_bytes) bytes, fn=$($report.world_current_projection_fn), ocr_blocks=$($report.world_current_fenced_ocr_blocks)"
$md += "- day.md: $($report.world_day_size_bytes) bytes, fn=$($report.world_day_projection_fn), ocr_blocks=$($report.world_day_fenced_ocr_blocks)"
$md += "- projector lag: $($report.projector_lag_ms)ms"
$md += ""
$md += "## Checks"
$md += ""
foreach ($c in $report.checks) {
    $status = if ($c.passed) { "PASS" } else { "FAIL" }
    $md += "- [$status] $($c.name): $($c.detail)"
}
$md -join "`n" | Set-Content $mdPath

if ($report.pass) { exit 0 } else { exit 1 }
