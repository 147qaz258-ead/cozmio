# Legacy probe: Stage 1.19 ref-only projection was reclassified as a product
# error because generic model tools cannot dereference SQLite refs as primary
# content. This script is no longer active in eval_manifest.json.
#
# Canonical check:
#   verification/stage1/verify_world_projection_content_contract.ps1

# RP-4: Verify world projection indexes contain screen_memory refs
# and do NOT contain full fenced OCR blocks.
#
# Acceptance:
# - current.md contains "screen_memory:" refs
# - days/<today>.md contains "screen_memory:" refs
# - current.md does NOT contain ```ocr fenced blocks
# - days/<today>.md does NOT contain ```ocr fenced blocks

$ErrorActionPreference = "Stop"
$outputDir = Join-Path $PSScriptRoot "world_runtime"
New-Item -ItemType Directory -Force -Path $outputDir | Out-Null

$dataDir = "$env:LOCALAPPDATA\cozmio"
$worldDir = Join-Path $dataDir "world"
$currentMd = Join-Path $worldDir "current.md"
$today = Get-Date -Format "yyyy-MM-dd"
$dayMd = Join-Path $worldDir "days\$today.md"

$result = @{
    test = "verify_world_projection_indexes_screen_memory"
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

# Check current.md exists
if (Test-Path $currentMd) {
    $content = Get-Content $currentMd -Raw
    $hasSmRef = $content -match "screen_memory:"
    Add-Check "current_md_has_screen_memory_ref" $hasSmRef "screen_memory refs found: $hasSmRef"

    $hasOcrBlock = $content -match "``````ocr"
    Add-Check "current_md_no_ocr_block" (-not $hasOcrBlock) "fenced ocr block found: $hasOcrBlock"
} else {
    Add-Check "current_md_exists" $false "File not found: $currentMd"
}

# Check day index exists
if (Test-Path $dayMd) {
    $content = Get-Content $dayMd -Raw
    $hasSmRef = $content -match "screen_memory:"
    Add-Check "day_md_has_screen_memory_ref" $hasSmRef "screen_memory refs found: $hasSmRef"

    $hasOcrBlock = $content -match "``````ocr"
    Add-Check "day_md_no_ocr_block" (-not $hasOcrBlock) "fenced ocr block found: $hasOcrBlock"

    # Check for hourly range refs
    $hasRangeRef = $content -match "range=\d{2}:\d{2}:\d{2}-\d{2}:\d{2}:\d{2}"
    Add-Check "day_md_has_hourly_range_refs" $hasRangeRef "hourly range refs found: $hasRangeRef"
} else {
    Add-Check "day_md_exists" $false "File not found: $dayMd"
}

$result | ConvertTo-Json -Depth 5 | Set-Content (Join-Path $outputDir "verify_world_projection_indexes_screen_memory.json")
if ($result.pass) { exit 0 } else { exit 1 }
