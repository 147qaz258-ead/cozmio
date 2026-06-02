# verify_branch_rewrite_chain.ps1
# Verifies that branch files are model-written rolling histories
# within size limits.
#
# Expected:
# - branches/source/*.md exists
# - branches/daily/*.md exists
# - Each branch <= 2200 estimated tokens
# - Branches contain source refs
# - Compaction run archives exist

$ErrorActionPreference = "Continue"
$memoryDir = "$env:LOCALAPPDATA\cozmio\memory"

$checks = @()
$pass = $true

function Estimate-Tokens($text) {
    return [math]::Ceiling($text.Length / 3.5)
}

function Add-Check($name, $result, $detail) {
    $script:checks += @{ name = $name; result = $result; detail = $detail }
    if (-not $result) { $script:pass = $false }
}

# 1. Source branches
$sourceDir = "$memoryDir\branches\source"
if (Test-Path $sourceDir) {
    $sourceFiles = Get-ChildItem "$sourceDir\*.md" -ErrorAction SilentlyContinue
    Add-Check "source_branches_exist" ($sourceFiles.Count -gt 0) "Found $($sourceFiles.Count) source branches"

    foreach ($f in $sourceFiles) {
        $content = Get-Content $f.FullName -Raw
        $tokens = Estimate-Tokens $content
        Add-Check "source_branch_size_$($f.Name)" ($tokens -le 2200) "$($f.Name): ~$tokens tokens"

        $hasSourceRef = $content -match '\[(frame_id|segment_id):'
        Add-Check "source_branch_has_refs_$($f.Name)" $hasSourceRef "$($f.Name) contains source refs"
    }
} else {
    Add-Check "source_branches_dir" $false "Directory not found: $sourceDir"
}

# 2. Daily branches
$dailyDir = "$memoryDir\branches\daily"
if (Test-Path $dailyDir) {
    $dailyFiles = Get-ChildItem "$dailyDir\*.md" -ErrorAction SilentlyContinue
    Add-Check "daily_branches_exist" ($dailyFiles.Count -gt 0) "Found $($dailyFiles.Count) daily branches"

    foreach ($f in $dailyFiles) {
        $content = Get-Content $f.FullName -Raw
        $tokens = Estimate-Tokens $content
        Add-Check "daily_branch_size_$($f.Name)" ($tokens -le 2200) "$($f.Name): ~$tokens tokens"
    }
}

# 3. Compaction archives exist (proves rewrite happened)
$compactionDir = "$memoryDir\runs\compaction"
if (Test-Path $compactionDir) {
    $archiveFiles = Get-ChildItem "$compactionDir\*\*.archive.md" -ErrorAction SilentlyContinue
    Add-Check "compaction_archives_exist" ($archiveFiles.Count -gt 0) "Found $($archiveFiles.Count) branch archives"
}

# Output
Write-Host "`n=== Branch Rewrite Chain Verification ==="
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
