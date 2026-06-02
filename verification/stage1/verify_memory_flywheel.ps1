# verify_memory_flywheel.ps1
# Checks that memory_curator produces run digests and that
# consumption.jsonl references them.
#
# Plan: docs/superpowers/plans/2026-06-01-stage1-09-inhabited-world-and-memory-consumption-plan.md RP-4

$ErrorActionPreference = "Stop"

$dataDir = "$env:LOCALAPPDATA\cozmio"
$checks = @()

# Check 1: memory_curator directory exists
$curatorDir = Join-Path $dataDir "memory_curator"
$checks += @{
    name = "curator_dir_exists"
    pass = Test-Path $curatorDir
}

# Check 2: consumption.jsonl exists
$consumptionPath = Join-Path $curatorDir "consumption.jsonl"
$checks += @{
    name = "consumption_jsonl_exists"
    pass = Test-Path $consumptionPath
}

# Check 3: run digests directory exists
$runsDir = Join-Path $dataDir "memory\curator_runs"
$checks += @{
    name = "curator_runs_dir_exists"
    pass = Test-Path $runsDir
}

# Check 4: at least one run digest exists
$digestCount = 0
if (Test-Path $runsDir) {
    $digestCount = (Get-ChildItem $runsDir -Filter "*.md" -ErrorAction SilentlyContinue).Count
}
$checks += @{
    name = "run_digest_count_gt_0"
    pass = $digestCount -gt 0
}

# Check 5: latest consumption entry references run_id
$latestEntry = $null
if (Test-Path $consumptionPath) {
    $latestLine = Get-Content $consumptionPath -Tail 1 -ErrorAction SilentlyContinue
    if ($latestLine) {
        try {
            $latestEntry = $latestLine | ConvertFrom-Json
        } catch {}
    }
}
$checks += @{
    name = "consumption_has_run_id"
    pass = ($null -ne $latestEntry) -and ($latestEntry.PSObject.Properties.Name -contains "curator_run_id")
}

# Check 6: if actions=[], abstain reason is not empty
$checks += @{
    name = "no_op_has_reason"
    pass = if ($null -eq $latestEntry) {
        $true  # skip if no entry
    } elseif ($latestEntry.actions.Count -eq 0) {
        ($null -ne $latestEntry.abstain) -and ($latestEntry.abstain.reason -ne "")
    } else {
        $true  # actions taken, no abstain needed
    }
}

# Check 7: run digest has required fields
$digestValid = $true
if ($digestCount -gt 0) {
    $latestDigest = Get-ChildItem $runsDir -Filter "*.md" | Sort-Object Name | Select-Object -Last 1
    if ($latestDigest) {
        $digestContent = Get-Content $latestDigest.FullName -Raw
        $digestValid = ($digestContent -match "run_id:") -and
                       ($digestContent -match "timestamp:") -and
                       ($digestContent -match "actions_count:") -and
                       ($digestContent -match "world_event_count:")
    }
}
$checks += @{
    name = "digest_has_required_fields"
    pass = $digestValid
}

$allPass = $true
foreach ($c in $checks) {
    $status = if ($c.pass) { "PASS" } else { "FAIL"; $allPass = $false }
    Write-Output "  $($c.name): $status"
}

# Write JSON report
$report = @{
    curator_dir_exists        = $checks[0].pass
    consumption_jsonl_exists  = $checks[1].pass
    curator_runs_dir_exists   = $checks[2].pass
    run_digest_count          = $digestCount
    consumption_has_run_id    = $checks[4].pass
    no_op_has_reason          = $checks[5].pass
    digest_has_required_fields = $checks[6].pass
    all_pass                  = $allPass
}
$reportPath = Join-Path $PSScriptRoot "memory_flywheel_report.json"
$report | ConvertTo-Json -Depth 3 | Set-Content $reportPath -Encoding UTF8

if ($allPass) {
    Write-Output "PASS: All memory flywheel checks passed"
    exit 0
} else {
    Write-Output "FAIL: Some memory flywheel checks failed"
    exit 1
}
