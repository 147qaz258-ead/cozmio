# verify_recall_gold_memory_entrance.ps1
# Verifies that Recall consumes Gold memory entrance (spine + tree index)
# instead of raw world files or legacy profile.md.
#
# Expected:
# - verification/stage1/context_view.md contains memory/spine.md
# - verification/stage1/context_view.md contains memory/tree_index.json (when exists)
# - context_view.md does NOT list memory/profile.md or memory/skills/*.md as default entrances

$ErrorActionPreference = "Continue"
$contextViewPath = "verification\stage1\context_view.md"

$checks = @()
$pass = $true

function Add-Check($name, $result, $detail) {
    $script:checks += @{ name = $name; result = $result; detail = $detail }
    if (-not $result) { $script:pass = $false }
}

# 1. Context view exists
$viewExists = Test-Path $contextViewPath
Add-Check "context_view_exists" $viewExists $contextViewPath

if ($viewExists) {
    $content = Get-Content $contextViewPath -Raw

    # 2. Contains spine reference
    $hasSpine = $content -match 'spine\.md'
    Add-Check "context_view_has_spine" $hasSpine "context_view.md references memory/spine.md"

    # 3. Contains tree index reference (when file exists)
    $treeIndex = "$env:LOCALAPPDATA\cozmio\memory\tree_index.json"
    if (Test-Path $treeIndex) {
        $hasTreeIndex = $content -match 'tree_index\.json'
        Add-Check "context_view_has_tree_index" $hasTreeIndex "context_view.md references memory/tree_index.json"
    }

    # 4. Does NOT list legacy entrances as default
    $hasLegacyProfile = $content -match 'memory/profile\.md.*(?:entrance|default|入口)'
    $hasLegacySkills = $content -match 'memory/skills/.*(?:entrance|default|入口)'
    Add-Check "no_legacy_profile_entrance" (-not $hasLegacyProfile) "profile.md is not listed as default entrance"
    Add-Check "no_legacy_skills_entrance" (-not $hasLegacySkills) "skills/*.md is not listed as default entrance"
}

# Output
Write-Host "`n=== Recall Gold Memory Entrance Verification ==="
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
