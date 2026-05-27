# scan_curator_idle_and_nightly.ps1 — Static scan for RP-2 IdleReflection + NightlySchedule triggers
# Checks: IdleReflection variant, NightlySchedule variant, nightly_schedule_due fn, IDLE_DEEP_SECS, DEFAULT_NIGHTLY_HOUR.

$ErrorActionPreference = 'Stop'
$srcDir = Join-Path $PSScriptRoot '..\cozmio\src-tauri\src\memory_curator'
$fail = 0

Write-Host '=== scan_curator_idle_and_nightly ==='

# 1. IdleReflection variant in schema.rs
$schema = Get-Content (Join-Path $srcDir 'schema.rs') -Raw
if ($schema -match 'IdleReflection') {
    Write-Host '[PASS] TriggerReason::IdleReflection variant found in schema.rs'
} else {
    Write-Host '[FAIL] TriggerReason::IdleReflection variant NOT found in schema.rs'
    $fail++
}

# 2. NightlySchedule variant in schema.rs
if ($schema -match 'NightlySchedule') {
    Write-Host '[PASS] TriggerReason::NightlySchedule variant found in schema.rs'
} else {
    Write-Host '[FAIL] TriggerReason::NightlySchedule variant NOT found in schema.rs'
    $fail++
}

# 3. IDLE_DEEP_SECS constant
if ($schema -match 'IDLE_DEEP_SECS') {
    Write-Host '[PASS] IDLE_DEEP_SECS constant found in schema.rs'
} else {
    Write-Host '[FAIL] IDLE_DEEP_SECS constant NOT found in schema.rs'
    $fail++
}

# 4. DEFAULT_NIGHTLY_HOUR constant
if ($schema -match 'DEFAULT_NIGHTLY_HOUR') {
    Write-Host '[PASS] DEFAULT_NIGHTLY_HOUR constant found in schema.rs'
} else {
    Write-Host '[FAIL] DEFAULT_NIGHTLY_HOUR constant NOT found in schema.rs'
    $fail++
}

# 5. nightly_schedule_due fn in trigger_monitor.rs
$tm = Get-Content (Join-Path $srcDir 'trigger_monitor.rs') -Raw
if ($tm -match 'fn nightly_schedule_due') {
    Write-Host '[PASS] nightly_schedule_due function found in trigger_monitor.rs'
} else {
    Write-Host '[FAIL] nightly_schedule_due function NOT found in trigger_monitor.rs'
    $fail++
}

# 6. fact_stream_pending_rows fn in trigger_monitor.rs
if ($tm -match 'fn fact_stream_pending_rows') {
    Write-Host '[PASS] fact_stream_pending_rows function found in trigger_monitor.rs'
} else {
    Write-Host '[FAIL] fact_stream_pending_rows function NOT found in trigger_monitor.rs'
    $fail++
}

# 7. screen_memory_pending_frames fn in trigger_monitor.rs
if ($tm -match 'fn screen_memory_pending_frames') {
    Write-Host '[PASS] screen_memory_pending_frames function found in trigger_monitor.rs'
} else {
    Write-Host '[FAIL] screen_memory_pending_frames function NOT found in trigger_monitor.rs'
    $fail++
}

# 8. IdleReflection wired in check_triggers
if ($tm -match 'IdleReflection') {
    Write-Host '[PASS] IdleReflection trigger wired in check_triggers'
} else {
    Write-Host '[FAIL] IdleReflection trigger NOT wired in check_triggers'
    $fail++
}

# 9. NightlySchedule wired in check_triggers
if ($tm -match 'NightlySchedule') {
    Write-Host '[PASS] NightlySchedule trigger wired in check_triggers'
} else {
    Write-Host '[FAIL] NightlySchedule trigger NOT wired in check_triggers'
    $fail++
}

if ($fail -gt 0) {
    Write-Host "`nResult: FAIL ($fail failures)"
    exit 1
} else {
    Write-Host "`nResult: PASS"
    exit 0
}
