# RP-4: Verify world file growth bounds.
#
# Acceptance:
# - current.md < 64 KB
# - days/<today>.md < 256 KB

$ErrorActionPreference = "Stop"
$outputDir = Join-Path $PSScriptRoot "world_runtime"
New-Item -ItemType Directory -Force -Path $outputDir | Out-Null

$dataDir = "$env:LOCALAPPDATA\cozmio"
$worldDir = Join-Path $dataDir "world"
$currentMd = Join-Path $worldDir "current.md"
$today = Get-Date -Format "yyyy-MM-dd"
$dayMd = Join-Path $worldDir "days\$today.md"

$currentMaxBytes = 64 * 1024
$dayMaxBytes = 256 * 1024

$result = @{
    test = "verify_world_file_growth_bounds"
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

if (Test-Path $currentMd) {
    $size = (Get-Item $currentMd).Length
    $within = $size -le $currentMaxBytes
    Add-Check "current_md_within_64kb" $within "size=$size max=$currentMaxBytes"
} else {
    Add-Check "current_md_exists" $false "File not found"
}

if (Test-Path $dayMd) {
    $size = (Get-Item $dayMd).Length
    $within = $size -le $dayMaxBytes
    Add-Check "day_md_within_256kb" $within "size=$size max=$dayMaxBytes"
} else {
    Add-Check "day_md_exists" $false "File not found"
}

$result | ConvertTo-Json -Depth 5 | Set-Content (Join-Path $outputDir "verify_world_file_growth_bounds.json")
if ($result.pass) { exit 0 } else { exit 1 }
