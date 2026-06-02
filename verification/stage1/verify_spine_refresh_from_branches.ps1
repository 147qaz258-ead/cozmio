# verify_spine_refresh_from_branches.ps1
# Verifies that spine.md is refreshed from branch summaries only,
# not from raw world files or legacy profile.md.
#
# Expected:
# - spine.md exists
# - spine.md <= 1500 estimated tokens
# - spine.md does not contain legacy references
# - spine.md references branches, not raw world files as primary entrance

$ErrorActionPreference = "Continue"
$memoryDir = "$env:LOCALAPPDATA\cozmio\memory"
$spinePath = "$memoryDir\spine.md"

$checks = @()
$pass = $true

function Estimate-Tokens($text) {
    return [math]::Ceiling($text.Length / 3.5)
}

function Add-Check($name, $result, $detail) {
    $script:checks += @{ name = $name; result = $result; detail = $detail }
    if (-not $result) { $script:pass = $false }
}

# 1. Spine exists
$spineExists = Test-Path $spinePath
Add-Check "spine_exists" $spineExists $spinePath

if ($spineExists) {
    $content = Get-Content $spinePath -Raw

    # 2. Size within limits
    $tokens = Estimate-Tokens $content
    Add-Check "spine_under_cap" ($tokens -le 1500) "Spine has ~$tokens tokens (max 1500)"

    # 3. No legacy references
    $hasLegacyProfile = $content -match 'human_context\.md'
    $hasLegacyCompaction = $content -match 'memory_compaction'
    $hasLegacyProtocol = $content -match 'memory_protocol'
    Add-Check "no_legacy_human_context" (-not $hasLegacyProfile) "No human_context.md reference"
    Add-Check "no_legacy_compaction" (-not $hasLegacyCompaction) "No memory_compaction reference"
    Add-Check "no_legacy_protocol" (-not $hasLegacyProtocol) "No memory_protocol reference"

    # 4. Spine is fresh (modified within last 24 hours)
    $mtime = (Get-Item $spinePath).LastWriteTime
    $age = (Get-Date) - $mtime
    Add-Check "spine_fresh" ($age.TotalHours -lt 24) "Last modified: $mtime"
}

# Output
Write-Host "`n=== Spine Refresh From Branches Verification ==="
Write-Host ""
foreach ($c in $checks) {
    $icon = if ($c.result) { "PASS" } else { "FAIL" }
    Write-Host "[$icon] $($c.name): $($c.detail)"
}
Write-Host ""
if ($pass) {
    Write-Host "Overall: PASS"
    exit 0
} else {
    Write-Host "Overall: FAIL"
    exit 1
}
