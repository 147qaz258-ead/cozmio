#!/usr/bin/env pwsh
# Static verification scan for model_run_trace module.
# Checks: module exists, declarations, references, no forbidden fields.
# Exit 0 = PASS, Exit 1 = FAIL.

$ErrorActionPreference = "Stop"
# Root is the repo root: verification/ is one level below it.
$root = Split-Path -Parent $PSScriptRoot
if (-not $root) { $root = "D:\C_Projects\Agent\cozmio" }

$fail = 0
function Fail($msg) { Write-Host "[FAIL] $msg" -ForegroundColor Red; $script:fail++ }
function Pass($msg) { Write-Host "[PASS] $msg" -ForegroundColor Green }

# 1. model_run_trace.rs exists
$mrtPath = Join-Path $root "cozmio\src-tauri\src\model_run_trace.rs"
if (Test-Path $mrtPath) { Pass "model_run_trace.rs exists" } else { Fail "model_run_trace.rs not found" }

# 2. lib.rs declares model_run_trace
$libPath = Join-Path $root "cozmio\src-tauri\src\lib.rs"
$libContent = Get-Content $libPath -Raw
if ($libContent -match "pub mod model_run_trace") { Pass "lib.rs declares pub mod model_run_trace" } else { Fail "lib.rs missing pub mod model_run_trace" }

# 3. main.rs declares model_run_trace
$mainPath = Join-Path $root "cozmio\src-tauri\src\main.rs"
$mainContent = Get-Content $mainPath -Raw
if ($mainContent -match "mod model_run_trace") { Pass "main.rs declares mod model_run_trace" } else { Fail "main.rs missing mod model_run_trace" }

# 4. recall_agent/session.rs references ModelRunTraceWriter
$sessionPath = Join-Path $root "cozmio\src-tauri\src\recall_agent\session.rs"
$sessionContent = Get-Content $sessionPath -Raw
if ($sessionContent -match "ModelRunTraceWriter") { Pass "session.rs references ModelRunTraceWriter" } else { Fail "session.rs missing ModelRunTraceWriter reference" }

# 5. recall_agent/reactor.rs references ModelRunEvent
$reactorPath = Join-Path $root "cozmio\src-tauri\src\recall_agent\reactor.rs"
$reactorContent = Get-Content $reactorPath -Raw
if ($reactorContent -match "ModelRunEvent") { Pass "reactor.rs references ModelRunEvent" } else { Fail "reactor.rs missing ModelRunEvent reference" }

# 6. memory_curator/reactor.rs references ModelRunTraceWriter
$curatorPath = Join-Path $root "cozmio\src-tauri\src\memory_curator\reactor.rs"
$curatorContent = Get-Content $curatorPath -Raw
if ($curatorContent -match "ModelRunTraceWriter") { Pass "curator reactor.rs references ModelRunTraceWriter" } else { Fail "curator reactor.rs missing ModelRunTraceWriter reference" }

# 7. stage1_report.rs has model_run_trace_path field
$reportPath = Join-Path $root "cozmio\src-tauri\src\stage1_report.rs"
$reportContent = Get-Content $reportPath -Raw
if ($reportContent -match "model_run_trace_path") { Pass "stage1_report.rs has model_run_trace_path" } else { Fail "stage1_report.rs missing model_run_trace_path" }

# 8. No forbidden fields in model_run_trace.rs (skip test module)
$mrtContent = Get-Content $mrtPath -Raw
# Remove the #[cfg(test)] module before scanning.
$mrtNonTest = $mrtContent -replace '(?s)#\[cfg\(test\)\].*$', ''
$forbidden = @("is_oscillating", "just_arrived", "last_switch_direction", "stuck", "task_stage", "user_intent", "workspace_hint", "urgency", "importance", "is_focused", "auto_remember_model_output")
$forbiddenFound = $false
foreach ($f in $forbidden) {
    if ($mrtNonTest -match $f) {
        $lines = $mrtNonTest -split "`n"
        foreach ($line in $lines) {
            if ($line -match $f -and $line -notmatch "//.*$f" -and $line -notmatch 'forbidden' -and $line -notmatch 'assert' -and $line -notmatch 'scan') {
                Fail "Forbidden field '$f' found in model_run_trace.rs (non-test): $line"
                $forbiddenFound = $true
            }
        }
    }
}
if (-not $forbiddenFound) { Pass "No forbidden semantic fields in model_run_trace.rs (non-test code)" }

# 9. trace_journal.rs is NOT used as model run trace entry point
$traceJournalPath = Join-Path $root "cozmio\src-tauri\src\trace_journal.rs"
if (Test-Path $traceJournalPath) {
    $tjContent = Get-Content $traceJournalPath -Raw
    if ($tjContent -match "model_run_trace") {
        Fail "trace_journal.rs should NOT reference model_run_trace"
    } else {
        Pass "trace_journal.rs does not reference model_run_trace (correct isolation)"
    }
}

# Summary
Write-Host ""
if ($fail -eq 0) {
    Write-Host "ALL CHECKS PASSED" -ForegroundColor Green
    exit 0
} else {
    Write-Host "$fail CHECK(S) FAILED" -ForegroundColor Red
    exit 1
}
