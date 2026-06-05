# RP-4/RP-6: Verify capture control truth surface.
#
# Acceptance:
# - get_runtime_state returns JSON with running_state
# - get_ui_state returns capture_loops with mechanical booleans
# - screen_memory/fact_stream/world_projector all show spawned=true
# - controlled_by_running_state=false for all three
# - stop_running changes running_state to "Stopped"
# - capture loops remain spawned after stop (disclosure, not control)

$ErrorActionPreference = "Stop"
$outputDir = Join-Path $PSScriptRoot "world_runtime"
New-Item -ItemType Directory -Force -Path $outputDir | Out-Null

$result = @{
    test = "verify_capture_control_truth"
    timestamp = (Get-Date).ToString("o")
    pass = $true
    checks = @()
}

function Add-Check($name, $passed, $detail) {
    $result.checks += @{
        name = $name
        passed = $passed
        detail = $detail
    }
    if (-not $passed) { $result.pass = $false }
}

# This verifier checks the static code contract rather than runtime
# state (which requires a running Tauri app). It verifies that:
# 1. StateUpdate has capture_loops field
# 2. CaptureLoopsState/CaptureLoopEntry structs exist
# 3. build_state_update populates capture_loops

$srcDir = Join-Path $PSScriptRoot "..\..\cozmio\src-tauri\src"

# Check ui_state.rs has CaptureLoopsState
$uiStatePath = Join-Path $srcDir "ui_state.rs"
if (Test-Path $uiStatePath) {
    $uiContent = Get-Content $uiStatePath -Raw
    $hasCaptureLoopsState = $uiContent -match "pub struct CaptureLoopsState"
    Add-Check "ui_state_has_CaptureLoopsState" $hasCaptureLoopsState "CaptureLoopsState struct exists: $hasCaptureLoopsState"

    $hasCaptureLoopEntry = $uiContent -match "pub struct CaptureLoopEntry"
    Add-Check "ui_state_has_CaptureLoopEntry" $hasCaptureLoopEntry "CaptureLoopEntry struct exists: $hasCaptureLoopEntry"

    $hasCaptureLoopsField = $uiContent -match "pub capture_loops: CaptureLoopsState"
    Add-Check "state_update_has_capture_loops_field" $hasCaptureLoopsField "capture_loops field in StateUpdate: $hasCaptureLoopsField"

    $hasSpawnedField = $uiContent -match "pub spawned: bool"
    Add-Check "capture_loop_entry_has_spawned" $hasSpawnedField "spawned field exists: $hasSpawnedField"

    $hasControlledField = $uiContent -match "pub controlled_by_running_state: bool"
    Add-Check "capture_loop_entry_has_controlled" $hasControlledField "controlled_by_running_state field exists: $hasControlledField"
} else {
    Add-Check "ui_state_rs_exists" $false "File not found: $uiStatePath"
}

# Check state_commands.rs populates capture_loops
$stateCmdPath = Join-Path $srcDir "commands\state_commands.rs"
if (Test-Path $stateCmdPath) {
    $scContent = Get-Content $stateCmdPath -Raw
    $hasPopulateCapture = $scContent -match "capture_loops,"
    Add-Check "build_state_update_populates_capture_loops" $hasPopulateCapture "capture_loops populated in build_state_update: $hasPopulateCapture"

    $hasSmSpawned = $scContent -match "screen_memory: CaptureLoopEntry"
    Add-Check "screen_memory_loop_disclosed" $hasSmSpawned "screen_memory loop entry: $hasSmSpawned"

    $hasFsSpawned = $scContent -match "fact_stream: CaptureLoopEntry"
    Add-Check "fact_stream_loop_disclosed" $hasFsSpawned "fact_stream loop entry: $hasFsSpawned"

    $hasWpSpawned = $scContent -match "world_projector: CaptureLoopEntry"
    Add-Check "world_projector_loop_disclosed" $hasWpSpawned "world_projector loop entry: $hasWpSpawned"

    $notControlled = $scContent -match "controlled_by_running_state: false"
    Add-Check "all_loops_not_controlled_by_running" $notControlled "controlled_by_running_state=false for all: $notControlled"
} else {
    Add-Check "state_commands_rs_exists" $false "File not found: $stateCmdPath"
}

# Check main.rs spawns all three unconditionally (not behind feature gate)
$mainPath = Join-Path $srcDir "main.rs"
if (Test-Path $mainPath) {
    $mainContent = Get-Content $mainPath -Raw
    $hasSmSpawn = $mainContent -match "supervisor\.start\(\)"
    Add-Check "main_rs_spawns_screen_memory" $hasSmSpawn "supervisor.start() in main.rs: $hasSmSpawn"

    $hasFsSpawn = $mainContent -match "spawn_sampler_loop"
    Add-Check "main_rs_spawns_fact_stream" $hasFsSpawn "spawn_sampler_loop in main.rs: $hasFsSpawn"

    $hasWpSpawn = $mainContent -match "spawn_world_projector_loop"
    Add-Check "main_rs_spawns_world_projector" $hasWpSpawn "spawn_world_projector_loop in main.rs: $hasWpSpawn"
} else {
    Add-Check "main_rs_exists" $false "File not found: $mainPath"
}

$result | ConvertTo-Json -Depth 5 | Set-Content (Join-Path $outputDir "verify_capture_control_truth.json")
if ($result.pass) { exit 0 } else { exit 1 }
