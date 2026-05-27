# scan_deprecation_mod_and_ipc.ps1
#
# Static guard for the 2026-05-27 deprecation plan
# (docs/superpowers/plans/2026-05-27-deprecation-of-old-active-and-decision-modules-plan.md).
#
# Asserts:
#   1. main.rs no longer declares any of the 18 archived modules at the
#      top level (they belong under crate::archive only).
#   2. main.rs declares `mod archive;` so the relocated tree is reachable.
#   3. The 18 source files have moved out of cozmio/src-tauri/src/ and into
#      cozmio/src-tauri/src/archive/legacy_*/.
#   4. archive/mod.rs gates each bucket behind #[cfg(feature = "legacy_popup_loop")].
#
# The scan is intentionally mechanical: no judgement, only literal
# file existence + grep-style string checks.

$ErrorActionPreference = "Stop"
$root = (Resolve-Path "$PSScriptRoot/..").Path
$failures = New-Object System.Collections.Generic.List[string]

function Fail([string]$message) {
    $failures.Add($message)
}

$mainRs = Join-Path $root "cozmio/src-tauri/src/main.rs"
if (-not (Test-Path $mainRs)) {
    Write-Error "main.rs not found at $mainRs"
    exit 1
}
$mainText = Get-Content $mainRs -Raw

# 1. archived modules must not be declared at the crate root (they live in
#    archive::legacy_*).
$archivedTopLevel = @(
    "shadow_mode", "decision_queue", "recovery", "self_iteration",
    "task_context_protocol", "task_proposal_commands", "autonomy",
    "popup_tool", "prompt_context", "context_compiler",
    "memory_protocol", "memory_compaction", "daily_dream", "daily_dream_commands",
    "executor_adapter", "executor_suggestion_commands", "session_episode",
    "ledger"
)
foreach ($m in $archivedTopLevel) {
    if ($mainText -match "(?m)^mod\s+$m\s*;") {
        Fail "main.rs still declares 'mod $m;' at top level (should live under crate::archive)."
    }
}

# 2. main.rs must declare mod archive;
if ($mainText -notmatch "(?m)^mod\s+archive\s*;") {
    Fail "main.rs missing 'mod archive;' declaration."
}

# 3. file relocation
$srcRoot = Join-Path $root "cozmio/src-tauri/src"
$relocated = @{
    "shadow_mode.rs"                  = "archive/legacy_decision_layer/shadow_mode.rs"
    "decision_queue.rs"               = "archive/legacy_decision_layer/decision_queue.rs"
    "recovery.rs"                     = "archive/legacy_decision_layer/recovery.rs"
    "self_iteration.rs"               = "archive/legacy_decision_layer/self_iteration.rs"
    "task_context_protocol.rs"        = "archive/legacy_decision_layer/task_context_protocol.rs"
    "task_proposal_commands.rs"       = "archive/legacy_decision_layer/task_proposal_commands.rs"
    "autonomy.rs"                     = "archive/legacy_decision_layer/autonomy.rs"
    "dashboard_commands.rs"           = "archive/legacy_decision_layer/dashboard_commands.rs"
    "popup_tool.rs"                   = "archive/legacy_popup/popup_tool.rs"
    "context_compiler.rs"             = "archive/legacy_popup/context_compiler.rs"
    "memory_protocol.rs"              = "archive/legacy_memory_v1/memory_protocol.rs"
    "memory_compaction.rs"            = "archive/legacy_memory_v1/memory_compaction.rs"
    "daily_dream.rs"                  = "archive/legacy_memory_v1/daily_dream.rs"
    "daily_dream_commands.rs"         = "archive/legacy_memory_v1/daily_dream_commands.rs"
    "executor_adapter.rs"             = "archive/legacy_executor_layer/executor_adapter.rs"
    "executor_suggestion_commands.rs" = "archive/legacy_executor_layer/executor_suggestion_commands.rs"
    "session_episode.rs"              = "archive/legacy_executor_layer/session_episode.rs"
    "ledger.rs"                       = "archive/legacy_ledger/ledger.rs"
}
foreach ($pair in $relocated.GetEnumerator()) {
    $oldPath = Join-Path $srcRoot $pair.Key
    $newPath = Join-Path $srcRoot $pair.Value
    if (Test-Path $oldPath) {
        Fail "$($pair.Key) still present at $oldPath (should be moved)."
    }
    if (-not (Test-Path $newPath)) {
        Fail "$($pair.Key) not found at expected archive path $newPath."
    }
}

# prompt_context is a directory rather than a single .rs file
$promptOld = Join-Path $srcRoot "prompt_context"
$promptNew = Join-Path $srcRoot "archive/legacy_popup/prompt_context"
if (Test-Path $promptOld) {
    Fail "prompt_context/ directory still present at $promptOld (should be moved)."
}
if (-not (Test-Path $promptNew)) {
    Fail "prompt_context/ directory not found at expected archive path $promptNew."
}

# 4. archive/mod.rs must gate every bucket behind legacy_popup_loop
$archiveMod = Join-Path $srcRoot "archive/mod.rs"
if (-not (Test-Path $archiveMod)) {
    Fail "archive/mod.rs missing."
} else {
    $archiveText = Get-Content $archiveMod -Raw
    $buckets = @(
        "legacy_decision_layer",
        "legacy_popup",
        "legacy_memory_v1",
        "legacy_executor_layer",
        "legacy_ledger"
    )
    foreach ($bucket in $buckets) {
        $pattern = '#\[cfg\(feature\s*=\s*"legacy_popup_loop"\)\]\s*\r?\n\s*pub mod\s+' + [regex]::Escape($bucket) + '\s*;'
        if ($archiveText -notmatch $pattern) {
            Fail "archive/mod.rs missing #[cfg(feature='legacy_popup_loop')] guard on pub mod $bucket;"
        }
    }
}

if ($failures.Count -gt 0) {
    Write-Host "[FAIL] scan_deprecation_mod_and_ipc.ps1 — $($failures.Count) issue(s):" -ForegroundColor Red
    foreach ($msg in $failures) {
        Write-Host "  - $msg" -ForegroundColor Red
    }
    exit 1
}

Write-Host "[PASS] scan_deprecation_mod_and_ipc.ps1 — all checks succeeded." -ForegroundColor Green
exit 0
