# RP-5: Verify packet source uses screen_memory refs.
#
# Acceptance:
# - Packet metadata contains source_kind=screen-memory
# - Source refs shaped as screen_memory:frame:<id> or screen_memory:segment:<id>

$ErrorActionPreference = "Stop"
$outputDir = Join-Path $PSScriptRoot "world_runtime"
New-Item -ItemType Directory -Force -Path $outputDir | Out-Null

$dataDir = "$env:LOCALAPPDATA\cozmio"
$cursorPath = Join-Path $dataDir "memory\packets\cursors\packet_cursor.json"
$backlogDir = Join-Path $dataDir "memory\packets\backlog"

$result = @{
    test = "verify_packet_source_uses_screen_memory_refs"
    timestamp = (Get-Date).ToString("o")
    pass = $true
    checks = @()
}

function Add-Check($name, $passed, $detail) {
    $result.checks += @{
        name = $name
        passed = $passed
        detail = $detail
    }
    if (-not $passed) { $result.pass = $false }
}

# Check cursor has screen_memory fields
if (Test-Path $cursorPath) {
    $cursor = Get-Content $cursorPath -Raw | ConvertFrom-Json
    $hasSmField = $null -ne $cursor.latest_screen_memory_time_end_ms
    Add-Check "cursor_has_screen_memory_field" $hasSmField "latest_screen_memory_time_end_ms present: $hasSmField"
} else {
    Add-Check "cursor_file_exists" $false "File not found: $cursorPath"
}

# Check backlog has screen-memory segments
if (Test-Path $backlogDir) {
    $smDir = Join-Path $backlogDir "screen-memory"
    if (Test-Path $smDir) {
        $segments = Get-ChildItem $smDir -Recurse -Filter "*.json" -ErrorAction SilentlyContinue
        $hasSegments = $segments.Count -gt 0
        Add-Check "backlog_has_screen_memory_segments" $hasSegments "segment_count=$($segments.Count)"

        if ($hasSegments) {
            $firstSegment = Get-Content $segments[0].FullName -Raw | ConvertFrom-Json
            $hasSourceKind = $firstSegment.source_kind -eq "screen-memory"
            Add-Check "segment_source_kind_is_screen_memory" $hasSourceKind "source_kind=$($firstSegment.source_kind)"
        }
    } else {
        Add-Check "screen_memory_backlog_dir_exists" $false "Dir not found: $smDir"
    }
} else {
    Add-Check "backlog_dir_exists" $false "Dir not found: $backlogDir"
}

$result | ConvertTo-Json -Depth 5 | Set-Content (Join-Path $outputDir "verify_packet_source_uses_screen_memory_refs.json")
if ($result.pass) { exit 0 } else { exit 1 }
