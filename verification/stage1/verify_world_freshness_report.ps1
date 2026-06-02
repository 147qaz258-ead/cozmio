# verify_world_freshness_report.ps1
# Checks that stage1 report.json contains world freshness fields.
#
# Plan: docs/superpowers/plans/2026-06-01-stage1-09-inhabited-world-and-memory-consumption-plan.md RP-5

$ErrorActionPreference = "Stop"

$reportPath = Join-Path $PSScriptRoot "report.json"

if (-not (Test-Path $reportPath)) {
    Write-Output "FAIL: report.json not found at $reportPath"
    exit 1
}

$report = Get-Content $reportPath -Raw | ConvertFrom-Json
$checks = @()

# Check required fields exist
$requiredFields = @(
    "world_current_path",
    "world_current_mtime",
    "world_current_generated_at",
    "world_current_fresh",
    "fact_stream_fresh",
    "screen_memory_fresh",
    "memory_curator_last_run",
    "memory_curator_last_actions_count",
    "memory_curator_last_digest_path"
)

foreach ($field in $requiredFields) {
    $checks += @{
        name = "has_field_$field"
        pass = $report.PSObject.Properties.Name -contains $field
    }
}

# Check that freshness fields are boolean
$boolFields = @("world_current_fresh", "fact_stream_fresh", "screen_memory_fresh")
foreach ($field in $boolFields) {
    $checks += @{
        name = "${field}_is_bool"
        pass = ($report.PSObject.Properties.Name -contains $field) -and
               ($report.$field -is [bool])
    }
}

# Check that actions_count is numeric
$checks += @{
    name = "actions_count_is_numeric"
    pass = ($report.PSObject.Properties.Name -contains "memory_curator_last_actions_count") -and
           ($report.memory_curator_last_actions_count -is [int] -or $report.memory_curator_last_actions_count -is [long])
}

$allPass = $true
foreach ($c in $checks) {
    $status = if ($c.pass) { "PASS" } else { "FAIL"; $allPass = $false }
    Write-Output "  $($c.name): $status"
}

if ($allPass) {
    Write-Output "PASS: All world freshness report checks passed"
    exit 0
} else {
    Write-Output "FAIL: Some world freshness report checks failed"
    exit 1
}
