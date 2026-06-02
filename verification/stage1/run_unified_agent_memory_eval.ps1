# run_unified_agent_memory_eval.ps1
# Unified agent-memory evaluation gate for Stage 1.
#
# Runs static guards, Stage 1 evidence scripts, Recall bench, and memory suite.
# Produces a single report.json under verification/agent_memory_eval/<run-id>/.
#
# Usage:
#   powershell -NoProfile -ExecutionPolicy Bypass -File verification/stage1/run_unified_agent_memory_eval.ps1
#   powershell -NoProfile -ExecutionPolicy Bypass -File verification/stage1/run_unified_agent_memory_eval.ps1 -Baseline latest-pass
#   powershell -NoProfile -ExecutionPolicy Bypass -File verification/stage1/run_unified_agent_memory_eval.ps1 -Fast
#
# Exit codes:
#   0 = all active hard dimensions PASS
#   1 = at least one hard dimension FAIL
#   2 = no hard FAIL, at least one WARN or SKIP_WITH_REASON

param(
    [string]$Baseline,
    [switch]$Fast,
    [switch]$SkipBench,
    [switch]$SkipOcr,
    [string]$DataDir = "$env:LOCALAPPDATA\cozmio",
    [string]$RepoRoot = (Join-Path $PSScriptRoot "..\..")
)

$ErrorActionPreference = "Continue"

# --- Setup ---
$runId = (Get-Date).ToUniversalTime().ToString("yyyyMMddTHHmmssZ")
$evalRoot = Join-Path $RepoRoot "verification\agent_memory_eval"
$runDir = Join-Path $evalRoot $runId
$rawDir = Join-Path $runDir "raw"
$manifestPath = Join-Path $PSScriptRoot "eval_manifest.json"
$memoryDir = Join-Path $DataDir "memory"

New-Item -ItemType Directory -Force -Path $runDir | Out-Null
New-Item -ItemType Directory -Force -Path $rawDir | Out-Null

# --- Report structure ---
$report = @{
    run_id = $runId
    generated_at = (Get-Date).ToUniversalTime().ToString("o")
    overall_status = "PASS"
    baseline_run_id = $null
    dimensions = @{}
    commands = @()
    artifacts = @{}
    runtime_paths = @{
        data_dir = $DataDir
        memory_dir = $memoryDir
    }
    failures = @()
    skips = @()
    next_actions = @()
}

function Add-Command($name, $exitCode, $detail, $artifactPath) {
    $report.commands += @{
        name = $name
        exit_code = $exitCode
        detail = $detail
        artifact_path = $artifactPath
    }
}

function Set-Dimension($name, $status, $detail) {
    $report.dimensions[$name] = @{
        status = $status
        detail = $detail
    }
    if ($status -eq "FAIL") {
        $report.overall_status = "FAIL"
        $report.failures += "[$name] $detail"
    } elseif ($status -eq "WARN" -and $report.overall_status -eq "PASS") {
        $report.overall_status = "WARN"
    } elseif ($status -eq "SKIP_WITH_REASON" -and $report.overall_status -eq "PASS") {
        $report.overall_status = "WARN"
        $report.skips += "[$name] $detail"
    }
}

function Run-Script($name, $scriptPath, $extraArgs) {
    Write-Host "  Running: $name ..." -ForegroundColor Cyan
    $outFile = Join-Path $rawDir "$name.stdout.txt"
    $errFile = Join-Path $rawDir "$name.stderr.txt"
    $argStr = "-NoProfile -ExecutionPolicy Bypass -File `"$scriptPath`""
    if ($extraArgs) {
        $argStr += " " + ($extraArgs -join " ")
    }
    try {
        $process = Start-Process -FilePath "powershell" `
            -ArgumentList $argStr `
            -NoNewWindow -Wait -PassThru `
            -RedirectStandardOutput $outFile `
            -RedirectStandardError $errFile
        $exitCode = $process.ExitCode
    } catch {
        $exitCode = -1
        "Exception: $_" | Set-Content $errFile
    }
    Add-Command $name $exitCode "exit=$exitCode" $outFile
    return $exitCode
}

Write-Host "=== Unified Agent-Memory Eval ===" -ForegroundColor Yellow
Write-Host "Run ID: $runId"
Write-Host "Data dir: $DataDir"
Write-Host "Run dir: $runDir"
Write-Host ""

# ===================================================================
# L0: Static Guards
# ===================================================================
Write-Host "--- L0: Static Guards ---" -ForegroundColor Yellow

# cargo check --lib
Write-Host "  Running: cargo_check_lib ..." -ForegroundColor Cyan
$cargoLibOut = Join-Path $rawDir "cargo_check_lib.stdout.txt"
$cargoLibErr = Join-Path $rawDir "cargo_check_lib.stderr.txt"
$cargoLibProcess = Start-Process -FilePath "cargo" `
    -ArgumentList @("check", "-p", "cozmio", "--lib") `
    -NoNewWindow -Wait -PassThru `
    -WorkingDirectory (Join-Path $RepoRoot "cozmio\src-tauri") `
    -RedirectStandardOutput $cargoLibOut `
    -RedirectStandardError $cargoLibErr
$cargoLibExit = $cargoLibProcess.ExitCode
Add-Command "cargo_check_lib" $cargoLibExit "exit=$cargoLibExit" $cargoLibOut
if ($cargoLibExit -ne 0) {
    Set-Dimension "static_guard" "FAIL" "cargo check --lib failed (exit $cargoLibExit)"
} else {
    Write-Host "  [PASS] cargo_check_lib" -ForegroundColor Green
}

# cargo check --bin cozmio
Write-Host "  Running: cargo_check_bin ..." -ForegroundColor Cyan
$cargoBinOut = Join-Path $rawDir "cargo_check_bin.stdout.txt"
$cargoBinErr = Join-Path $rawDir "cargo_check_bin.stderr.txt"
$cargoBinProcess = Start-Process -FilePath "cargo" `
    -ArgumentList @("check", "-p", "cozmio", "--bin", "cozmio") `
    -NoNewWindow -Wait -PassThru `
    -WorkingDirectory (Join-Path $RepoRoot "cozmio\src-tauri") `
    -RedirectStandardOutput $cargoBinOut `
    -RedirectStandardError $cargoBinErr
$cargoBinExit = $cargoBinProcess.ExitCode
Add-Command "cargo_check_bin" $cargoBinExit "exit=$cargoBinExit" $cargoBinOut
if ($cargoBinExit -ne 0) {
    Set-Dimension "static_guard" "FAIL" "cargo check --bin cozmio failed (exit $cargoBinExit)"
} else {
    Write-Host "  [PASS] cargo_check_bin" -ForegroundColor Green
}

# Gate-0 scan
$gate0Script = Join-Path $RepoRoot "verification\scan_stage1_no_field_protocols.ps1"
if (Test-Path $gate0Script) {
    $gate0Exit = Run-Script "gate0_scan" $gate0Script
    if ($gate0Exit -ne 0) {
        Set-Dimension "static_guard" "FAIL" "Gate-0 scan failed (exit $gate0Exit)"
    } else {
        Write-Host "  [PASS] gate0_scan" -ForegroundColor Green
    }
} else {
    Set-Dimension "static_guard" "SKIP_WITH_REASON" "Gate-0 scan script not found"
}

if (-not $report.dimensions.ContainsKey("static_guard")) {
    Set-Dimension "static_guard" "PASS" "All static guards passed"
}

# ===================================================================
# L1: Runtime Evidence (from manifest)
# ===================================================================
Write-Host ""
Write-Host "--- L1: Runtime Evidence ---" -ForegroundColor Yellow

$manifest = $null
if (Test-Path $manifestPath) {
    $manifest = Get-Content $manifestPath -Raw | ConvertFrom-Json
} else {
    Write-Host "  [WARN] Manifest not found at $manifestPath" -ForegroundColor Yellow
    Set-Dimension "runtime_liveness" "SKIP_WITH_REASON" "eval_manifest.json not found"
}

$runtimeScripts = @()
$memoryScripts = @()
$agentScripts = @()

if ($manifest) {
    foreach ($s in $manifest.scripts) {
        if (-not $s.active) { continue }
        $scriptFullPath = Join-Path $RepoRoot $s.path
        if (-not (Test-Path $scriptFullPath)) {
            Set-Dimension "static_guard" "FAIL" "Active script missing: $($s.path)"
            continue
        }
        switch ($s.layer) {
            "runtime_evidence" { $runtimeScripts += $s }
            "memory_behavior" { $memoryScripts += $s }
            "agent_behavior" { $agentScripts += $s }
            "static_guard" { } # Already handled above
        }
    }
}

# Run runtime evidence scripts
$runtimeResults = @()
foreach ($s in $runtimeScripts) {
    if ($Fast -and $s.requires_runtime) {
        Write-Host "  [SKIP] $($s.id) (fast mode)" -ForegroundColor Yellow
        $report.skips += "[$($s.id)] skipped in fast mode"
        continue
    }
    $scriptFullPath = Join-Path $RepoRoot $s.path
    $exitCode = Run-Script $s.id $scriptFullPath
    $status = if ($exitCode -eq 0) { "PASS" } else { "FAIL" }
    $runtimeResults += @{ id = $s.id; status = $status; exit_code = $exitCode; produces = $s.produces }
    if ($status -eq "FAIL") {
        # Map failure to all dimensions this script produces.
        foreach ($dim in $s.produces) {
            Set-Dimension $dim "FAIL" "$($s.id) failed (exit $exitCode)"
        }
        # Also set runtime_liveness if not already set by a specific dimension.
        if (-not ($s.produces -contains "runtime_liveness")) {
            Set-Dimension "runtime_liveness" "FAIL" "$($s.id) failed (exit $exitCode)"
        }
    }
}

# Aggregate runtime results by dimension.
$dimensionCounts = @{}
foreach ($r in $runtimeResults) {
    foreach ($dim in $r.produces) {
        if (-not $dimensionCounts.ContainsKey($dim)) {
            $dimensionCounts[$dim] = @{ pass = 0; total = 0 }
        }
        $dimensionCounts[$dim].total++
        if ($r.status -eq "PASS") { $dimensionCounts[$dim].pass++ }
    }
}
foreach ($dim in $dimensionCounts.Keys) {
    if (-not $report.dimensions.ContainsKey($dim)) {
        $dc = $dimensionCounts[$dim]
        if ($dc.pass -eq $dc.total) {
            Set-Dimension $dim "PASS" "$($dc.pass)/$($dc.total) scripts passed"
        }
    }
}
# Default runtime_liveness if no script declared it.
if ($runtimeResults.Count -gt 0 -and -not $report.dimensions.ContainsKey("runtime_liveness")) {
    $passCount = ($runtimeResults | Where-Object { $_.status -eq "PASS" }).Count
    $totalCount = $runtimeResults.Count
    if ($passCount -eq $totalCount) {
        Set-Dimension "runtime_liveness" "PASS" "$passCount/$totalCount runtime scripts passed"
    }
}

# ===================================================================
# L1.5: OCR Information Retention
# ===================================================================
Write-Host ""
Write-Host "--- L1.5: OCR Information Retention ---" -ForegroundColor Yellow

if ($SkipOcr) {
    Write-Host "  [SKIP] OCR Information Retention (SkipOcr flag)" -ForegroundColor Yellow
    Set-Dimension "ocr_information_retention" "SKIP_WITH_REASON" "skipped by -SkipOcr flag"
} else {
    Write-Host "  Running: run_information_retention_eval.ps1 ..." -ForegroundColor Cyan
    $ocrEvalScript = Join-Path $RepoRoot "verification\ocr_runtime\run_information_retention_eval.ps1"
    if (Test-Path $ocrEvalScript) {
        $ocrExit = Run-Script "ocr_retention_eval" $ocrEvalScript
        
        $ocrLatest = Join-Path $RepoRoot "verification\ocr_runtime\information_retention\latest.json"
        if (Test-Path $ocrLatest) {
            $ocrReport = Get-Content $ocrLatest -Raw -Encoding UTF8 | ConvertFrom-Json
            $lossRate = $ocrReport.loss_rate
            $usable = $ocrReport.backend_usable
            $gtCount = $ocrReport.image_count
            
            if (-not $usable) {
                Set-Dimension "ocr_information_retention" "FAIL" "backend unusable"
            } elseif ($lossRate -gt 0.30) {
                Set-Dimension "ocr_information_retention" "FAIL" "loss_rate > 0.30"
            } elseif ($gtCount -lt 10 -or $lossRate -gt 0.10) {
                $reason = if ($gtCount -lt 10) { "insufficient ground truth" } else { "loss_rate > 0.10" }
                Set-Dimension "ocr_information_retention" "WARN" $reason
            } else {
                Set-Dimension "ocr_information_retention" "PASS" "loss_rate <= 0.10"
            }
        } else {
            Set-Dimension "ocr_information_retention" "FAIL" "latest.json not found"
        }
    } else {
        Set-Dimension "ocr_information_retention" "SKIP_WITH_REASON" "script not found"
    }
}

# ===================================================================
# L2: Agent Behavior — Recall Bench
# ===================================================================
Write-Host ""
Write-Host "--- L2: Agent Behavior ---" -ForegroundColor Yellow

$benchSuite = Join-Path $RepoRoot "verification\recall_bench\suite.default.json"
$benchOutDir = Join-Path $rawDir "bench"

if ($SkipBench) {
    Write-Host "  [SKIP] cozmio-eval bench (SkipBench flag)" -ForegroundColor Yellow
    Set-Dimension "tool_call_correctness" "SKIP_WITH_REASON" "bench skipped by -SkipBench flag"
    Set-Dimension "evidence_grounding" "SKIP_WITH_REASON" "bench skipped by -SkipBench flag"
    Set-Dimension "time_anchor" "SKIP_WITH_REASON" "bench skipped by -SkipBench flag"
    Set-Dimension "abstain_correctness" "SKIP_WITH_REASON" "bench skipped by -SkipBench flag"
} else {
    Write-Host "  Running: cozmio-eval bench ..." -ForegroundColor Cyan
    $benchStdout = Join-Path $rawDir "bench_stdout.txt"
    $benchStderr = Join-Path $rawDir "bench_stderr.txt"
    $benchProcess = Start-Process -FilePath "cargo" `
        -ArgumentList @("run", "--release", "--bin", "cozmio-eval", "--", "bench", "--suite", $benchSuite, "--out", $benchOutDir) `
        -NoNewWindow -Wait -PassThru `
        -WorkingDirectory (Join-Path $RepoRoot "cozmio\src-tauri") `
        -RedirectStandardOutput $benchStdout `
        -RedirectStandardError $benchStderr
    $benchExit = $benchProcess.ExitCode
    Add-Command "recall_bench" $benchExit "exit=$benchExit" $benchStdout
}

# Import bench report if it exists
$benchReportPath = Join-Path $benchOutDir "report.json"
if ((-not $SkipBench) -and (Test-Path $benchReportPath)) {
    $benchReport = Get-Content $benchReportPath -Raw | ConvertFrom-Json
    $report.artifacts["bench_report"] = $benchReportPath

    # Import bench dimensions into unified report
    if ($benchReport.dimensions) {
        foreach ($prop in $benchReport.dimensions.PSObject.Properties) {
            $dimName = $prop.Name
            $dimValue = $prop.Value
            if ($dimValue -is [string]) {
                Set-Dimension $dimName $dimValue "from bench"
            } elseif ($dimValue.status) {
                Set-Dimension $dimName $dimValue.status "from bench: $($dimValue.detail)"
            }
        }
    }
    Write-Host "  [INFO] Bench report imported" -ForegroundColor Cyan
} elseif (-not $SkipBench) {
    Write-Host "  [WARN] Bench report not found at $benchReportPath" -ForegroundColor Yellow
    Set-Dimension "tool_call_correctness" "SKIP_WITH_REASON" "bench did not produce report"
    Set-Dimension "evidence_grounding" "SKIP_WITH_REASON" "bench did not produce report"
    Set-Dimension "time_anchor" "SKIP_WITH_REASON" "bench did not produce report"
    Set-Dimension "abstain_correctness" "SKIP_WITH_REASON" "bench did not produce report"
}

# ===================================================================
# L3: Memory Behavior (from manifest)
# ===================================================================
Write-Host ""
Write-Host "--- L3: Memory Behavior ---" -ForegroundColor Yellow

$memoryResults = @()
foreach ($s in $memoryScripts) {
    if ($Fast -and $s.requires_runtime) {
        Write-Host "  [SKIP] $($s.id) (fast mode)" -ForegroundColor Yellow
        $report.skips += "[$($s.id)] skipped in fast mode"
        continue
    }
    $scriptFullPath = Join-Path $RepoRoot $s.path
    $exitCode = Run-Script $s.id $scriptFullPath
    $status = if ($exitCode -eq 0) { "PASS" } else { "FAIL" }
    $memoryResults += @{ id = $s.id; status = $status; exit_code = $exitCode; produces = $s.produces }

    # Map to dimensions
    foreach ($dim in $s.produces) {
        if ($status -eq "FAIL") {
            Set-Dimension $dim "FAIL" "$($s.id) failed (exit $exitCode)"
        } elseif (-not $report.dimensions.ContainsKey($dim) -or $report.dimensions[$dim].status -ne "FAIL") {
            Set-Dimension $dim "PASS" "$($s.id) passed"
        }
    }
}

# ===================================================================
# L3: Memory Suite (new — suite.memory.json)
# ===================================================================
Write-Host ""
Write-Host "--- L3: Memory Suite ---" -ForegroundColor Yellow

$memorySuitePath = Join-Path $RepoRoot "verification\recall_bench\suite.memory.json"
if ($SkipBench) {
    Write-Host "  [SKIP] memory suite (SkipBench flag)" -ForegroundColor Yellow
    Set-Dimension "gold_consumption" "SKIP_WITH_REASON" "memory suite skipped by -SkipBench flag"
    Set-Dimension "memory_retention" "SKIP_WITH_REASON" "memory suite skipped by -SkipBench flag"
} elseif (Test-Path $memorySuitePath) {
    Write-Host "  Running: memory suite ..." -ForegroundColor Cyan
    $memSuiteOut = Join-Path $rawDir "memory_suite_stdout.txt"
    $memSuiteErr = Join-Path $rawDir "memory_suite_stderr.txt"
    $memSuiteDir = Join-Path $rawDir "memory_suite"
    $memSuiteProcess = Start-Process -FilePath "cargo" `
        -ArgumentList @("run", "--release", "--bin", "cozmio-eval", "--", "bench", "--suite", $memorySuitePath, "--out", $memSuiteDir) `
        -NoNewWindow -Wait -PassThru `
        -WorkingDirectory (Join-Path $RepoRoot "cozmio\src-tauri") `
        -RedirectStandardOutput $memSuiteOut `
        -RedirectStandardError $memSuiteErr
    $memSuiteExit = $memSuiteProcess.ExitCode
    Add-Command "memory_suite" $memSuiteExit "exit=$memSuiteExit" $memSuiteOut

    $memSuiteReportPath = Join-Path $memSuiteDir "report.json"
    if (Test-Path $memSuiteReportPath) {
        $report.artifacts["memory_suite_report"] = $memSuiteReportPath
        $memSuiteReport = Get-Content $memSuiteReportPath -Raw | ConvertFrom-Json
        if ($memSuiteReport.dimensions) {
            foreach ($prop in $memSuiteReport.dimensions.PSObject.Properties) {
                $dimName = $prop.Name
                $dimValue = $prop.Value
                if ($dimValue -is [string]) {
                    if (-not $report.dimensions.ContainsKey($dimName) -or $report.dimensions[$dimName].status -ne "FAIL") {
                        Set-Dimension $dimName $dimValue "from memory suite"
                    }
                } elseif ($dimValue.status) {
                    if (-not $report.dimensions.ContainsKey($dimName) -or $report.dimensions[$dimName].status -ne "FAIL") {
                        Set-Dimension $dimName $dimValue.status "from memory suite: $($dimValue.detail)"
                    }
                }
            }
        }
    }
} else {
    Write-Host "  [SKIP] suite.memory.json not found" -ForegroundColor Yellow
    Set-Dimension "gold_consumption" "SKIP_WITH_REASON" "suite.memory.json not found"
    Set-Dimension "memory_retention" "SKIP_WITH_REASON" "suite.memory.json not found"
}

# ===================================================================
# L2: Agent Behavior (from manifest)
# ===================================================================
foreach ($s in $agentScripts) {
    $scriptFullPath = Join-Path $RepoRoot $s.path
    $exitCode = Run-Script $s.id $scriptFullPath
    $status = if ($exitCode -eq 0) { "PASS" } else { "FAIL" }
    foreach ($dim in $s.produces) {
        if ($status -eq "FAIL") {
            Set-Dimension $dim "FAIL" "$($s.id) failed (exit $exitCode)"
        } elseif (-not $report.dimensions.ContainsKey($dim) -or $report.dimensions[$dim].status -ne "FAIL") {
            Set-Dimension $dim "PASS" "$($s.id) passed"
        }
    }
}

# ===================================================================
# L4: Baseline Comparison
# ===================================================================
Write-Host ""
Write-Host "--- L4: Baseline Comparison ---" -ForegroundColor Yellow

$baselineReport = $null
if ($Baseline) {
    $baselinePath = $null
    if ($Baseline -eq "latest-pass") {
        # Find latest PASS run
        $latestPassPath = Join-Path $evalRoot "latest-pass.json"
        if (Test-Path $latestPassPath) {
            $latestPass = Get-Content $latestPassPath -Raw | ConvertFrom-Json
            $baselinePath = Join-Path $evalRoot "$($latestPass.run_id)\report.json"
        }
    } else {
        $baselinePath = $Baseline
    }

    if ($baselinePath -and (Test-Path $baselinePath)) {
        $baselineReport = Get-Content $baselinePath -Raw | ConvertFrom-Json
        $report.baseline_run_id = $baselineReport.run_id
        Write-Host "  Baseline: $($baselineReport.run_id)" -ForegroundColor Cyan

        # Per-dimension delta
        $deltas = @{}
        foreach ($dimName in $report.dimensions.Keys) {
            $currentStatus = $report.dimensions[$dimName].status
            $baselineStatus = if ($baselineReport.dimensions.$dimName) {
                if ($baselineReport.dimensions.$dimName -is [string]) {
                    $baselineReport.dimensions.$dimName
                } else {
                    $baselineReport.dimensions.$dimName.status
                }
            } else { "MISSING" }
            $deltas[$dimName] = @{
                current = $currentStatus
                baseline = $baselineStatus
                changed = ($currentStatus -ne $baselineStatus)
            }
        }
        $report["regression_delta"] = $deltas
        Set-Dimension "regression_delta" "PASS" "Compared against $($baselineReport.run_id)"
    } else {
        Write-Host "  [WARN] Baseline not found: $Baseline" -ForegroundColor Yellow
        Set-Dimension "regression_delta" "SKIP_WITH_REASON" "Baseline not found: $Baseline"
    }
} else {
    Set-Dimension "regression_delta" "SKIP_WITH_REASON" "No baseline specified"
}

# ===================================================================
# Collect artifacts
# ===================================================================
Write-Host ""
Write-Host "--- Collecting Artifacts ---" -ForegroundColor Yellow

# Copy latest model traces
$today = (Get-Date).ToString("yyyy-MM-dd")
$modelTraceDir = Join-Path $DataDir "traces\model_runs"
if (Test-Path $modelTraceDir) {
    $traceFiles = Get-ChildItem $modelTraceDir -Filter "*.jsonl" -ErrorAction SilentlyContinue |
        Sort-Object LastWriteTime -Descending |
        Select-Object -First 3
    foreach ($f in $traceFiles) {
        Copy-Item $f.FullName (Join-Path $rawDir $f.Name) -ErrorAction SilentlyContinue
    }
    $report.artifacts["model_traces"] = @($traceFiles | ForEach-Object { $_.Name })
}

# Copy cozmio.log tail
$logFile = Join-Path $DataDir "cozmio.log"
if (Test-Path $logFile) {
    Get-Content $logFile -Tail 500 | Set-Content (Join-Path $rawDir "cozmio_log_tail.txt") -ErrorAction SilentlyContinue
    $report.artifacts["cozmio_log_tail"] = "raw/cozmio_log_tail.txt"
}

# Copy stage1 report if exists
$stage1Report = Join-Path $PSScriptRoot "report.json"
if (Test-Path $stage1Report) {
    Copy-Item $stage1Report (Join-Path $rawDir "stage1_report.json") -ErrorAction SilentlyContinue
    $report.artifacts["stage1_report"] = "raw/stage1_report.json"
}

# ===================================================================
# Write reports
# ===================================================================
Write-Host ""
Write-Host "--- Writing Reports ---" -ForegroundColor Yellow

# report.json
$reportPath = Join-Path $runDir "report.json"
$report | ConvertTo-Json -Depth 10 | Set-Content $reportPath -Encoding UTF8
Write-Host "  report.json: $reportPath"

# report.md
$mdPath = Join-Path $runDir "report.md"
$md = @()
$md += "# Agent-Memory Eval Report"
$md += ""
$md += "- **Run ID**: ``$runId``"
$md += "- **Generated**: $($report.generated_at)"
$md += "- **Overall Status**: **$($report.overall_status)**"
if ($report.baseline_run_id) {
    $md += "- **Baseline**: ``$($report.baseline_run_id)``"
}
$md += ""
$md += "## Dimensions"
$md += ""
$md += "| Dimension | Status | Detail |"
$md += "|---|---|---|"
foreach ($dimName in ($report.dimensions.Keys | Sort-Object)) {
    $d = $report.dimensions[$dimName]
    $md += "| $dimName | $($d.status) | $($d.detail) |"
}
$md += ""
if ($report.failures.Count -gt 0) {
    $md += "## Failures"
    $md += ""
    foreach ($f in $report.failures) {
        $md += "- $f"
    }
    $md += ""
}
if ($report.skips.Count -gt 0) {
    $md += "## Skips"
    $md += ""
    foreach ($s in $report.skips) {
        $md += "- $s"
    }
    $md += ""
}
if ($report.regression_delta) {
    $md += "## Regression Delta"
    $md += ""
    $md += "| Dimension | Current | Baseline | Changed |"
    $md += "|---|---|---|---|"
    foreach ($dimName in ($report.regression_delta.Keys | Sort-Object)) {
        $d = $report.regression_delta[$dimName]
        $changed = if ($d.changed) { "YES" } else { "" }
        $md += "| $dimName | $($d.current) | $($d.baseline) | $changed |"
    }
    $md += ""
}
$md += "## Commands"
$md += ""
$md += "| Command | Exit | Detail |"
$md += "|---|---|---|"
foreach ($cmd in $report.commands) {
    $md += "| $($cmd.name) | $($cmd.exit_code) | $($cmd.detail) |"
}
$md -join "`n" | Set-Content $mdPath -Encoding UTF8
Write-Host "  report.md: $mdPath"

# latest.json
$latestPath = Join-Path $evalRoot "latest.json"
@{
    run_id = $runId
    generated_at = $report.generated_at
    overall_status = $report.overall_status
    report_path = $reportPath
} | ConvertTo-Json -Depth 3 | Set-Content $latestPath -Encoding UTF8
Write-Host "  latest.json: $latestPath"

# Update latest-pass.json if PASS
if ($report.overall_status -eq "PASS") {
    $latestPassPath = Join-Path $evalRoot "latest-pass.json"
    @{
        run_id = $runId
        generated_at = $report.generated_at
        report_path = $reportPath
    } | ConvertTo-Json -Depth 3 | Set-Content $latestPassPath -Encoding UTF8
    Write-Host "  latest-pass.json: $latestPassPath"
}

# ===================================================================
# Summary
# ===================================================================
Write-Host ""
Write-Host "=== Summary ===" -ForegroundColor Yellow
Write-Host "  Overall: $($report.overall_status)"
Write-Host "  Dimensions: $($report.dimensions.Count)"
Write-Host "  Failures: $($report.failures.Count)"
Write-Host "  Skips: $($report.skips.Count)"
Write-Host "  Commands: $($report.commands.Count)"
Write-Host ""

# Exit code
switch ($report.overall_status) {
    "PASS" { exit 0 }
    "FAIL" { exit 1 }
    default { exit 2 }  # WARN or SKIP_WITH_REASON
}
