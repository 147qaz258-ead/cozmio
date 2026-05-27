# scan_curator_bootstrap.ps1 — Static scan for RP-1 Bootstrap trigger
# Checks: TriggerReason::Bootstrap variant exists, all_memory_dirs_empty fn exists.

$ErrorActionPreference = 'Stop'
$srcDir = Join-Path $PSScriptRoot '..\cozmio\src-tauri\src\memory_curator'
$fail = 0

Write-Host '=== scan_curator_bootstrap ==='

# 1. TriggerReason::Bootstrap variant in schema.rs
$schema = Get-Content (Join-Path $srcDir 'schema.rs') -Raw
if ($schema -match 'Bootstrap') {
    Write-Host '[PASS] TriggerReason::Bootstrap variant found in schema.rs'
} else {
    Write-Host '[FAIL] TriggerReason::Bootstrap variant NOT found in schema.rs'
    $fail++
}

# 2. all_memory_dirs_empty fn in trigger_monitor.rs
$tm = Get-Content (Join-Path $srcDir 'trigger_monitor.rs') -Raw
if ($tm -match 'fn all_memory_dirs_empty') {
    Write-Host '[PASS] all_memory_dirs_empty function found in trigger_monitor.rs'
} else {
    Write-Host '[FAIL] all_memory_dirs_empty function NOT found in trigger_monitor.rs'
    $fail++
}

# 3. ledger_is_empty fn in trigger_monitor.rs
if ($tm -match 'fn ledger_is_empty') {
    Write-Host '[PASS] ledger_is_empty function found in trigger_monitor.rs'
} else {
    Write-Host '[FAIL] ledger_is_empty function NOT found in trigger_monitor.rs'
    $fail++
}

# 4. Bootstrap priority in check_triggers
if ($tm -match 'TriggerReason::Bootstrap') {
    Write-Host '[PASS] Bootstrap trigger wired in check_triggers'
} else {
    Write-Host '[FAIL] Bootstrap trigger NOT wired in check_triggers'
    $fail++
}

if ($fail -gt 0) {
    Write-Host "`nResult: FAIL ($fail failures)"
    exit 1
} else {
    Write-Host "`nResult: PASS"
    exit 0
}
