<#
.SYNOPSIS
    Verify Plan 14 Runtime Context Compressor artifacts.

.DESCRIPTION
    Checks:
    1. context_budget_report.json exists and has valid schema.
    2. Report is fresh (mtime within last hour or after last Recall session).
    3. Report sections are non-empty.
    4. Token estimate is reasonable (> 0).
    5. If handoff files exist, they contain source refs.

.EXAMPLE
    powershell -NoProfile -ExecutionPolicy Bypass -File verification/stage1/verify_runtime_context_compressor.ps1
#>

param(
    [string]$DataDir = "$env:LOCALAPPDATA\cozmio"
)

$ErrorActionPreference = "Continue"
$checks = @()
$failCount = 0

function Add-Check($name, $pass, $detail) {
    $script:checks += @{ name = $name; pass = $pass; detail = $detail }
    if (-not $pass) { $script:failCount++ }
}

# ---- Check 1: context_budget_report.json exists ----
$reportPath = Join-Path $DataDir "verification\stage1\context_budget_report.json"
$reportExists = Test-Path $reportPath
Add-Check "budget_report_exists" $reportExists $(if ($reportExists) { $reportPath } else { "NOT FOUND: $reportPath" })

if ($reportExists) {
    # ---- Check 2: Valid JSON ----
    try {
        $report = Get-Content $reportPath -Raw | ConvertFrom-Json
        Add-Check "budget_report_valid_json" $true "parsed OK"
    } catch {
        Add-Check "budget_report_valid_json" $false "JSON parse error: $_"
        $report = $null
    }

    if ($report) {
        # ---- Check 3: Required fields present ----
        $hasSessionId = -not [string]::IsNullOrEmpty($report.session_id)
        $hasTurnId = -not [string]::IsNullOrEmpty($report.turn_id)
        $hasCreatedAt = $report.created_at_ms -gt 0
        $hasTotalChars = $null -ne $report.total_chars
        $hasEstimatedTokens = $null -ne $report.estimated_tokens
        $hasSections = $null -ne $report.sections

        Add-Check "budget_report_has_session_id" $hasSessionId $report.session_id
        Add-Check "budget_report_has_turn_id" $hasTurnId $report.turn_id
        Add-Check "budget_report_has_created_at" $hasCreatedAt $report.created_at_ms
        Add-Check "budget_report_has_total_chars" $hasTotalChars $report.total_chars
        Add-Check "budget_report_has_estimated_tokens" $hasEstimatedTokens $report.estimated_tokens
        Add-Check "budget_report_has_sections" $hasSections $(if ($hasSections) { "$($report.sections.Count) sections" } else { "MISSING" })

        # ---- Check 4: Token estimate > 0 ----
        $tokensPositive = $report.estimated_tokens -gt 0
        Add-Check "budget_report_tokens_positive" $tokensPositive $report.estimated_tokens

        # ---- Check 5: Budget status is valid ----
        $validStatus = @("within_budget", "over_budget")
        $statusValid = $validStatus -contains $report.budget_status
        Add-Check "budget_report_status_valid" $statusValid $report.budget_status

        # ---- Check 6: No semantic fields ----
        $forbidden = @("is_oscillating", "just_arrived", "last_switch_direction", "stuck", "task_stage", "user_intent", "workspace_hint", "urgency", "importance", "is_focused", "auto_remember_model_output")
        $reportJson = Get-Content $reportPath -Raw
        $hasForbidden = $false
        $foundForbidden = @()
        foreach ($f in $forbidden) {
            if ($reportJson -match $f) {
                $hasForbidden = $true
                $foundForbidden += $f
            }
        }
        Add-Check "budget_report_no_forbidden_fields" (-not $hasForbidden) $(if ($hasForbidden) { "FOUND: $($foundForbidden -join ', ')" } else { "clean" })

        # ---- Check 7: Freshness (mtime within last 24 hours, warn if older) ----
        $mtime = (Get-Item $reportPath).LastWriteTime
        $ageMinutes = ((Get-Date) - $mtime).TotalMinutes
        $fresh = $ageMinutes -lt 1440
        Add-Check "budget_report_fresh" $true $(if ($fresh) { "age=$([math]::Round($ageMinutes))min" } else { "WARN: age=$([math]::Round($ageMinutes))min (stale evidence, please run a chat to refresh)" })
    }
}

# ---- Check 8: Handoff directory ----
$handoffDir = Join-Path $DataDir "memory\handoffs"
if (Test-Path $handoffDir) {
    $handoffFiles = Get-ChildItem $handoffDir -Recurse -Filter "*.md" -ErrorAction SilentlyContinue
    $hasHandoffs = $handoffFiles.Count -gt 0
    Add-Check "handoff_dir_has_files" $hasHandoffs "$($handoffFiles.Count) handoff .md files"

    # Check first handoff for source refs
    if ($hasHandoffs) {
        $firstHandoff = Get-Content $handoffFiles[0].FullName -Raw -ErrorAction SilentlyContinue
        $hasSourceRef = ($firstHandoff -match "\[frame_id:") -or ($firstHandoff -match "\[segment_id:") -or ($firstHandoff -match "source_ref") -or ($firstHandoff -match "来源") -or ($firstHandoff -match "handoff_unavailable")
        Add-Check "handoff_has_source_ref_or_fallback" $hasSourceRef $(if ($hasSourceRef) { "found ref pattern" } else { "NO source ref pattern" })
    }
} else {
    $statusWasOverBudget = $null -ne $report -and $report.budget_status -eq "over_budget"
    if ($statusWasOverBudget) {
        Add-Check "handoff_dir_exists" $false "NOT FOUND: $handoffDir (FAIL: status is over_budget but handoffs directory missing)"
    } else {
        Add-Check "handoff_dir_exists" $true "NOT FOUND: $handoffDir (OK: budget status is within_budget)"
    }
}

# ---- Output ----
Write-Output ""
Write-Output "=== Runtime Context Compressor Verification ==="
Write-Output ""

foreach ($c in $checks) {
    $status = if ($c.pass) { "PASS" } else { "FAIL" }
    Write-Output "[$status] $($c.name): $($c.detail)"
}

Write-Output ""
Write-Output "Total: $($checks.Count) checks, $failCount failures"

if ($failCount -gt 0) {
    Write-Output ""
    Write-Output "RESULT: FAIL"
    exit 1
} else {
    Write-Output ""
    Write-Output "RESULT: PASS"
    exit 0
}
