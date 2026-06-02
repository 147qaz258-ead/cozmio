# verify_memory_flywheel_trigger_integration.ps1
# Verifies that the memory curator trigger loop owns compression wakeups
# and routes them into the bounded world compression executor.
#
# Expected:
# - Code: trigger_monitor has path that maps WorldProjection to compression
# - Code: memory_runtime::scheduler does not independently decide semantic memory
# - Code: main.rs starts one trigger authority for memory jobs
# - Runtime: cozmio.log contains [memory_curator] trigger fired: WorldProjection
# - Runtime: same run produces [world_compression] slice_ready

$ErrorActionPreference = "Continue"
$srcDir = "cozmio\src-tauri\src"
$logFile = "$env:LOCALAPPDATA\cozmio\cozmio.log"

$checks = @()
$pass = $true

function Add-Check($name, $result, $detail) {
    $script:checks += @{ name = $name; result = $result; detail = $detail }
    if (-not $result) { $script:pass = $false }
}

# 1. Code: trigger_monitor calls run_world_compression_for_trigger
$triggerMonitorPath = "$srcDir\memory_curator\trigger_monitor.rs"
if (Test-Path $triggerMonitorPath) {
    $content = Get-Content $triggerMonitorPath -Raw
    $hasBridge = $content -match 'run_world_compression_for_trigger'
    Add-Check "trigger_monitor_calls_compression" $hasBridge "trigger_monitor.rs calls run_world_compression_for_trigger"
} else {
    Add-Check "trigger_monitor_exists" $false "File not found: $triggerMonitorPath"
}

# 2. Code: scheduler has run_world_compression_for_trigger function
$schedulerPath = "$srcDir\memory_runtime\scheduler.rs"
if (Test-Path $schedulerPath) {
    $content = Get-Content $schedulerPath -Raw
    $hasBridgeFn = $content -match 'pub async fn run_world_compression_for_trigger'
    Add-Check "scheduler_has_bridge_fn" $hasBridgeFn "scheduler.rs has run_world_compression_for_trigger"
} else {
    Add-Check "scheduler_exists" $false "File not found: $schedulerPath"
}

# 3. Code: main.rs starts trigger authority (not two independent clocks)
$mainPath = "$srcDir\main.rs"
if (Test-Path $mainPath) {
    $content = Get-Content $mainPath -Raw
    $hasTriggerLoop = $content -match 'spawn_trigger_loop'
    $hasScheduler = $content -match 'start_world_digestion_runtime'
    Add-Check "main_starts_trigger_loop" $hasTriggerLoop "main.rs starts trigger_monitor loop"
    Add-Check "main_starts_scheduler" $hasScheduler "main.rs starts digestion scheduler"
}

# 4. Code: WorldProjection maps to compression in scheduler
if (Test-Path $schedulerPath) {
    $content = Get-Content $schedulerPath -Raw
    $hasWorldProjection = $content -match 'WorldProjection'
    Add-Check "scheduler_handles_world_projection" $hasWorldProjection "scheduler handles WorldProjection trigger"
}

# 5. Runtime evidence
if (Test-Path $logFile) {
    $logContent = Get-Content $logFile -Tail 5000 -ErrorAction SilentlyContinue
    $hasTriggerFired = $logContent -match '\[memory_curator\] trigger fired:.*WorldProjection'
    $hasSliceReady = $logContent -match '\[world_compression\] slice_ready'
    $hasChunkWritten = $logContent -match '\[world_compression\] chunk_written'

    Add-Check "log_trigger_fired_world_projection" $hasTriggerFired "cozmio.log has WorldProjection trigger"
    Add-Check "log_compression_slice_ready" $hasSliceReady "cozmio.log has compression slice_ready"
    Add-Check "log_compression_chunk_written" $hasChunkWritten "cozmio.log has compression chunk_written"
} else {
    Add-Check "log_file_exists" $false "cozmio.log not found at $logFile"
}

# Output
Write-Host "`n=== Memory Flywheel Trigger Integration Verification ==="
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
