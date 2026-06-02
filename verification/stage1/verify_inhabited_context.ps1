# verify_inhabited_context.ps1
# Checks that the context_view.md contains an inhabited world entry
# and memory entrances, not an imperative checklist.
#
# Plan: docs/superpowers/plans/2026-06-01-stage1-09-inhabited-world-and-memory-consumption-plan.md RP-3

$ErrorActionPreference = "Stop"

$viewPath = Join-Path $PSScriptRoot "context_view.md"

if (-not (Test-Path $viewPath)) {
    Write-Output "FAIL: context_view.md not found at $viewPath"
    exit 1
}

$content = Get-Content $viewPath -Raw
$checks = @()

# Check 1: inhabited world entry exists
$checks += @{
    name = "inhabited_world_entry"
    pass = $content -match "你当前所在的世界"
}

# Check 2: world/current.md path present
$checks += @{
    name = "world_current_path"
    pass = $content -match "~/.cozmio/world/current.md"
}

# Check 3: freshness fact present (seconds/minutes ago)
$checks += @{
    name = "freshness_fact"
    pass = ($content -match "秒前") -or ($content -match "分钟前") -or ($content -match "尚不存在")
}

# Check 4: memory entrances section exists
$checks += @{
    name = "memory_entrances"
    pass = $content -match "长期记忆入口"
}

# Check 5: no imperative checklist as main form
$checks += @{
    name = "no_imperative_checklist"
    pass = -not ($content -match "1\. 先读当前")
}

# Check 6: tool reachability hint exists
$checks += @{
    name = "tool_reachability_hint"
    pass = $content -match "伸手查看"
}

$allPass = $true
foreach ($c in $checks) {
    $status = if ($c.pass) { "PASS" } else { "FAIL"; $allPass = $false }
    Write-Output "  $($c.name): $status"
}

# Write JSON report
$report = @{}
foreach ($c in $checks) {
    $report[$c.name] = $c.pass
}
$report["all_pass"] = $allPass
$reportPath = Join-Path $PSScriptRoot "inhabited_context_report.json"
$report | ConvertTo-Json | Set-Content $reportPath -Encoding UTF8

if ($allPass) {
    Write-Output "PASS: All inhabited context checks passed"
    exit 0
} else {
    Write-Output "FAIL: Some inhabited context checks failed"
    exit 1
}
