Param(
  [string]$RepoRoot = (Resolve-Path (Join-Path $PSScriptRoot "..\..")).Path
)

$ErrorActionPreference = 'Stop'

$failures = New-Object System.Collections.Generic.List[string]
$checksPassed = 0
$checksTotal = 0

function Check($id, $passed, $message) {
  $script:checksTotal++
  if ($passed) {
    $script:checksPassed++
    Write-Host "  [PASS] $id`: $message"
  } else {
    [void]$failures.Add("$id`: $message")
    Write-Host "  [FAIL] $id`: $message"
  }
}

# Strip test blocks from source text (everything after #[cfg(test)] mod tests)
function Strip-TestBlocks($text) {
  # Remove everything from #[cfg(test)] onwards
  $idx = $text.IndexOf('#[cfg(test)]')
  if ($idx -ge 0) {
    return $text.Substring(0, $idx)
  }
  return $text
}

# --- File paths ---
$contextBundle = Join-Path $RepoRoot 'cozmio\src-tauri\src\recall_agent\context_bundle.rs'
$systemMd = Join-Path $RepoRoot 'cozmio\src-tauri\src\recall_agent\prompts\system.md'
$readMod = Join-Path $RepoRoot 'cozmio\src-tauri\src\agent_query_api\tools\read\mod.rs'
$grepMod = Join-Path $RepoRoot 'cozmio\src-tauri\src\agent_query_api\tools\grep\mod.rs'
$globMod = Join-Path $RepoRoot 'cozmio\src-tauri\src\agent_query_api\tools\glob\mod.rs'
$runtimeContextMod = Join-Path $RepoRoot 'cozmio\src-tauri\src\recall_agent\runtime_context\mod.rs'
$recallMod = Join-Path $RepoRoot 'cozmio\src-tauri\src\recall_agent\mod.rs'
$providersRs = Join-Path $RepoRoot 'cozmio\src-tauri\src\recall_agent\runtime_context\providers.rs'
$renderRs = Join-Path $RepoRoot 'cozmio\src-tauri\src\recall_agent\runtime_context\render.rs'
$worldContextProvider = Join-Path $RepoRoot 'cozmio\src-tauri\src\world_projector\context_provider.rs'
$memoryContextProvider = Join-Path $RepoRoot 'cozmio\src-tauri\src\memory_runtime\context_provider.rs'

Write-Host "[verify_recall_path_root_runtime_context] Running checks..."

# --- Check 1: context_bundle.rs does NOT contain old internal render functions ---
# Verify that file_entry_line, read_event_count_prefix, tilde_path functions are gone,
# and bytes / mtime / (exists / (missing do not appear in model-facing render.
# Strip test blocks to avoid false positives from test assertions.
$cbRaw = Get-Content -Raw -Path $contextBundle
$cbNoTests = Strip-TestBlocks $cbRaw
Check 'C1-no-old-render-fns' (-not $cbRaw.Contains('fn file_entry_line')) 'context_bundle.rs must not contain file_entry_line function'
Check 'C1-no-read-event-count' (-not $cbRaw.Contains('fn read_event_count_prefix')) 'context_bundle.rs must not contain read_event_count_prefix function'
Check 'C1-no-tilde-path' (-not $cbRaw.Contains('fn tilde_path')) 'context_bundle.rs must not contain tilde_path function'
Check 'C1-no-bytes' (-not $cbNoTests.Contains('bytes')) 'context_bundle.rs model-facing render must not contain bytes'
Check 'C1-no-mtime' (-not $cbNoTests.Contains('mtime')) 'context_bundle.rs model-facing render must not contain mtime'
Check 'C1-no-exists-paren' (-not $cbNoTests.Contains('(exists')) 'context_bundle.rs model-facing render must not contain (exists'
Check 'C1-no-missing-paren' (-not $cbNoTests.Contains('(missing')) 'context_bundle.rs model-facing render must not contain (missing'

# --- Check 2: system.md does NOT list hardcoded paths / platform paths ---
$smText = Get-Content -Raw -Path $systemMd
Check 'C2-no-world-current' (-not $smText.Contains('world/current.md')) 'system.md must not list world/current.md'
Check 'C2-no-memory-MEMORY' (-not $smText.Contains('memory/MEMORY.md')) 'system.md must not list memory/MEMORY.md'
Check 'C2-no-cozmio-tilde' (-not $smText.Contains('~/.cozmio')) 'system.md must not contain ~/.cozmio'
Check 'C2-no-LOCALAPPDATA' (-not $smText.Contains('%LOCALAPPDATA%')) 'system.md must not contain %LOCALAPPDATA%'
Check 'C2-no-C-Users' (-not $smText.Contains('C:\Users')) 'system.md must not contain C:\Users'

# --- Check 3: read tool result does NOT contain size= ---
# Check only the tool output logic (not test assertions)
$readRaw = Get-Content -Raw -Path $readMod
$readNoTests = Strip-TestBlocks $readRaw
Check 'C3-read-no-size' (-not $readNoTests.Contains('size=')) 'read/mod.rs tool output must not contain size='

# --- Check 4: grep tool result contains status ---
$grepText = Get-Content -Raw -Path $grepMod
Check 'C4-grep-has-status' $grepText.Contains('status') 'grep/mod.rs result must contain status'

# --- Check 5: glob tool result does NOT output mtime line format (no RFC3339 timestamp in output body) ---
# Verify the glob output loop does not push mtime/timestamp data into the output body
$globNoTests = Strip-TestBlocks (Get-Content -Raw -Path $globMod)
$hasMtimeOutput = $false
foreach ($line in ($globNoTests -split "`n")) {
  # Look for mtime being pushed into output (not just being read for sorting)
  if ($line -match 'push_str.*mtime' -or $line -match 'push_str.*timestamp' -or $line -match 'push_str.*rfc3339' -or $line -match 'push_str.*chrono.*format') {
    $hasMtimeOutput = $true
    break
  }
}
Check 'C5-glob-no-mtime-output' (-not $hasMtimeOutput) 'glob/mod.rs output body must not contain mtime/RFC3339 timestamps'

# --- Check 6: runtime_context module exists and is registered in mod.rs ---
Check 'C6-runtime-context-exists' (Test-Path $runtimeContextMod) 'runtime_context/mod.rs must exist'
$recallModText = Get-Content -Raw -Path $recallMod
Check 'C6-runtime-context-registered' $recallModText.Contains('runtime_context') 'recall_agent/mod.rs must register runtime_context module'

# --- Check 7: world entry literals only appear in world_projector/context_provider.rs ---
# world/current.md and world/days/<date>.md entry literals must NOT appear in providers.rs or context_bundle.rs
$providersText = Get-Content -Raw -Path $providersRs
Check 'C7-no-world-current-in-providers' (-not $providersText.Contains('world/current.md')) 'providers.rs must not contain world/current.md literal'
Check 'C7-no-world-days-in-providers' (-not $providersText.Contains('world/days/')) 'providers.rs must not contain world/days/ literal'
Check 'C7-no-world-current-in-bundle' (-not $cbRaw.Contains('world/current.md')) 'context_bundle.rs must not contain world/current.md literal'
Check 'C7-no-world-days-in-bundle' (-not $cbRaw.Contains('world/days/')) 'context_bundle.rs must not contain world/days/ literal'

# Verify the literals DO exist in the context_provider
$wcpText = Get-Content -Raw -Path $worldContextProvider
Check 'C7-world-current-in-provider' $wcpText.Contains('world/current.md') 'world_projector/context_provider.rs must contain world/current.md'
Check 'C7-world-days-in-provider' $wcpText.Contains('world/days/') 'world_projector/context_provider.rs must contain world/days/'

# --- Check 8: memory entry literals only appear in memory_runtime/context_provider.rs ---
Check 'C8-no-MEMORY-md-in-providers' (-not $providersText.Contains('memory/MEMORY.md')) 'providers.rs must not contain memory/MEMORY.md literal'
Check 'C8-no-user-md-in-providers' (-not $providersText.Contains('memory/user.md')) 'providers.rs must not contain memory/user.md literal'
Check 'C8-no-world-md-in-providers' (-not $providersText.Contains('memory/world.md')) 'providers.rs must not contain memory/world.md literal'
Check 'C8-no-workflow-md-in-providers' (-not $providersText.Contains('memory/workflow.md')) 'providers.rs must not contain memory/workflow.md literal'
Check 'C8-no-MEMORY-md-in-bundle' (-not $cbRaw.Contains('memory/MEMORY.md')) 'context_bundle.rs must not contain memory/MEMORY.md literal'
Check 'C8-no-user-md-in-bundle' (-not $cbRaw.Contains('memory/user.md')) 'context_bundle.rs must not contain memory/user.md literal'
Check 'C8-no-world-md-in-bundle' (-not $cbRaw.Contains('memory/world.md')) 'context_bundle.rs must not contain memory/world.md literal'
Check 'C8-no-workflow-md-in-bundle' (-not $cbRaw.Contains('memory/workflow.md')) 'context_bundle.rs must not contain memory/workflow.md literal'

# Verify the literals DO exist in the context_provider
$mcpText = Get-Content -Raw -Path $memoryContextProvider
Check 'C8-MEMORY-md-in-provider' $mcpText.Contains('memory/MEMORY.md') 'memory_runtime/context_provider.rs must contain memory/MEMORY.md'
Check 'C8-user-md-in-provider' $mcpText.Contains('memory/user.md') 'memory_runtime/context_provider.rs must contain memory/user.md'
Check 'C8-world-md-in-provider' $mcpText.Contains('memory/world.md') 'memory_runtime/context_provider.rs must contain memory/world.md'
Check 'C8-workflow-md-in-provider' $mcpText.Contains('memory/workflow.md') 'memory_runtime/context_provider.rs must contain memory/workflow.md'

# --- Check 9: rendered context must contain memory sub-entry affordance, and must NOT contain content state words ---
# Check render.rs includes memory entries rendering
$renderNoTests = Strip-TestBlocks (Get-Content -Raw -Path $renderRs)
Check 'C9-render-has-memory-entries' $renderNoTests.Contains('memory_entries') 'render.rs must render memory sub-entries'
Check 'C9-render-has-memory-section' $renderNoTests.Contains('## Memory Entrypoints') 'render.rs must have Memory Entrypoints section'

# Check that render.rs model-facing logic does not contain forbidden content state words
$forbiddenContentStates = @('empty', 'missing', 'exists', 'bytes', 'mtime', 'reliable', 'unstable')
foreach ($word in $forbiddenContentStates) {
  Check "C9-render-no-$word" (-not $renderNoTests.Contains("`"$word`"")) "render.rs model-facing logic must not contain quoted content state word: $word"
}

# --- Check 10: scan_stage1_no_field_protocols.ps1 still passes ---
$scanScript = Join-Path $RepoRoot 'verification\scan_stage1_no_field_protocols.ps1'
if (Test-Path $scanScript) {
  try {
    $null = & powershell -NoProfile -ExecutionPolicy Bypass -File $scanScript 2>&1
    Check 'C10-scan-no-field-protocols' ($LASTEXITCODE -eq 0) 'scan_stage1_no_field_protocols.ps1 must still pass'
  } catch {
    Check 'C10-scan-no-field-protocols' $false "scan_stage1_no_field_protocols.ps1 failed: $_"
  }
} else {
  Check 'C10-scan-no-field-protocols' $false 'scan_stage1_no_field_protocols.ps1 not found'
}

# --- Report ---
Write-Host ""
Write-Host "[verify_recall_path_root_runtime_context] $checksPassed/$checksTotal checks passed"

if ($failures.Count -gt 0) {
  Write-Host '[verify_recall_path_root_runtime_context] FAIL'
  foreach ($failure in $failures) {
    Write-Host " - $failure"
  }
  exit 1
}

Write-Host '[verify_recall_path_root_runtime_context] PASS: all checks passed'
exit 0
