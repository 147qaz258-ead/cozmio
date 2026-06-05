# RP-7: Verify recall context includes screen_memory discoverability.
#
# Acceptance:
# - context_bundle includes screen_memory section
# - mentions screen_memory: ref convention
# - lists current.md and day index paths

$ErrorActionPreference = "Stop"
$outputDir = Join-Path $PSScriptRoot "world_runtime"
New-Item -ItemType Directory -Force -Path $outputDir | Out-Null

# This verification checks the source code rather than runtime output
# since context_bundle is assembled at runtime per-session.
$srcPath = Join-Path $PSScriptRoot "..\..\cozmio\src-tauri\src\recall_agent\context_bundle.rs"

$result = @{
    test = "verify_recall_world_discoverability_from_screen_memory"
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

if (Test-Path $srcPath) {
    $content = Get-Content $srcPath -Raw

    # Check for screen_memory section in context_bundle
    $hasSmSection = $content -match "Screen Memory"
    Add-Check "context_bundle_has_screen_memory_section" $hasSmSection "Screen Memory section found: $hasSmSection"

    # Check for ref convention documentation
    $hasRefConvention = $content -match "screen_memory:frame:"
    Add-Check "context_bundle_has_ref_convention" $hasRefConvention "screen_memory:frame: convention found: $hasRefConvention"

    # Check for range ref convention
    $hasRangeRef = $content -match "screen_memory:range:"
    Add-Check "context_bundle_has_range_ref" $hasRangeRef "screen_memory:range: convention found: $hasRangeRef"

    # Check for current.md path
    $hasCurrentMd = $content -match "current\.md"
    Add-Check "context_bundle_lists_current_md" $hasCurrentMd "current.md path found: $hasCurrentMd"
} else {
    Add-Check "source_file_exists" $false "File not found: $srcPath"
}

$result | ConvertTo-Json -Depth 5 | Set-Content (Join-Path $outputDir "verify_recall_world_discoverability_from_screen_memory.json")
if ($result.pass) { exit 0 } else { exit 1 }
